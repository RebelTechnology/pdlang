use super::*;
use std::cell::RefCell;

/// `pdlang_atom` (docs/STATE-ABI.md "Host output").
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
    ty: i32,
    min: f32,
    max: f32,
    def: f32,
    raw: *const std::os::raw::c_char,
    vtype: *const std::os::raw::c_char,
}

/// One host output call as the hook got it: (ts, send index, each atom's type, each atom's float, whether every
/// atom's `s` is NULL).
type Call = (u32, i32, Vec<u32>, Vec<f32>, bool);

thread_local! {
    static SEEN: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn send_hook(_c: *mut u8, send: i32, ts: u32, a: *const Atom, n: i32) {
    let atoms: &[Atom] = if n > 0 {
        unsafe { std::slice::from_raw_parts(a, n as usize) }
    } else {
        &[]
    };
    SEEN.with(|s| {
        s.borrow_mut().push((
            ts,
            send,
            atoms.iter().map(|x| x.ty).collect(),
            atoms.iter().map(|x| x.f).collect(),
            atoms.iter().all(|x| x.s.is_null()),
        ))
    });
}

/// A print hook that drops the message (the runs here compare host output calls only).
extern "C" fn print_hook(
    _c: *mut u8,
    _label: *const std::os::raw::c_char,
    _ts: u32,
    _a: *const Atom,
    _n: i32,
) {
}

/// The module's descriptor through its `pdlang_param_info`: (name, hvcc's hash of the name, type) per index, the hash
/// computed here as a host does; empty without one.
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
            let hash = pdlang_control::control::hv_hash_str(&name);
            (name, hash, x.ty)
        })
        .collect()
}

/// A call's (ts, hash, floats) read through the descriptor, after checking the contract: the index names an output
/// entry of type `want_ty`, and every atom is a float (type 1, `s` NULL).
fn by_entry(desc: &[(String, u32, i32)], c: &Call, want_ty: &[i32]) -> (u32, u32, Vec<f32>) {
    let (ts, send, tys, fs, null_s) = c;
    let (name, hash, ty) = desc
        .get(*send as usize)
        .unwrap_or_else(|| panic!("send index {send} past the descriptor's {}", desc.len()));
    assert!(want_ty.contains(ty), "entry {send} `{name}` has type {ty}");
    assert!(tys.iter().all(|t| *t == 1) && *null_s, "{name}: {tys:?}");
    (*ts, *hash, fs.clone())
}

type Ev = pdlang_control::control::HostEvent;

fn events(text: &str) -> Vec<Ev> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                u32::from_str_radix(t[1], 16).unwrap(),
                t[2].parse().unwrap(),
                t[3..]
                    .iter()
                    .map(|x| if *x == "?" { 0.0 } else { x.parse().unwrap() })
                    .collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}

fn parse(pd: &str, mode: pdparse::CompatMode) -> pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).unwrap();
    p.compat = mode;
    p
}

/// JIT run of a print-less MIDI output patch, `process n` split into `parts`: each host output call as (ts, the
/// hash of its descriptor entry, floats), every entry a MIDI output's (type 5).
fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> Vec<(u32, u32, Vec<f32>)> {
    jit_mode(pd, pdparse::CompatMode::default(), ev, parts)
}

fn jit_mode(
    pd: &str,
    mode: pdparse::CompatMode,
    ev: &[Ev],
    parts: &[u32],
) -> Vec<(u32, u32, Vec<f32>)> {
    let (desc, calls) = jit_calls(pd, mode, ev, parts);
    calls.iter().map(|c| by_entry(&desc, c, &[5])).collect()
}

/// The JIT run of [`jit_mode`]: the module's descriptor and the hook's raw calls.
fn jit_calls(
    pd: &str,
    mode: pdparse::CompatMode,
    ev: &[Ev],
    parts: &[u32],
) -> (Vec<(String, u32, i32)>, Vec<Call>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = parse(pd, mode);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m
        .get_function("pdlang_host_send")
        .expect("send hook import");
    ee.add_global_mapping(&f, send_hook as *const () as usize);
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, print_hook as *const () as usize);
    }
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
    unsafe { init.call(cp, 48000.0) };
    let mut k = 0usize;
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                // by the index of the input entry with the hash; one no entry has is not sent (as tests/host.c)
                if let Some((s, i)) = send.as_ref().and_then(|s| Some((s, s.index_of_hash(*h)?))) {
                    unsafe { s.send(cp, i, *ms, f) };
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
    (descriptor(&ee), SEEN.with(|s| s.borrow().clone()))
}

fn reference(pd: &str, ev: &[Ev]) -> Vec<(u32, u32, Vec<f32>)> {
    reference_mode(pd, pdparse::CompatMode::default(), ev)
}

fn reference_mode(pd: &str, mode: pdparse::CompatMode, ev: &[Ev]) -> Vec<(u32, u32, Vec<f32>)> {
    let q = pdlang_control::control::ControlPlan::build(&parse(pd, mode))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    q.run_host(48000.0, ev)
        .0
        .into_iter()
        .map(|(ts, l, v)| {
            let h = l
                .strip_prefix(pdlang_control::control::HOST_SEND_LABEL)
                .expect("only host sends");
            let f = v
                .iter()
                .map(|x| match x {
                    pdlang_control::control::TVal::F(f) => *f,
                    _ => panic!("float atoms only"),
                })
                .collect();
            (ts, u32::from_str_radix(h, 16).unwrap(), f)
        })
        .collect()
}

/// `$PDLANG_HVCC_SRC/<sub>` in the hvcc checkout (`ci/container.sh` sets the variable); panics naming the variable
/// when it is unset or its checkout lacks `sub`.
fn hvcc_path(sub: &str) -> String {
    let root =
        std::env::var("PDLANG_HVCC_SRC").expect("PDLANG_HVCC_SRC (the hvcc checkout) is not set");
    let p = format!("{root}/{sub}");
    assert!(
        std::path::Path::new(&p).exists(),
        "{p} does not exist: PDLANG_HVCC_SRC={root} is not an hvcc checkout"
    );
    p
}

fn midi_out() -> String {
    hvcc_path("tests/pd/midi_out")
}

/// Every non-skipped test_midi_out vector + probes p55a / p55b, in hvcc and pdlang mode: the JIT's host output calls
/// (ts, the hash of the type-5 entry the call's index names, floats) equal the reference, for block partitions 1024
/// and 1,7,64,480,13.
#[test]
fn jit_equals_reference_host_output() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let tm = std::fs::read_to_string(format!(
        "{}/crates/pdlang-codegen/testdata/midiin/midi_test_events.txt",
        root
    ))
    .unwrap();
    let mut cases: Vec<(String, String)> = std::fs::read_dir(midi_out())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
        .filter(|p| p.file_stem().unwrap() != "test-midiout")
        .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
        .collect();
    assert_eq!(cases.len(), 13);
    for p in ["p55a_two_outs_one_instant", "p55b_noteout_from_del"] {
        let b = format!(
            "{}/testdata/midiout/probes/{}",
            env!("CARGO_MANIFEST_DIR"),
            p
        );
        cases.push((
            std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
            std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
        ));
    }
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        for (pd, evs) in &cases {
            let ev = events(evs);
            let want = reference_mode(pd, mode, &ev);
            assert!(!want.is_empty());
            assert_eq!(jit_mode(pd, mode, &ev, &[1024]), want, "{mode:?}");
            assert_eq!(
                jit_mode(pd, mode, &ev, &[1, 7, 64, 480, 13]),
                want,
                "{mode:?}"
            );
        }
    }
}

/// A MIDI output send's call passes the index of its type-5 entry, which follows hvcc's entries and the type-4 ones:
/// here hvcc's entry `g` is 0, the plain receiver `zz`'s is 1 (type 4), and `__hv_noteout`'s and `__hv_pgmout`'s are 2
/// and 3, by name; each atom is a float (type 1, `s` NULL), in hvcc and pdlang mode.
#[test]
fn host_send_passes_the_entry_index_and_float_atoms() {
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100 3;\n#X obj 0 60 noteout;\n\
              #X msg 90 30 5;\n#X obj 90 60 pgmout;\n#X obj 160 0 r zz;\n#X obj 160 30 print c;\n\
              #X obj 220 0 r g @hv_param;\n#X connect 0 0 1 0;\n#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n\
              #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 7 0 6 0;\n";
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        let (desc, calls) = jit_calls(pd, mode, &[Err(64)], &[64]);
        let h = pdlang_control::control::hv_hash_str;
        assert_eq!(
            desc,
            [
                ("g".to_string(), h("g"), 0),
                ("zz".to_string(), h("zz"), 4),
                ("__hv_noteout".to_string(), h("__hv_noteout"), 5),
                ("__hv_pgmout".to_string(), h("__hv_pgmout"), 5),
            ],
            "{mode:?}"
        );
        let mut by_hash: Vec<_> = calls.iter().map(|c| by_entry(&desc, c, &[5])).collect();
        let mut want = reference_mode(pd, mode, &[Err(64)]);
        by_hash.sort_by_key(|c| c.1);
        want.sort_by_key(|c| c.1);
        assert_eq!(by_hash, want, "{mode:?}");
        let mut got: Vec<(i32, Vec<u32>, Vec<f32>, bool)> = calls
            .into_iter()
            .map(|(_, i, t, f, s)| (i, t, f, s))
            .collect();
        got.sort_by_key(|c| c.0);
        assert_eq!(
            got,
            [
                (2, vec![1, 1, 1], vec![60.0, 100.0, 2.0], true),
                (3, vec![1, 1], vec![4.0, 0.0], true),
            ],
            "{mode:?}"
        );
    }
}

/// The import exists ONLY in a module whose patch sends to a MIDI output name; a MIDI-input-only
/// module and a print / metro module do not declare it.
#[test]
fn host_send_import_only_when_needed() {
    let ctx = Context::create();
    let build = |pd: &str| {
        build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
            .unwrap()
    };
    let m = build(&std::fs::read_to_string(format!("{}/test-noteout.pd", midi_out())).unwrap());
    assert!(m.get_function("pdlang_host_send").is_some());
    assert!(m.get_function("pdlang_host_print").is_none());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 notein;\n#X obj 0 30 print n;\n#X connect 0 0 1 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
    // a MIDI-output-only patch has no host receiver, so its pdlang_send is the stub that refuses every call
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 5;\n#X obj 0 60 pgmout;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert_eq!(
        crate::lower::abi::test_proc::is_zero_stub(&m, "pdlang_send"),
        Some(true)
    );
}

/// The
/// JIT's host output calls of `midiout` (a float, a list of 3 bytes, a bang; a port argument and a port inlet; a MIDI thru)
/// and of a USER send of a LONGER list equal the reference machine's, for block partitions 1024 and 1,7,64,480,13; and the
/// calls themselves are the ones each mode's rule names.
#[test]
fn jit_equals_reference_midiout_and_user_sends() {
    let h_data = 0x6511_DE55u32;
    let h_port = 0x1657_07E4u32;
    let h_note = 0x0D1D_4AC2u32;
    let midiin = "149631be";
    let cases: Vec<(&str, String, String)> = vec![
        (
            "a list of 3 bytes, a float and a bang into the data inlet, a port 2 at init",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiout 2;\n#X obj 0 30 loadbang;\n#X msg 0 60 144 60 100;\n#X msg 60 60 7;\n#X msg 100 60 bang;\n#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 1 0 4 0;\n#X connect 2 0 0 0;\n#X connect 3 0 0 0;\n#X connect 4 0 0 0;\n".into(),
            "process 1024\n".into(),
        ),
        (
            "host MIDI thru, two bytes at two timestamps",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n".into(),
            format!("send {m} 0 144 0\nsend {m} 10 128 0\nprocess 1024\n", m = midiin),
        ),
        (
            "the port inlet after a byte",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X obj 90 0 ctlin;\n#X connect 0 0 1 0;\n#X connect 2 0 1 1;\n".into(),
            format!(
                "send {m} 0 144 0\nsend 41be0f9c 2 5 7 0\nsend {m} 4 60 0\nprocess 1024\n",
                m = midiin
            ),
        ),
        (
            "a user noteout send of a 4-float list",
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 60 100 3 9;\n#X obj 0 60 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n".into(),
            "process 1024\n".into(),
        ),
    ];
    for (what, pd, evs) in &cases {
        let ev = events(evs);
        let want = reference(pd, &ev);
        assert!(!want.is_empty(), "{}", what);
        assert_eq!(jit(pd, &ev, &[1024]), want, "{}", what);
        assert_eq!(jit(pd, &ev, &[1, 7, 64, 480, 13]), want, "{}", what);
    }
    // The first case, call by call (the order among the init-instant calls is hvcc's init order, not pinned here): in
    // hvcc mode the data message as it arrives (the list whole, the bang with no floats) and the port 2 on its own send
    // at init; in the pd modes one `<byte> <port>` call per float atom (port 2 is 1, Pd's `x_portno - 1`), none for the
    // bang and no port send, as Pd's `midiout_list` passes the port with each byte.
    let (_, pd, evs) = &cases[0];
    let calls_of = |mode, h| {
        jit_mode(pd, mode, &events(evs), &[1024])
            .into_iter()
            .filter(|c| c.1 == h)
            .map(|c| c.2)
            .collect::<Vec<Vec<f32>>>()
    };
    assert_eq!(
        calls_of(pdparse::CompatMode::Hvcc, h_data),
        [vec![144.0, 60.0, 100.0], vec![7.0], Vec::<f32>::new()]
    );
    assert_eq!(calls_of(pdparse::CompatMode::Hvcc, h_port), [vec![2.0]]);
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        assert_eq!(
            calls_of(mode, h_data),
            [
                vec![144.0, 1.0],
                vec![60.0, 1.0],
                vec![100.0, 1.0],
                vec![7.0, 1.0]
            ]
        );
        assert!(calls_of(mode, h_port).is_empty());
    }
    // The last case: the whole 4-float list reaches the host (the test hook reads the first 3).
    let (_, pd, evs) = &cases[3];
    let got = jit(pd, &events(evs), &[1024]);
    assert_eq!(got, [(0, h_note, vec![60.0, 100.0, 3.0, 9.0])]);
}

/// The import exists in a module with `midiout` and in one with only a USER `s __hv_<x>out @hv_param`; a user
/// `s __hv_midiout @hv_param` is no host parameter (no type 1 / 3 entry), as hvcc filters it from its out parameters
/// (MO15), but a "send out" entry (type 5) like `midiout`'s own sends.
#[test]
fn host_send_import_for_midiout_and_user_sends() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let build = |pd: &str| {
        build_ctx_module_from_graph_seeded(&ctx, "t", &pdparse::parse_patch(pd).unwrap(), None)
            .unwrap()
    };
    let entries = |m: &inkwell::module::Module| {
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        if let Some(f) = m.get_function("pdlang_host_send") {
            ee.add_global_mapping(&f, send_hook as *const () as usize);
        }
        descriptor(&ee)
            .into_iter()
            .map(|(n, _, t)| (n, t))
            .collect::<Vec<_>>()
    };
    // the `midiin` receiver's "receive in" entry, then the `midiout` send's "send out" entry: the pd modes (this parse's
    // default) pass the port with each byte, so `midiout` has no `__hv_midioutport` send there
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 midiin;\n#X obj 0 30 midiout;\n#X connect 0 0 1 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert_eq!(
        entries(&m),
        [
            ("__hv_midiin".to_string(), 4),
            ("__hv_midiout".to_string(), 5)
        ]
    );
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 144;\n#X obj 0 60 s __hv_midiout @hv_param;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n");
    assert!(m.get_function("pdlang_host_send").is_some());
    assert_eq!(entries(&m), [("__hv_midiout".to_string(), 5)]);
    // a plain (non-extern) send to the same name is no host call.
    let m = build("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 144;\n#X obj 0 60 s __hv_midiout;\n#X obj 90 60 r __hv_midiout;\n#X obj 90 90 print r;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n");
    assert!(m.get_function("pdlang_host_send").is_none());
}

/// `--host-send=out` (docs/DESIGN-host-abi.md section 6): the plain `[s out]` calls the hook with the index of the
/// type-5 entry `out` (after hvcc's entries `hin`, `hin2`), at the dispatch's ts, with the message's floats (a bang
/// none), as the reference machine does, in hvcc and pdlang mode; without the flag the module has no hook and no
/// such entry.
#[test]
fn host_send_flag_calls_the_hook_with_the_names_entry() {
    use pdlang_control::control::{with_host_opts, with_host_receives, HostOpts};
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r hin @hv_param;\n#X obj 0 30 s out;\n#X obj 90 0 r out;\n\
              #X obj 90 30 print o;\n#X obj 160 0 r hin2 @hv_param;\n#X obj 160 30 t b;\n#X obj 160 60 s out;\n\
              #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    let h = pdlang_control::control::hv_hash_str;
    let ev: Vec<Ev> = vec![
        Ok((h("hin"), 0.0, vec![1.0])),
        Err(64),
        Ok((h("hin"), 0.0, vec![2.0, 3.0])),
        Err(64),
        Ok((h("hin2"), 0.0, vec![7.0])),
        Err(64),
    ];
    let opts = HostOpts {
        sends: vec!["out".to_string()],
        ..HostOpts::default()
    };
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        // The public driver's exposure: `[r out]` (it has an in-patch sender) is no host receiver.
        let exposed = || Some(Vec::new());
        let (desc, calls) = with_host_receives(exposed(), || {
            with_host_opts(opts.clone(), || jit_calls(pd, mode, &ev, &[64]))
        });
        assert_eq!(
            desc,
            [
                ("hin".to_string(), h("hin"), 0),
                ("hin2".to_string(), h("hin2"), 0),
                ("out".to_string(), h("out"), 5),
            ],
            "{mode:?}"
        );
        let got: Vec<(u32, i32, Vec<f32>)> = calls
            .iter()
            .map(|(ts, i, t, f, s)| {
                assert!(t.iter().all(|t| *t == 1) && *s, "{mode:?}");
                (*ts, *i, f.clone())
            })
            .collect();
        assert_eq!(
            got,
            [(0, 2, vec![1.0]), (64, 2, vec![2.0, 3.0]), (128, 2, vec![])],
            "{mode:?}"
        );
        let by_hash: Vec<_> = calls.iter().map(|c| by_entry(&desc, c, &[5])).collect();
        let want = with_host_receives(exposed(), || {
            with_host_opts(opts.clone(), || {
                pdlang_control::control::ControlPlan::build(&parse(pd, mode))
                    .unwrap()
                    .unwrap()
                    .queue
                    .expect("a queue plan")
                    .run_host(48000.0, &ev)
                    .0
            })
        });
        let want: Vec<(u32, u32, Vec<f32>)> = want
            .into_iter()
            .filter_map(|(ts, l, v)| {
                let hx = l.strip_prefix(pdlang_control::control::HOST_SEND_LABEL)?;
                let f = v
                    .iter()
                    .map(|x| match x {
                        pdlang_control::control::TVal::F(f) => *f,
                        _ => panic!("float atoms only"),
                    })
                    .collect();
                Some((ts, u32::from_str_radix(hx, 16).unwrap(), f))
            })
            .collect();
        assert_eq!(by_hash, want, "{mode:?}");
        // Without the flag: no hook, no type-5 entry.
        let ctx = Context::create();
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &parse(pd, mode), None).unwrap();
        assert!(m.get_function("pdlang_host_send").is_none(), "{mode:?}");
    }
}
