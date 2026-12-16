//! `pdlang_send`, the host message input by descriptor index (docs/STATE-ABI.md "Host message input"): in hvcc and
//! pdlang mode, 1-4 floats and a bang reach the receiver at an input entry's index, each printed once at its block,
//! and an index out of range, an output entry's index, a symbol or bang atom, a count the receiver does not take are
//! answered 0 and deliver nothing.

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

extern "C" fn send_hook(_c: *mut u8, _send: i32, _ts: u32, _a: *const Atom, _n: i32) {}

/// `[r a @hv_param] -> [print a]` and `-> [s o @hv_param]` (an output entry), `[r e @hv_event] -> [print e]`.
const PATCH: &str =
    "#N canvas 0 0 450 300 12;\n#X obj 10 10 r a @hv_param;\n#X obj 10 40 print a;\n\
#X obj 100 10 r e @hv_event;\n#X obj 100 40 print e;\n#X obj 10 70 s o @hv_param;\n\
#X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 2 0 3 0;\n";

type SendFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;

/// The descriptor (name, type) by index, every answer and the prints (ts, label, atoms).
pub(super) type Run = (Vec<(String, i32)>, Vec<i32>, Vec<(u32, String, String)>);

/// [`run_patch`] on [`PATCH`].
fn run(mode: CompatMode, calls: &[(i32, Vec<Atom>)]) -> Run {
    run_patch(PATCH, mode, calls)
}

/// JIT `patch` in `mode`; each call of `calls` (`pdlang_send` to the index, the atoms) is made before one 64-frame
/// block.
pub(super) fn run_patch(patch: &str, mode: CompatMode, calls: &[(i32, Vec<Atom>)]) -> Run {
    let mut p = pdparse::parse_patch(patch).expect("parses");
    p.compat = mode;
    run_parsed(&p, calls)
}

/// [`run_patch`] on a parsed patch.
fn run_parsed(p: &pdparse::Patch, calls: &[(i32, Vec<Atom>)]) -> Run {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, print_hook as *const () as usize);
    }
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
    assert!(m.get_function("pdlang_send_message").is_none());
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let nent = unsafe { info.call(0, std::ptr::null_mut()) };
    let desc: Vec<(String, i32)> = (0..nent)
        .map(|i| {
            let mut e: Info = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { info.call(i, &mut e) }, nent);
            let name = unsafe { std::ffi::CStr::from_ptr(e.name) }
                .to_string_lossy()
                .into_owned();
            (name, e.ty)
        })
        .collect();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut rcs = Vec::new();
    for (i, atoms) in calls {
        rcs.push(unsafe { send.call(cp, *i, 0.0, atoms.as_ptr(), atoms.len() as i32) });
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
    }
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

/// 1-4 floats into the `@hv_param` receive and a bang into the `@hv_event` one: queued (1), each printed once at the
/// start of the block it was sent before, under its receive's print, with its atoms.
fn delivers(mode: CompatMode) {
    let (desc, _, _) = run(mode, &[]);
    let (a, e) = (index_of(&desc, "a"), index_of(&desc, "e"));
    let msgs: Vec<(i32, Vec<Atom>)> = vec![
        (a, fl(&[1.0])),
        (a, fl(&[1.5, 2.0])),
        (a, fl(&[1.0, 2.0, 3.0])),
        (a, fl(&[-1.0, 2.0, 3.0, 4.25])),
        (e, Vec::new()),
    ];
    let (_, rcs, seen) = run(mode, &msgs);
    assert_eq!(rcs, vec![1; 5], "{:?}", mode);
    let want: Vec<(u32, String, String)> = [
        (0, "a", "1.0"),
        (64, "a", "1.5 2.0"),
        (128, "a", "1.0 2.0 3.0"),
        (192, "a", "-1.0 2.0 3.0 4.25"),
        (256, "e", "bang"),
    ]
    .iter()
    .map(|(t, l, v)| (*t, l.to_string(), v.to_string()))
    .collect();
    assert_eq!(seen, want, "{:?}", mode);
}

/// Every refused call answers 0 and delivers nothing: an index out of range (the count, a large one, -1), the output
/// entry's index, a symbol atom, a bang atom among floats, a lone bang atom, 5 floats, and a bang (n == 0) into the
/// `@hv_param` receive. hvcc mode is run at `--host-atoms=float`, where a receiver takes floats only and a bang only
/// as an `@hv_event` receiver (`hvcc_typed_elements_at_all` has `all`'s answers).
fn refuses(mode: CompatMode) {
    use pdlang_control::control::{with_host_atoms, HostAtoms};
    let atoms = if mode == CompatMode::Hvcc {
        HostAtoms::Float
    } else {
        HostAtoms::All
    };
    let run =
        |mode: CompatMode, calls: &[(i32, Vec<Atom>)]| with_host_atoms(atoms, || run(mode, calls));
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
        (n, fl(&[1.0])),
        (1000, fl(&[1.0])),
        (-1, fl(&[1.0])),
        (o, fl(&[1.0])),
        (a, vec![s]),
        (a, vec![fl(&[1.0])[0], s]),
        (a, vec![fl(&[1.0])[0], b]),
        (a, vec![b]),
        (a, fl(&[1.0, 2.0, 3.0, 4.0, 5.0])),
        (a, fl(&[1.0; 16])),
    ];
    // hvcc mode: a bang only to an `@hv_event` receiver (the pd modes give `a` one, `pd_modes_take_a_bang_by_mask`)
    let calls = if mode == CompatMode::Hvcc {
        calls.into_iter().chain([(a, Vec::new())]).collect()
    } else {
        calls
    };
    let (_, rcs, seen) = run(mode, &calls);
    assert_eq!(rcs, vec![0; calls.len()], "{:?}", mode);
    assert!(seen.is_empty(), "{:?}: {:?}", mode, seen);
}

/// The pd modes' kind mask (`queue_init.rs` `host_index_table`): the input entry's word is its target with bit 16 + n
/// set for each count n it takes, so the `@hv_param` receive `a` takes a bang (n = 0) beside 1..=4 floats and the
/// bang prints; hvcc mode at `--host-atoms=float` keeps its count packing, and `a` no bang; at `all` it packs the
/// kind mask (its typed-element arms, `hvcc_typed_elements_at_all`).
#[test]
fn pd_modes_take_a_bang_by_mask() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (desc, _, _) = run(mode, &[]);
        let a = index_of(&desc, "a");
        let (_, rcs, seen) = run(mode, &[(a, Vec::new()), (a, fl(&[2.0]))]);
        assert_eq!(rcs, vec![1, 1], "{mode:?}");
        assert_eq!(
            seen,
            vec![
                (0, "a".to_string(), "bang".to_string()),
                (64, "a".to_string(), "2.0".to_string())
            ],
            "{mode:?}"
        );
    }
    use pdlang_control::control::{with_host_atoms, HostAtoms};
    let table = |mode: CompatMode, atoms: HostAtoms| {
        let mut p = pdparse::parse_patch(PATCH).expect("parses");
        p.compat = mode;
        let q = with_host_atoms(atoms, || pdlang_control::control::ControlPlan::build(&p))
            .expect("lowers")
            .expect("control")
            .queue
            .expect("a queue");
        let t = |n: &str| {
            let h = pdlang_control::control::hv_hash_str(n);
            let k = q.targets.iter().rposition(|t| t.host == Some(h)).unwrap() as i32;
            (q.params.iter().position(|e| e.hash == h).unwrap(), k)
        };
        let ((ia, ta), (ie, te)) = (t("a"), t("e"));
        let w = crate::lower::queue_init::host_index_table(&q);
        (w[ia], ta, w[ie], te)
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (wa, ta, we, te) = table(mode, HostAtoms::All);
        assert_eq!((wa, we), (ta | 0x1f << 16, te | 0x1f << 16), "{mode:?}");
    }
    // hvcc at `float`: `target | (npay - lo) << 16 | lo << 24`, lo = 1 without a bang, 0 with one
    let (wa, ta, we, te) = table(CompatMode::Hvcc, HostAtoms::Float);
    assert_eq!((wa, we), (ta | 3 << 16 | 1 << 24, te | 4 << 16), "hvcc");
    // hvcc at `all`: `a` takes a bang too, and `e`'s typed-element arms make the table the kind mask's
    let (wa, ta, we, te) = table(CompatMode::Hvcc, HostAtoms::All);
    assert_eq!((wa, we), (ta | 0x1f << 16, te | 0x1f << 16), "hvcc all");
}

/// `--host-atoms=float` in the pd modes: a receiver takes what it took before the bang, symbol and selector arms,
/// 1..=4 floats and a bang only as an `@hv_event` receiver, so a bang or a `symbol` call into the `@hv_param` receive
/// `a` answers 0 by the kind mask (bit 16 clear in its word) while its floats and `e`'s bang print; the module has no
/// symbol lookup and `pdlang_q_push` no header argument. At `all` the same patch has both (`print` takes `symbol S`).
#[test]
fn host_atoms_float_takes_floats_only() {
    use pdlang_control::control::{with_host_atoms, HostAtoms};
    let sym = c"a";
    let s = Atom {
        ty: 2,
        f: 0.0,
        s: sym.as_ptr(),
    };
    let module_has = |atoms: HostAtoms, mode: CompatMode| {
        let ctx = Context::create();
        let mut p = pdparse::parse_patch(PATCH).expect("parses");
        p.compat = mode;
        let m = with_host_atoms(atoms, || {
            build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers")
        });
        let push = m.get_function("pdlang_q_push").expect("pdlang_q_push");
        (
            m.get_function("pdlang_q_symid").is_some(),
            push.count_params(),
        )
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (desc, _, _) = run(mode, &[]);
        let (a, e) = (index_of(&desc, "a"), index_of(&desc, "e"));
        let calls = [
            (a, Vec::new()),
            (a, vec![s]),
            (a, fl(&[2.0])),
            (a, fl(&[1.0, 2.0, 3.0, 4.0])),
            (e, Vec::new()),
        ];
        let (_, rcs, seen) = with_host_atoms(HostAtoms::Float, || run(mode, &calls));
        assert_eq!(rcs, vec![0, 0, 1, 1, 1], "{mode:?}");
        assert_eq!(
            seen,
            vec![
                (128, "a".to_string(), "2.0".to_string()),
                (192, "a".to_string(), "1.0 2.0 3.0 4.0".to_string()),
                (256, "e".to_string(), "bang".to_string())
            ],
            "{mode:?}"
        );
        let mut p = pdparse::parse_patch(PATCH).expect("parses");
        p.compat = mode;
        let q = with_host_atoms(HostAtoms::Float, || {
            pdlang_control::control::ControlPlan::build(&p)
                .expect("lowers")
                .expect("control")
                .queue
                .expect("a queue")
        });
        let h = pdlang_control::control::hv_hash_str("a");
        let ta = q.targets.iter().rposition(|t| t.host == Some(h)).unwrap() as i32;
        let ia = q.params.iter().position(|e| e.hash == h).unwrap();
        let w = crate::lower::queue_init::host_index_table(&q);
        assert_eq!(w[ia], ta | 0x1e << 16, "{mode:?}");
        assert_eq!(module_has(HostAtoms::Float, mode), (false, 6), "{mode:?}");
        assert_eq!(module_has(HostAtoms::All, mode), (true, 7), "{mode:?}");
    }
    // hvcc mode: at `float` no typed-element arm (no symbol lookup, the all-float header computed in
    // `pdlang_q_push`); at `all` `e`'s `[print]` takes them
    assert_eq!(module_has(HostAtoms::Float, CompatMode::Hvcc), (false, 6));
    assert_eq!(module_has(HostAtoms::All, CompatMode::Hvcc), (false, 7));
}

/// hvcc mode at `--host-atoms=all` (docs/DESIGN-host-abi.md section 2): atom `i` is element `i`, so `[r h @hv_param]
/// -> [print h]` takes a bang element among floats, a symbol element anywhere (`x`, `late`: the message box names
/// them), a lone bang atom as the bang, and a bang into the `@hv_param` receive; a string the patch does not name
/// answers 0. At `float` the same calls answer 0 but the floats. The arms: a bang (header 0) and the typed
/// lists, each in the target's `host_hdrs`, none at `float`.
#[test]
fn hvcc_typed_elements_at_all() {
    use pdlang_control::control::{with_host_atoms, HostAtoms, QTarget};
    const P: &str =
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 r h @hv_param;\n#X obj 10 40 print h;\n\
#X msg 100 10 x late;\n#X connect 0 0 1 0;\n";
    let (x, late, nope) = (c"x", c"late", c"nope");
    let s = |c: &std::ffi::CStr| Atom {
        ty: 2,
        f: 0.0,
        s: c.as_ptr(),
    };
    let b = Atom {
        ty: 0,
        f: 0.0,
        s: std::ptr::null(),
    };
    let f = |v: f32| fl(&[v])[0];
    let calls = vec![
        (0, vec![f(1.0), b, f(2.0)]),
        (0, vec![b, s(x)]),
        (0, vec![s(late)]),
        (0, vec![s(late), f(3.0)]),
        (0, vec![b]),
        (0, Vec::new()),
        (0, vec![s(nope)]),
        (0, vec![f(1.0), s(nope)]),
        (0, vec![f(4.0)]),
    ];
    let (desc, rcs, seen) =
        with_host_atoms(HostAtoms::All, || run_patch(P, CompatMode::Hvcc, &calls));
    assert_eq!(index_of(&desc, "h"), 0);
    assert_eq!(rcs, vec![1, 1, 1, 1, 1, 1, 0, 0, 1]);
    let want: Vec<(u32, String, String)> = [
        (0, "1.0 bang 2.0"),
        (64, "bang x"),
        (128, "late"),
        (192, "late 3.0"),
        (256, "bang"),
        (320, "bang"),
        (512, "4.0"),
    ]
    .iter()
    .map(|(t, v)| (*t, "h".to_string(), v.to_string()))
    .collect();
    assert_eq!(seen, want);
    let (_, rcs, seen) =
        with_host_atoms(HostAtoms::Float, || run_patch(P, CompatMode::Hvcc, &calls));
    assert_eq!(rcs, vec![0, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(seen, vec![(512, "h".to_string(), "4.0".to_string())]);
    let hdrs = |atoms: HostAtoms| {
        let mut p = pdparse::parse_patch(P).expect("parses");
        p.compat = CompatMode::Hvcc;
        let q = with_host_atoms(atoms, || pdlang_control::control::ControlPlan::build(&p))
            .expect("lowers")
            .expect("control")
            .queue
            .expect("a queue");
        let h = pdlang_control::control::hv_hash_str("h");
        q.targets
            .iter()
            .find(|t| t.host == Some(h))
            .unwrap()
            .host_hdrs
            .clone()
    };
    let floats: Vec<u32> = (1..=4).map(QTarget::host_header).collect();
    assert_eq!(hdrs(HostAtoms::Float), floats);
    let all = hdrs(HostAtoms::All);
    assert_eq!(&all[..5], &[floats.clone(), vec![0]].concat()[..]);
    for k in [vec![1, 0, 1], vec![0, 2], vec![2], vec![2, 1]] {
        assert!(all.contains(&QTarget::host_sym_header(&k, 0)), "{k:?}");
    }
}

#[test]
fn pdlang_send_delivers_floats_and_a_bang_by_index_hvcc() {
    delivers(CompatMode::Hvcc);
}

#[test]
fn pdlang_send_delivers_floats_and_a_bang_by_index_pdlang() {
    delivers(CompatMode::Pdlang);
}

#[test]
fn pdlang_send_refuses_bad_indices_and_atoms_hvcc() {
    refuses(CompatMode::Hvcc);
}

#[test]
fn pdlang_send_refuses_bad_indices_and_atoms_pdlang() {
    refuses(CompatMode::Pdlang);
}

/// `--max-host-atoms=8` in the pd modes (docs/DESIGN-host-abi.md section 3): a selector message past 4 atoms
/// (`foo 1 2 3 4 5`, `set` with 7 floats) reaches `[route set foo]`'s outlet as Pd's `route_anything` passes it on;
/// 9 atoms, and a selector no arm has, answer 0. Its header holds no id there: the target's `host_sels` pair each
/// symbol-led arm's header (its kinds only) with atom 0's id, which the message carries in word 0, and the arm is found
/// by both (`QTarget::host_arm_sel`). The messages of at most 4 atoms print as at the default 4, where `host_sels`
/// is empty and the id is in the header.
#[test]
fn max_host_atoms_takes_a_selector_past_4_atoms() {
    use pdlang_control::control::{with_host_opts, HostOpts, QTarget};
    const P: &str = "#N canvas 0 0 450 300 12;\n#X obj 20 20 r h3r @hv_param;\n#X obj 20 60 route set foo;\n\
#X obj 20 100 print set;\n#X obj 120 100 print foo;\n#X obj 220 100 print other;\n#X connect 0 0 1 0;\n\
#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n";
    let (set, foo, bar) = (c"set", c"foo", c"bar");
    let s = |c: &std::ffi::CStr| Atom {
        ty: 2,
        f: 0.0,
        s: c.as_ptr(),
    };
    let msg = |sel: &std::ffi::CStr, v: &[f32]| [vec![s(sel)], fl(v)].concat();
    let short = vec![
        (0, msg(set, &[])),
        (0, msg(set, &[3.0])),
        (0, msg(foo, &[1.0, 2.0, 3.0])),
        (0, fl(&[5.0])),
    ];
    let long = vec![
        (0, msg(foo, &[1.0, 2.0, 3.0, 4.0, 5.0])),
        (0, msg(set, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0])),
        (0, msg(set, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0])),
        (0, msg(bar, &[4.0])),
        (0, fl(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0])),
    ];
    let wide = HostOpts {
        max_atoms: 8,
        ..HostOpts::default()
    };
    let plan = |mode: CompatMode, o: HostOpts| {
        let mut p = pdparse::parse_patch(P).expect("parses");
        p.compat = mode;
        with_host_opts(o, || pdlang_control::control::ControlPlan::build(&p))
            .expect("lowers")
            .expect("control")
            .queue
            .expect("a queue")
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (_, rc4, seen4) = run_patch(P, mode, &short);
        assert_eq!(rc4, vec![1; 4], "{mode:?}");
        let calls = [short.clone(), long.clone()].concat();
        let (_, rcs, seen) = with_host_opts(wide.clone(), || run_patch(P, mode, &calls));
        assert_eq!(rcs, vec![1, 1, 1, 1, 1, 1, 0, 0, 1], "{mode:?}");
        assert_eq!(&seen[..seen4.len()], &seen4[..], "{mode:?}");
        let tail: Vec<(String, String)> = seen[seen4.len()..]
            .iter()
            .map(|(_, l, a)| (l.clone(), a.clone()))
            .collect();
        let want = [
            ("foo", "1.0 2.0 3.0 4.0 5.0"),
            ("set", "1.0 2.0 3.0 4.0 5.0 6.0 7.0"),
            ("other", "1.0 2.0 3.0 4.0 5.0 6.0"),
        ];
        let want: Vec<(String, String)> = want
            .iter()
            .map(|(l, a)| (l.to_string(), a.to_string()))
            .collect();
        assert_eq!(tail, want, "{mode:?}");
        // the plan: at 8 every symbol-led arm is found by (kinds-only header, atom 0's id); at 4 none is
        let h = pdlang_control::control::hv_hash_str("h3r");
        let q8 = plan(mode, wide.clone());
        let t8 = q8.targets.iter().find(|t| t.host == Some(h)).unwrap();
        assert_eq!(t8.npay, 8, "{mode:?}");
        let id = |nm: &str| q8.syms.iter().position(|x| x == nm).expect("a symbol id") as u32;
        let foo6 = QTarget::host_sym_header(&[2, 1, 1, 1, 1, 1], 0);
        assert!(t8.host_sels.contains(&(foo6, id("foo"))), "{mode:?}");
        assert!(t8.host_sels.contains(&(foo6, id("set"))), "{mode:?}");
        for (hk, i) in &t8.host_sels {
            assert!(t8.host_arm_sel(*hk, *i).is_some(), "{mode:?} {hk:#x} {i}");
            assert!(t8.host_hdrs.contains(hk), "{mode:?}");
        }
        let q4 = plan(mode, HostOpts::default());
        let t4 = q4.targets.iter().find(|t| t.host == Some(h)).unwrap();
        assert!(t4.host_sels.is_empty() && t4.npay == 4, "{mode:?}");
    }
}

/// A counter into `[pd A]` (`inlet~ -> outlet~` under `switch~ 1024`, a region, its `[r sw]` only the host sends to)
/// and `[pd B]` (`block~ 1024`), plus `[r x] -> [sig~]`, all to the `dac~`.
const REGION_SW: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 sig~ 1;\n#X obj 20 50 rpole~ 1;\n\
#N canvas 0 22 450 300 A 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 outlet~;\n#X obj 20 80 switch~ 1024;\n\
#X obj 20 110 r sw;\n#X connect 0 0 1 0;\n#X connect 3 0 2 0;\n#X restore 20 80 pd A;\n\
#N canvas 0 22 450 300 B 0;\n#X obj 20 20 inlet~;\n#X obj 20 50 outlet~;\n#X obj 20 80 block~ 1024;\n\
#X connect 0 0 1 0;\n#X restore 20 110 pd B;\n#X obj 20 140 dac~;\n#X obj 200 20 r x;\n#X obj 200 50 sig~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n\
#X connect 5 0 6 0;\n#X connect 6 0 4 0;\n";

/// In the pd modes the host-only receive of a region `switch~` takes its floats but no bang: Pd runs the canvas once
/// at a bang (`block_bang`), off the tick grid, which the region does not model, so the bang is refused at the call.
/// Its index word has bit 16 (the bang) clear and bit 17 (one float) set; a plain receiver keeps its bang.
#[test]
fn a_region_switch_receive_takes_no_host_bang() {
    use pdlang_control::control::with_host_receives;
    let recv = || Some(vec!["sw".to_string(), "x".to_string()]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", REGION_SW).expect("parses");
        p.compat = mode;
        let q = with_host_receives(recv(), || {
            let front = plan_front(&p, crate::compile::Abi::Ctx).expect("front");
            front
                .run(|| pdlang_control::control::ControlPlan::build(front.ctl_patch()))
                .expect("control")
        })
        .expect("a plan")
        .queue
        .expect("a queue");
        let w = crate::lower::queue_init::host_index_table(&q);
        let word = |n: &str| {
            let h = pdlang_control::control::hv_hash_str(n);
            w[q.params.iter().position(|e| e.hash == h).expect("an entry")]
        };
        let (sw, x) = (word("sw"), word("x"));
        assert_eq!((sw >> 16 & 1, sw >> 17 & 1), (0, 1), "{mode:?} sw {sw:#x}");
        assert_eq!(x >> 16 & 1, 1, "{mode:?} x {x:#x}");
        let (desc, _, _) = with_host_receives(recv(), || run_parsed(&p, &[]));
        let (sw, x) = (index_of(&desc, "sw"), index_of(&desc, "x"));
        let calls = [(sw, Vec::new()), (sw, fl(&[1.0])), (x, Vec::new())];
        let (_, rcs, _) = with_host_receives(recv(), || run_parsed(&p, &calls));
        assert_eq!(rcs, vec![0, 1, 1], "{mode:?}");
    }
}
