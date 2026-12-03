use super::*;
use std::cell::RefCell;

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

/// `pdlang_param_info_t` (docs/STATE-ABI.md "Host parameters").
#[repr(C)]
struct Info {
    name: *const std::os::raw::c_char,
    hash: u32,
    ty: i32,
    min: f32,
    max: f32,
    def: f32,
    raw: *const std::os::raw::c_char,
    vtype: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
    /// The running module's descriptor, (name, hash, type) per index, which [`send_hook`] reads the send's entry from.
    static DESC: RefCell<Vec<(String, u32, i32)>> = const { RefCell::new(Vec::new()) };
    /// Each host output call's send index and atom count, in call order.
    static RAW: RefCell<Vec<(i32, i32)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn print_hook(
    _c: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const Atom,
    n: i32,
) {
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

/// The host output hook: labels the call as the reference machine does, by the hash of the descriptor entry its index
/// names, when that entry is an output one (type 1, 3 or 5) whose hash is its name's and every atom is a float (type
/// 1, `s` NULL); any other call is a `BAD` line, which no reference trace holds.
extern "C" fn send_hook(_c: *mut u8, send: i32, ts: u32, a: *const Atom, n: i32) {
    let atoms: &[Atom] = if n > 0 {
        unsafe { std::slice::from_raw_parts(a, n as usize) }
    } else {
        &[]
    };
    let v: Vec<String> = atoms.iter().map(|x| format!("{:?}", x.f)).collect();
    let floats = atoms.iter().all(|x| x.ty == 1 && x.s.is_null());
    let l = DESC.with(|d| match d.borrow().get(send as usize) {
        Some((name, hash, 1 | 3 | 5))
            if floats && *hash == pdlang_control::control::hv_hash_str(name) =>
        {
            format!("{}{:08x}", pdlang_control::control::HOST_SEND_LABEL, hash)
        }
        e => format!("BAD send {send} entry {e:?} floats {floats}"),
    });
    RAW.with(|r| r.borrow_mut().push((send, n)));
    SEEN.with(|s| s.borrow_mut().push((ts, l, v.join(" "))));
}

/// The module's descriptor through its `pdlang_param_info`: (name, hash, type) per index; empty without one.
fn descriptor(ee: &inkwell::execution_engine::ExecutionEngine) -> Vec<(String, u32, i32)> {
    type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;
    let Ok(f) = (unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }) else {
        return Vec::new();
    };
    let n = unsafe { f.call(0, std::ptr::null_mut()) };
    (0..n)
        .map(|i| {
            let mut x = Info {
                name: std::ptr::null(),
                hash: 0,
                ty: -1,
                min: f32::NAN,
                max: f32::NAN,
                def: f32::NAN,
                raw: std::ptr::null(),
                vtype: std::ptr::null(),
            };
            unsafe { f.call(i, &mut x) };
            let name = unsafe { std::ffi::CStr::from_ptr(x.name) }
                .to_string_lossy()
                .into_owned();
            (name, x.hash, x.ty)
        })
        .collect()
}

type Ev = pdlang_control::control::HostEvent;

/// A param_vectors.py event list: a receiver NAME is hashed with hvcc's hash (pdlang's
/// `hv_hash_str`, unit-tested against hvcc's constants since cycle 54).
fn events(text: &str) -> Vec<Ev> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                match t[1].strip_prefix("0x") {
                    Some(h) => u32::from_str_radix(h, 16).unwrap(),
                    None => pdlang_control::control::hv_hash_str(t[1]),
                },
                t[2].parse().unwrap(),
                t[3..].iter().map(|x| x.parse().unwrap()).collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}

fn engine<'c>(
    ctx: &'c Context,
    pd: &str,
) -> (Module<'c>, inkwell::execution_engine::ExecutionEngine<'c>) {
    engine_patch(ctx, &pdparse::parse_patch(pd).unwrap())
}

fn engine_patch<'c>(
    ctx: &'c Context,
    patch: &pdparse::Patch,
) -> (Module<'c>, inkwell::execution_engine::ExecutionEngine<'c>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let m = build_ctx_module_from_graph_seeded(ctx, "t", patch, None).expect("lowers");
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
    (m, ee)
}

/// JIT run: prints and host sends in one trace (their order matters); `process n` split
/// into `parts`. Returns (trace, pdlang_send results).
fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    jit_patch(&pdparse::parse_patch(pd).unwrap(), ev, parts)
}

fn jit_patch(
    patch: &pdparse::Patch,
    ev: &[Ev],
    parts: &[u32],
) -> (Vec<(u32, String, String)>, Vec<i32>) {
    let ctx = Context::create();
    let (_m, ee) = engine_patch(&ctx, patch);
    let desc = descriptor(&ee);
    DESC.with(|d| *d.borrow_mut() = desc);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    // exported only with a host receiver
    let send = crate::lower::test_send::HostSend::get(&ee).ok();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 4096];
    SEEN.with(|s| s.borrow_mut().clear());
    RAW.with(|r| r.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut rcs = Vec::new();
    let mut k = 0usize;
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                // by the index of the input entry with the hash, which must exist
                if let Some(s) = &send {
                    rcs.push(unsafe { s.send_hash(cp, *h, *ms, f) });
                }
            }
            Err(n) => {
                let mut left = *n;
                while left > 0 {
                    let c = parts[k % parts.len()].min(left);
                    k += 1;
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    left -= c;
                }
            }
        }
    }
    (SEEN.with(|s| s.borrow().clone()), rcs)
}

fn plan(pd: &str) -> pdlang_control::control::QueuePlan {
    pdlang_control::control::ControlPlan::build(&pdparse::parse_patch(pd).unwrap())
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan")
}

fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    reference_patch(&pdparse::parse_patch(pd).unwrap(), ev)
}

fn reference_patch(patch: &pdparse::Patch, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    let (p, rc) = pdlang_control::control::ControlPlan::build(patch)
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan")
        .run_host(48000.0, ev);
    let p = p
        .into_iter()
        .map(|(ts, l, v)| {
            let a: Vec<String> = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::Bang => "bang".to_string(),
                    pdlang_control::control::TVal::F(f) => format!("{:?}", f),
                    pdlang_control::control::TVal::S(s) => s.clone(),
                })
                .collect();
            (ts, l, a.join(" "))
        })
        .collect();
    (p, rc)
}

const PROBES: [&str; 6] = [
    "p58a_two_params_one_instant",
    "p58b_del_to_param_send",
    "p58c_owl_default_quirk",
    "p58d_digit_name_event_out",
    "p58e_heavytest_ctl",
    "p58f_unconnected_externs",
];

fn probe(p: &str) -> (String, String) {
    let b = format!(
        "{}/harness/testdata/hvparam-cycle58/probes/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        p
    );
    (
        std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
        std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
    )
}

/// Every cycle-58 probe, in hvcc and pdlang mode: the JIT's prints + host sends (each send labelled by the hash of
/// the output entry its index names, [`send_hook`]) and send results equal the reference machine, for block
/// partitions 1024 and 1,7,64,480,13; a bang (n = 0) reaches an @hv_event receiver; n = 0 to a float-only receiver
/// and 5 floats are refused (0).
#[test]
fn jit_equals_reference_host_params() {
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        for p in PROBES {
            let (pd, evs) = probe(p);
            let mut patch = pdparse::parse_patch(&pd).unwrap();
            patch.compat = mode;
            let mut ev = events(&evs);
            ev.push(Err(64));
            let want = reference_patch(&patch, &ev);
            assert!(!want.0.is_empty(), "{}", p);
            assert_eq!(jit_patch(&patch, &ev, &[1024]), want, "{p} {mode:?}");
            assert_eq!(
                jit_patch(&patch, &ev, &[1, 7, 64, 480, 13]),
                want,
                "{p} {mode:?}"
            );
        }
    }
    let (pd, _) = probe("p58a_two_params_one_instant");
    let a = pdlang_control::control::hv_hash_str("A");
    let b = pdlang_control::control::hv_hash_str("B");
    let ev = vec![
        Ok((a, 0.0, vec![])),
        Ok((a, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])),
        Ok((b, 0.0, vec![])),
        Err(16),
    ];
    // hvcc mode at `--host-atoms=float`: n = 0 to the float-only `@hv_param` receiver is refused; at `all` (hvcc's
    // hv_sendBangToReceiver) and in the pd modes every host receiver takes a bang (as `[r A]` passes one on), so
    // there it prints.
    use pdlang_control::control::{with_host_atoms, HostAtoms};
    let mut hv = pdparse::parse_patch(&pd).unwrap();
    hv.compat = pdparse::CompatMode::Hvcc;
    let (p, rc) = with_host_atoms(HostAtoms::Float, || jit_patch(&hv, &ev, &[16]));
    assert_eq!(rc, vec![0, 0, 1]);
    assert_eq!(p, vec![(0, "B".to_string(), "bang".to_string())]);
    assert_eq!(
        (p, rc),
        with_host_atoms(HostAtoms::Float, || reference_patch(&hv, &ev))
    );
    let (p, rc) = jit_patch(&hv, &ev, &[16]);
    assert_eq!(rc, vec![1, 0, 1]);
    assert_eq!(
        p,
        vec![
            (0, "A".to_string(), "bang".to_string()),
            (0, "B".to_string(), "bang".to_string())
        ]
    );
    assert_eq!((p, rc), reference_patch(&hv, &ev));
    let (p, rc) = jit(&pd, &ev, &[16]);
    assert_eq!(rc, vec![1, 0, 1]);
    assert_eq!(
        p,
        vec![
            (0, "A".to_string(), "bang".to_string()),
            (0, "B".to_string(), "bang".to_string())
        ]
    );
    assert_eq!((p, rc), reference(&pd, &ev));
}

/// The JIT's `pdlang_param_info` returns the plan's descriptor field by field (and the count
/// for a NULL info, hvcc's "invalid parameter index" entry past the end).
#[test]
fn param_info_reads_back_the_plan() {
    type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;
    let s = |p: *const std::os::raw::c_char| {
        unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned()
    };
    for p in PROBES {
        let (pd, _) = probe(p);
        let want = plan(&pd).params;
        assert!(!want.is_empty(), "{}", p);
        let ctx = Context::create();
        let (_m, ee) = engine(&ctx, &pd);
        let f = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.expect("exported");
        let n = unsafe { f.call(0, std::ptr::null_mut()) };
        assert_eq!(n as usize, want.len(), "{}", p);
        for (i, w) in want.iter().enumerate() {
            let mut x = Info {
                name: std::ptr::null(),
                hash: 0,
                ty: -1,
                min: f32::NAN,
                max: f32::NAN,
                def: f32::NAN,
                raw: std::ptr::null(),
                vtype: std::ptr::null(),
            };
            assert_eq!(unsafe { f.call(i as i32, &mut x) }, n);
            assert_eq!(
                (
                    s(x.name),
                    x.hash,
                    x.ty as u32,
                    x.min.to_bits(),
                    x.max.to_bits(),
                    x.def.to_bits(),
                    s(x.raw),
                    s(x.vtype)
                ),
                (
                    w.name.clone(),
                    w.hash,
                    w.ptype,
                    w.min.to_bits(),
                    w.max.to_bits(),
                    w.def.to_bits(),
                    w.raw.clone(),
                    w.vtype.clone()
                ),
                "{} entry {}",
                p,
                i
            );
        }
        let mut x = Info {
            name: std::ptr::null(),
            hash: 7,
            ty: 7,
            min: 1.0,
            max: 1.0,
            def: 1.0,
            raw: std::ptr::null(),
            vtype: std::ptr::null(),
        };
        assert_eq!(unsafe { f.call(n, &mut x) }, n);
        assert_eq!(
            (s(x.name), x.hash, x.ty, x.min, s(x.raw)),
            (
                "invalid parameter index".to_string(),
                0,
                0,
                0.0,
                String::new()
            )
        );
    }
}

/// An extern parameter / event send's host output call passes the index of its type-1 / type-3 entry (hvcc's index:
/// the out entries follow the in ones), with float atoms (a bang: n = 0), in hvcc and pdlang mode.
#[test]
fn host_send_passes_the_param_entry_index() {
    let h = pdlang_control::control::hv_hash_str;
    // (probe, the send's entry, its type, each call's atom count)
    let cases: [(&str, &str, i32, Vec<i32>); 2] = [
        ("p58b_del_to_param_send", "Level", 1, vec![1, 1]),
        ("p58d_digit_name_event_out", "Done", 3, vec![0, 0]),
    ];
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        for (p, name, ty, ns) in &cases {
            let (pd, evs) = probe(p);
            let mut patch = pdparse::parse_patch(&pd).unwrap();
            patch.compat = mode;
            let (trace, _) = jit_patch(&patch, &events(&evs), &[64]);
            let desc = DESC.with(|d| d.borrow().clone());
            let i = desc
                .iter()
                .position(|e| e.0 == *name)
                .unwrap_or_else(|| panic!("{p}: no entry `{name}` in {desc:?}"));
            assert_eq!(desc[i], (name.to_string(), h(name), *ty), "{p} {mode:?}");
            let raw = RAW.with(|r| r.borrow().clone());
            let want: Vec<(i32, i32)> = ns.iter().map(|n| (i as i32, *n)).collect();
            assert_eq!(raw, want, "{p} {mode:?} {trace:?}");
            assert!(!trace.iter().any(|t| t.1.starts_with("BAD")), "{trace:?}");
        }
    }
}

/// `pdlang_param_info` has entries ONLY in a module with a host receiver, an extern send or a MIDI output send: a
/// MIDI input module has some (its receiver is a "receive in" entry), a MIDI output-only module has some (its libs'
/// extern sends are no parameters but "send out" entries), a plain queue patch with no host receiver has the stub of
/// 0 entries.
#[test]
fn param_info_only_when_needed() {
    let ctx = Context::create();
    let build = |pd: &str| {
        build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
            .unwrap()
    };
    let (pd, _) = probe("p58b_del_to_param_send");
    let m = build(&pd);
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_param_info"),
        Some(false)
    );
    assert!(m.get_function("pdlang_host_send").is_some());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_param_info"),
        Some(false)
    );
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 pgmout;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_param_info"),
        Some(false)
    );
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n");
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_param_info"),
        Some(true)
    );
    // the render ABI never exports it
    let r = build_module_from_graph(&ctx, "r", &pdparse::parse_patch(&pd).unwrap())
        .expect("the render ABI lowers it");
    assert!(r.get_function("pdlang_param_info").is_none());
}

/// hvcc mode's reading of `@owl` reaches the exported descriptor: `pdlang_param_info` in key
/// order, default (max - min) / 2, the `@owl` value as raw.
#[test]
fn param_info_of_owl_attributes_in_hvcc_mode() {
    type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 print p;\n#X obj 0 0 loadbang;\n\
              #X obj 0 0 r Pot_A @owl A;\n#X obj 0 0 r Pot_B @owl B 0 10;\n\
              #X obj 0 0 r Pot_C @owl C;\n#X obj 0 0 r Pot_D @owl D;\n\
              #X obj 0 0 r Button_1 @owl B1;\n#X obj 0 0 r Button_2 @owl B2;\n\
              #X obj 0 0 s Out @owl F;\n\
              #X connect 2 0 0 0;\n#X connect 3 0 0 0;\n#X connect 4 0 0 0;\n#X connect 5 0 0 0;\n\
              #X connect 6 0 0 0;\n#X connect 7 0 0 0;\n#X connect 1 0 8 0;\n";
    let read = |mode: pdparse::CompatMode| {
        let mut p = pdparse::parse_patch(pd).unwrap();
        p.compat = mode;
        let ctx = Context::create();
        let (_m, ee) = engine_patch(&ctx, &p);
        let f = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.expect("exported");
        let n = unsafe { f.call(0, std::ptr::null_mut()) };
        (0..n)
            .map(|i| {
                let mut x = Info {
                    name: std::ptr::null(),
                    hash: 0,
                    ty: -1,
                    min: f32::NAN,
                    max: f32::NAN,
                    def: f32::NAN,
                    raw: std::ptr::null(),
                    vtype: std::ptr::null(),
                };
                unsafe { f.call(i, &mut x) };
                let s = |p: *const std::os::raw::c_char| {
                    unsafe { std::ffi::CStr::from_ptr(p) }
                        .to_string_lossy()
                        .into_owned()
                };
                format!(
                    "{} {} {} {} {} {}",
                    s(x.name),
                    x.ty,
                    x.min,
                    x.max,
                    x.def,
                    s(x.raw)
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        read(pdparse::CompatMode::Hvcc),
        [
            "Button_1 0 0 1 0.5 B1",
            "Button_2 0 0 1 0.5 B2",
            "Pot_A 0 0 1 0.5 A",
            "Pot_B 0 0 10 5 B",
            "Pot_C 0 0 1 0.5 C",
            "Pot_D 0 0 1 0.5 D",
            "Out 1 0 1 0.5 F",
        ]
    );
}

/// A plain host receiver is a type-4 descriptor entry: hvcc's entries keep their indices and come first, the type-4
/// ones follow by name, each with hvcc's hash of its name (informational) and `pdlang_send` taking its index; a patch
/// with no host receiver has none.
#[test]
fn param_info_lists_plain_receivers_after_hvccs_entries() {
    type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;
    let s = |p: *const std::os::raw::c_char| {
        unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned()
    };
    let head = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 print m;\n#X connect 0 0 1 0;\n";
    let cases: [(&str, Vec<(&str, i32)>); 2] = [
        (
            "#X obj 0 0 r Channel-C;\n#X obj 0 0 print c;\n#X obj 0 0 r Channel-A;\n#X obj 0 0 print a;\n\
             #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
            vec![("Channel-A", 4), ("Channel-C", 4)],
        ),
        (
            "#X obj 0 0 r zz;\n#X obj 0 0 print z;\n#X obj 0 0 r g @hv_param;\n#X obj 0 0 print g;\n\
             #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n",
            vec![("g", 0), ("zz", 4)],
        ),
    ];
    for (body, want) in cases {
        let pd = format!("{}{}", head, body);
        let ctx = Context::create();
        let (_m, ee) = engine(&ctx, &pd);
        let f = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.expect("exported");
        assert_eq!(
            unsafe { f.call(0, std::ptr::null_mut()) } as usize,
            want.len()
        );
        for (i, (name, ty)) in want.iter().enumerate() {
            let mut x = Info {
                name: std::ptr::null(),
                hash: 0,
                ty: -1,
                min: f32::NAN,
                max: f32::NAN,
                def: f32::NAN,
                raw: std::ptr::null(),
                vtype: std::ptr::null(),
            };
            unsafe { f.call(i as i32, &mut x) };
            assert_eq!((s(x.name), x.ty), (name.to_string(), *ty), "{}", pd);
            assert_eq!(x.hash, pdlang_control::control::hv_hash_str(name));
            if *ty == 4 {
                assert_eq!((x.min, x.max, x.def), (0.0, 0.0, 0.0));
                assert_eq!((s(x.raw), s(x.vtype)), (String::new(), String::new()));
                // `pdlang_send` queues a float to the entry (the test host finds its index by the hash)
                let ev = vec![Ok((x.hash, 0.0, vec![1.0])), Err(64)];
                let (trace, rcs) = jit(&pd, &ev, &[64]);
                assert_eq!(rcs, vec![1], "{} {:?}", name, trace);
            }
        }
    }
    // no host receiver, no extern: the descriptor of 0 entries
    let ctx = Context::create();
    let (m, _ee) = engine(&ctx, head);
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_param_info"),
        Some(true)
    );
}
