use super::*;
use crate::lower::test_send::{Atom, HostSend};
use std::cell::RefCell;

thread_local! {
    static SEEN: RefCell<Vec<(u32, String, String)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hook(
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

/// The send result [`jit`] records for a hash no input entry of the descriptor has: `pdlang_send` has no index to
/// send it to, so it is not sent (hvcc queues such a message and drops it: the reference answers 1, see [`vs_reference`]).
const NO_ENTRY: i32 = -1;

/// JIT run: a `process n` is split into `parts` block sizes; returns (prints, send results). Each `send` goes through
/// `pdlang_send` to the input entry with the event's hash, [`NO_ENTRY`] for a hash no input entry has.
fn jit(pd: &str, ev: &[Ev], parts: &[u32]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pdparse::parse_patch_hvcc(pd).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = m.get_function("pdlang_host_print").expect("print hook");
    ee.add_global_mapping(&f, hook as *const () as usize);
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let send = HostSend::get(&ee).expect("exported");
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 4096];
    SEEN.with(|s| s.borrow_mut().clear());
    unsafe { init.call(cp, 48000.0) };
    let mut rcs = Vec::new();
    let mut k = 0usize;
    for e in ev {
        match e {
            Ok((h, ms, f)) => rcs.push(match send.index_of_hash(*h) {
                Some(i) => unsafe { send.send(cp, i, *ms, f) },
                None => NO_ENTRY,
            }),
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

fn reference(pd: &str, ev: &[Ev]) -> (Vec<(u32, String, String)>, Vec<i32>) {
    let q = pdlang_control::control::ControlPlan::build(&pdparse::parse_patch_hvcc(pd).unwrap())
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    let (p, rc) = q.run_host(48000.0, ev);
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

type Run = (Vec<(u32, String, String)>, Vec<i32>);

/// The reference run `want` as [`jit`] answers it beside `got`: each send `got` did not make ([`NO_ENTRY`], a hash
/// with no input entry) is one the reference queues and drops (answer 1), shown as [`NO_ENTRY`]; the prints as they are.
fn vs_reference(got: &Run, want: &Run) -> Run {
    assert_eq!(got.1.len(), want.1.len(), "one result per send");
    let rcs = got
        .1
        .iter()
        .zip(&want.1)
        .map(|(g, w)| {
            if *g == NO_ENTRY {
                assert_eq!(*w, 1, "a hash with no input entry: queued and dropped");
                NO_ENTRY
            } else {
                *w
            }
        })
        .collect();
    (want.0.clone(), rcs)
}

/// `jit(pd, ev, parts)` equals the reference run `want` ([`vs_reference`]).
fn assert_jit(pd: &str, ev: &[Ev], parts: &[u32], want: &Run, what: &str) {
    let got = jit(pd, ev, parts);
    assert_eq!(got, vs_reference(&got, want), "{what}");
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

fn midi() -> String {
    hvcc_path("tests/pd/midi")
}

/// Every test_midi vector + probes p54a-d: the JIT (prints AND send results) equals the
/// reference, for block partitions 1024 and 1,7,64,480,13; the result codes 1 / 0 / full.
#[test]
fn jit_equals_reference_host_input() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let tm = std::fs::read_to_string(format!(
        "{}/crates/pdlang-codegen/testdata/midiin/midi_test_events.txt",
        root
    ))
    .unwrap();
    let mut cases: Vec<(String, String)> = std::fs::read_dir(midi())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "pd").unwrap_or(false))
        .map(|p| (std::fs::read_to_string(&p).unwrap(), tm.clone()))
        .collect();
    assert_eq!(cases.len(), 14);
    for p in [
        "p54a_two_notein",
        "p54b_chan_filter_chain",
        "p54c_host_vs_del",
        "p54d_touch_int",
    ] {
        let b = format!(
            "{}/testdata/midiin/probes/{}",
            env!("CARGO_MANIFEST_DIR"),
            p
        );
        cases.push((
            std::fs::read_to_string(format!("{}.pd", b)).unwrap(),
            std::fs::read_to_string(format!("{}.events.txt", b)).unwrap(),
        ));
    }
    for (pd, evs) in &cases {
        let mut ev = events(evs);
        // result codes: an unknown hash (the reference's 1; no input entry, not sent), 5 floats (0)
        ev.insert(0, Ok((0x0BAD_F00D, 0.0, vec![1.0])));
        ev.insert(0, Ok((0x67E3_7CA3, 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])));
        ev.push(Err(64));
        let want = reference(pd, &ev);
        assert_jit(pd, &ev, &[1024], &want, "jit 1024");
        assert_jit(pd, &ev, &[1, 7, 64, 480, 13], &want, "jit parts");
    }
    // more than HOST_NODES pending: the 257th send returns 0, in IR as in the reference
    let pd = std::fs::read_to_string(format!("{}/test-touchin.pd", midi())).unwrap();
    let mut ev: Vec<Ev> = (0..pdlang_control::control::HOST_NODES + 1)
        .map(|i| Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])))
        .collect();
    ev.push(Err(2));
    let (p, rc) = jit(&pd, &ev, &[1024]);
    assert_eq!((p.clone(), rc.clone()), reference(&pd, &ev));
    assert!(!rc.contains(&NO_ENTRY));
    assert_eq!(rc.iter().filter(|r| **r == 0).count(), 1);
    assert_eq!(p.len(), pdlang_control::control::HOST_NODES as usize); // one `pack` print per message
}

/// `--max-host-pending=K` sizes the reserve: at K = 16 the 17th pending send returns 0, in IR as in the reference,
/// and the queue holds 240 nodes fewer than at the default.
#[test]
fn max_host_pending_bounds_the_pending_host_messages() {
    use pdlang_control::control::{with_host_opts, HostOpts, HOST_NODES};
    let pd = std::fs::read_to_string(format!("{}/test-touchin.pd", midi())).unwrap();
    let k = 16u32;
    let mut ev: Vec<Ev> = (0..k + 1)
        .map(|i| Ok((0x5539_25BD, 0.0, vec![i as f32, 0.0])))
        .collect();
    ev.push(Err(2));
    let opts = HostOpts {
        max_pending: k,
        ..HostOpts::default()
    };
    let (p, rc) = with_host_opts(opts.clone(), || jit(&pd, &ev, &[1024]));
    assert_eq!(
        (p.clone(), rc.clone()),
        with_host_opts(opts.clone(), || reference(&pd, &ev))
    );
    assert_eq!(rc.iter().filter(|r| **r == 0).count(), 1);
    assert_eq!(*rc.last().unwrap(), 0);
    assert_eq!(p.len(), k as usize);
    let cap = |o: HostOpts| {
        let patch = pdparse::parse_patch_hvcc(&pd).unwrap();
        with_host_opts(o, || {
            pdlang_control::control::ControlPlan::build(&patch)
                .unwrap()
                .and_then(|c| c.queue)
                .expect("a queue plan")
                .capacity
        })
    };
    assert_eq!(cap(HostOpts::default()) - cap(opts), HOST_NODES - k);
}

/// The entry point and the descriptor are real ONLY in a patch with a host receiver; every other ctx module
/// defines both as stubs that answer 0 (`pdlang_send` refuses, `pdlang_param_info` has 0 entries).
#[test]
fn send_entry_only_with_host_receivers() {
    use crate::lower::abi::test_proc::is_zero_stub;
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 metro 10;\n#X obj 0 30 print m;\n#X obj 0 60 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 0 0;\n";
    let m = build_ctx_module_from_graph_seeded(
        &ctx,
        "t",
        &pdparse::parse_patch_hvcc(pd).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(is_zero_stub(&m, "pdlang_send"), Some(true));
    assert_eq!(is_zero_stub(&m, "pdlang_param_info"), Some(true));
    assert!(m.get_function("pdlang_q_send").is_none());
    // The stubs answer 0 when called, and the descriptor stub leaves `info` untouched.
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SendFn = unsafe extern "C" fn(*mut u8, i32, f64, *const u8, i32) -> i32;
    type InfoFn = unsafe extern "C" fn(i32, *mut u8) -> i32;
    let send = unsafe { ee.get_function::<SendFn>("pdlang_send") }.unwrap();
    let info = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }.unwrap();
    let mut ctxbuf = [0u8; 16];
    let mut atoms = [0u8; 48];
    for (i, n) in [(0, 0), (0, 1), (-1, 1), (7, 4)] {
        assert_eq!(
            unsafe { send.call(ctxbuf.as_mut_ptr(), i, 0.0, atoms.as_mut_ptr(), n) },
            0
        );
    }
    assert_eq!(unsafe { info.call(0, std::ptr::null_mut()) }, 0);
    let mut buf = [0xA5u8; 64];
    assert_eq!(unsafe { info.call(0, buf.as_mut_ptr()) }, 0);
    assert!(buf.iter().all(|b| *b == 0xA5));
}

/// A module with a host receiver defines `pdlang_send` (by descriptor index), never the removed hash-addressed
/// `pdlang_send_message`, nor the by-hash target select `pdlang_q_send`; hvcc mode's `bang~` (a `__hv_bang~` host
/// target) posts its bang through `pdlang_q_push`, in the ctx and the render ABI.
#[test]
fn a_host_receiver_has_pdlang_send_and_no_hash_dispatch() {
    let ctx = Context::create();
    let recv = "#N canvas 0 0 100 100 10;\n#X obj 0 0 r pin;\n#X obj 0 30 print p;\n#X obj 50 0 r q @hv_param;\n\
                #X obj 50 30 print q;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    let bang =
        "#N canvas 0 0 100 100 10;\n#X obj 0 0 bang~;\n#X obj 0 30 print b;\n#X connect 0 0 1 0;\n";
    for mode in [pdparse::CompatMode::Hvcc, pdparse::CompatMode::Pdlang] {
        let mut p = pdparse::parse_patch(recv).unwrap();
        p.compat = mode;
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).unwrap();
        m.verify().unwrap();
        let ir = m.print_to_string().to_string();
        assert!(ir.contains("define i32 @pdlang_send("), "{mode:?}");
        assert!(!ir.contains("pdlang_send_message"), "{mode:?}");
        assert!(m.get_function("pdlang_q_send").is_none(), "{mode:?}");
        assert!(m.get_function("pdlang_q_push").is_some(), "{mode:?}");
    }
    let p = pdparse::parse_patch_hvcc(bang).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).unwrap();
    m.verify().unwrap();
    assert!(m.get_function("pdlang_q_send").is_none());
    assert!(m.get_function("pdlang_q_push").is_some());
    let ir = m.print_to_string().to_string();
    let at = ir
        .find("define void @pdlang_process(")
        .expect("pdlang_process");
    let body = &ir[at..at + ir[at..].find("\n}\n").unwrap()];
    assert!(
        body.contains("@pdlang_q_push("),
        "pdlang_process posts the __hv_bang~ bang"
    );
    let r = build_module_from_graph(&ctx, "r", &p).unwrap();
    assert!(r.get_function("pdlang_q_send").is_none());
    assert!(r.get_function("pdlang_q_push").is_some());
}

/// A plain `r NAME` that nothing in the patch
/// sends to is a host receiver. The JIT equals the reference machine on the three trace probes (p93a-c, the goldens hvcc's own
/// build agrees with) for two block partitions, and the result codes are `pdlang_send`'s: 1 queued, 0 for five floats; a hash with
/// no receiver has no input entry to send to (the reference answers 1: hvcc queues and drops it).
#[test]
fn jit_equals_reference_plain_host_receivers() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let h = |n: &str| pdlang_control::control::hv_hash_str(n);
    let probe = |n: &str| {
        std::fs::read_to_string(format!(
            "{}/crates/pdlang-codegen/testdata/hostr/probes/{}.pd",
            root, n
        ))
        .unwrap()
    };
    let strs = |v: &[(u32, &str, &str)]| -> Vec<(u32, String, String)> {
        v.iter()
            .map(|(t, l, x)| (*t, l.to_string(), x.to_string()))
            .collect()
    };
    type Prints = Vec<(u32, String, String)>;
    type Case = (&'static str, Vec<Ev>, Prints, Vec<i32>);
    let cases: Vec<Case> = vec![
        (
            "p93a_unsent_print",
            vec![
                Ok((h("hostA"), 0.0, vec![3.0])),
                Ok((h("hostA"), 0.0, vec![])),
                Ok((h("hostA"), 0.0, vec![1.0, 2.0])),
                Ok((h("Channel-B"), 0.0, vec![0.5])),
                Err(64),
                Ok((h("hostA"), 1.5, vec![7.0])),
                Ok((h("Channel-B"), 0.0, vec![-2.0])),
                Ok((0x0BAD_F00D, 0.0, vec![1.0])),
                Ok((h("hostA"), 0.0, vec![1.0, 2.0, 3.0, 4.0, 5.0])),
                Err(128),
            ],
            strs(&[
                (0, "A", "3.0"),
                (0, "A", "bang"),
                (0, "A", "1.0 2.0"),
                (0, "B", "0.5"),
                (64, "B", "-2.0"),
                (136, "A", "7.0"),
            ]),
            vec![1, 1, 1, 1, 1, 1, 1, 0],
        ),
        (
            "p93b_beside_pair",
            vec![
                Ok((h("hostC"), 0.0, vec![9.0])),
                Ok((h("hostC"), 0.5, vec![4.0])),
                // The in-patch pair IS a host receiver (hvcc's switch ignores senders): its
                // `P: 1` comes in send order at ts 0, between hostC's two messages (ts 0 and 24)
                Ok((h("pair"), 0.0, vec![1.0])),
                Err(64),
            ],
            strs(&[
                (0, "P", "5.0"),
                (0, "C1", "9.0"),
                (0, "C2", "9.0"),
                (0, "P", "1.0"),
                (24, "C1", "4.0"),
                (24, "C2", "4.0"),
            ]),
            vec![1, 1, 1],
        ),
        (
            "p93c_bang_counter",
            vec![
                Ok((h("hostD"), 0.0, vec![])),
                Ok((h("hostD"), 0.0, vec![])),
                Ok((h("hostD"), 0.0, vec![10.0])),
                Ok((h("hostD"), 0.0, vec![])),
                Err(64),
            ],
            strs(&[
                (0, "N", "0.0"),
                (0, "N", "1.0"),
                (0, "N", "10.0"),
                (0, "N", "11.0"),
            ]),
            vec![1, 1, 1, 1],
        ),
    ];
    for (name, ev, prints, rcs) in &cases {
        let pd = probe(name);
        let want = reference(&pd, ev);
        assert_eq!(want, (prints.clone(), rcs.clone()), "reference {}", name);
        assert_jit(&pd, ev, &[1024], &want, &format!("jit 1024 {name}"));
        assert_jit(
            &pd,
            ev,
            &[1, 7, 64, 480, 13],
            &want,
            &format!("jit parts {name}"),
        );
    }
}

/// A receive with NO outgoing connection is no host receiver (hvcc removes it): the entry point and the
/// descriptor entry exist only for a connected one, and a render-ABI module never has them.
#[test]
fn plain_host_receiver_entry_point_only_when_connected() {
    let ctx = Context::create();
    let pd = |conn: &str| {
        format!(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 30 print m;\n#X obj 0 60 r foo;\n\
             #X obj 0 90 print f;\n#X connect 0 0 1 0;\n{}",
            conn
        )
    };
    let with = pdparse::parse_patch_hvcc(&pd("#X connect 2 0 3 0;\n")).unwrap();
    use crate::lower::abi::test_proc::is_zero_stub;
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &with, None).unwrap();
    assert_eq!(is_zero_stub(&m, "pdlang_send"), Some(false));
    assert_eq!(is_zero_stub(&m, "pdlang_param_info"), Some(false));
    let without = pdparse::parse_patch_hvcc(&pd("")).unwrap();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &without, None).unwrap();
    assert_eq!(is_zero_stub(&m, "pdlang_send"), Some(true));
    assert_eq!(is_zero_stub(&m, "pdlang_param_info"), Some(true));
    let m = build_module_from_graph_seeded(&ctx, "t", &with, None).unwrap();
    assert!(m.get_function("pdlang_send").is_none());
    assert!(m.get_function("pdlang_param_info").is_none());
}

// ---- host messages to receives with in-patch senders --------------------------------------------------------------------

/// Events of a probe's `.events.txt` (`send NAME delay_ms f...` / `process N`; `#` comments), the name hashed as hvcc does.
fn events_by_name(text: &str) -> Vec<Ev> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => v.push(Ok((
                pdlang_control::control::hv_hash_str(t[1]),
                t[2].parse().unwrap(),
                t[3..].iter().map(|x| x.parse().unwrap()).collect(),
            ))),
            Some(&"process") => v.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    v
}

/// "4.0" and "4" are the same atom: floats print through `{}`.
fn atoms_norm(s: &str) -> String {
    s.split_whitespace()
        .map(|w| match w.parse::<f32>() {
            Ok(f) => format!("{}", f),
            Err(_) => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A probe's golden (`[@ 1.333] P: 8`): (sample at 48 kHz, label, atoms).
fn golden_lines(text: &str) -> Vec<(u32, String, String)> {
    text.lines()
        .filter(|l| l.starts_with("[@"))
        .map(|l| {
            let (ts, rest) = l[3..].split_once("] ").unwrap();
            let (label, atoms) = rest.split_once(": ").unwrap();
            (
                (ts.parse::<f64>().unwrap() * 48.0).round() as u32,
                label.to_string(),
                atoms_norm(atoms),
            )
        })
        .collect()
}

/// The probes (goldens hvcc's own native and emcc builds agree with; the `hvfpar-h94*-hvcc` rows of `tests/cases/hvfpar.mk`): a host message
/// to a receive that HAS an in-patch sender (a: j93e's shape with a float, a list, a bang and two later floats; b: two senders and
/// two receives of the name; e / f: the order against an in-patch `del` output of the same timestamp, both ways; the `$0`
/// (abstraction), signal, `;` and GUI probes c / d / g / h run in the rows file only). The JIT equals the reference
/// machine for two block partitions AND the golden, with the result codes of any host receiver: 1 queued, 0 for five floats; a
/// hash with no receiver has no input entry to send to (the reference answers 1: hvcc queues it and drops it, quote HA08).
#[test]
fn jit_equals_reference_and_hvcc_for_sent_host_receivers() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/hostall/probes");
    for (stem, name) in [
        ("h94a_sent_name", "hostM"),
        ("h94b_two_senders", "q"),
        ("h94e_host_after_del", "tick"),
        ("h94f_del_then_host", "tick"),
    ] {
        let pd = std::fs::read_to_string(format!("{}/{}.pd", dir, stem)).unwrap();
        let mut ev = events_by_name(
            &std::fs::read_to_string(format!("{}/{}.events.txt", dir, stem)).unwrap(),
        );
        let golden =
            golden_lines(&std::fs::read_to_string(format!("{}/{}.golden.txt", dir, stem)).unwrap());
        // result codes: an unknown hash (the reference's 1; no input entry, not sent), five floats (0)
        ev.insert(0, Ok((0x0BAD_F00D, 0.0, vec![1.0])));
        ev.insert(
            0,
            Ok((
                pdlang_control::control::hv_hash_str(name),
                0.0,
                vec![1.0, 2.0, 3.0, 4.0, 5.0],
            )),
        );
        let want = reference(&pd, &ev);
        let got: Vec<(u32, String, String)> = want
            .0
            .iter()
            .map(|(t, l, a)| (*t, l.clone(), atoms_norm(a)))
            .collect();
        assert_eq!(got, golden, "reference vs hvcc golden {}", stem);
        assert_eq!(&want.1[..2], &[0, 1], "result codes {}", stem);
        assert_jit(&pd, &ev, &[1024], &want, &format!("jit 1024 {stem}"));
        assert_jit(
            &pd,
            &ev,
            &[1, 7, 64, 480, 13],
            &want,
            &format!("jit parts {stem}"),
        );
    }
}

/// `unsent` receives nothing sends to (`u0..`, host receivers printing `uK`) and `pairs` sender / receiver pairs `n0..` (a loadbang's
/// `1` goes to every `s nK`, `r nK` prints `nK`).
fn pairs_pd(unsent: usize, pairs: usize) -> String {
    filled_pairs_pd(0, unsent, pairs)
}

/// [`pairs_pd`] with `dels` more `del` boxes after its nodes, each a dispatch target, that the loadbang starts and that
/// bang one `print D`: each is one slot of the queue's target budget, where a host receiver is charged one per float
/// count it takes, so they fill the budget to an exact count.
fn filled_pairs_pd(dels: usize, unsent: usize, pairs: usize) -> String {
    let mut t = String::from("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1;\n");
    let mut c = String::from("#X connect 0 0 1 0;\n");
    for k in 0..unsent {
        t.push_str(&format!("#X obj 0 0 r u{k};\n#X obj 0 0 print u{k};\n"));
        c.push_str(&format!("#X connect {} 0 {} 0;\n", 2 + 2 * k, 3 + 2 * k));
    }
    let base = 2 + 2 * unsent;
    for k in 0..pairs {
        t.push_str(&format!(
            "#X obj 0 0 s n{k};\n#X obj 0 0 r n{k};\n#X obj 0 0 print n{k};\n"
        ));
        c.push_str(&format!(
            "#X connect 1 0 {} 0;\n#X connect {} 0 {} 0;\n",
            base + 3 * k,
            base + 3 * k + 1,
            base + 3 * k + 2
        ));
    }
    let print = base + 3 * pairs;
    if dels > 0 {
        t.push_str("#X obj 0 0 print D;\n");
    }
    for k in 0..dels {
        t.push_str(&format!("#X obj 0 0 del {};\n", 10 + k));
        c.push_str(&format!(
            "#X connect 0 0 {} 0;\n#X connect {} 0 {print} 0;\n",
            print + 1 + k,
            print + 1 + k
        ));
    }
    t.push_str(&c);
    t
}

/// The run-time queue's dispatch-target bound, as its refusal names it (pdlang-control keeps the constant to its crate):
/// the `del` boxes beside one unsent receive are doubled until the queue refuses the plan.
fn queue_target_cap() -> usize {
    let mut k = 64;
    loop {
        let patch = pdparse::parse_patch_hvcc(&filled_pairs_pd(k, 1, 0)).unwrap();
        if let Err(e) = pdlang_control::control::ControlPlan::build(&patch) {
            let t = e.text();
            let n = t
                .split("would need more than ")
                .nth(1)
                .and_then(|s| s.split(' ').next())
                .and_then(|s| s.parse().ok());
            return n.unwrap_or_else(|| panic!("not the dispatch-target refusal: {t}"));
        }
        k *= 2;
        assert!(k < 1 << 16, "no dispatch-target refusal");
    }
}

/// A receive hvcc addresses by hash (it has an in-patch sender) that this plan did not make a host target has no input entry
/// in the descriptor, like a hash nothing receives, so `pdlang_send` has no index for it ([`NO_ENTRY`]) -- whether it was
/// left out because of the per-patch limit on such receives (10 pairs: `n8` and `n9` are over SENT_HOST_GLOBAL_MAX = 8) or
/// because the queue broke a bound with them (the loadbang's target, one unsent name's five and one per `del` leave one of
/// the queue's targets free: no pair, five each, fits). Admitted names and the unsent ones are delivered (they print,
/// answer 1).
#[test]
fn a_dropped_sent_receive_has_no_input_entry() {
    let h = |n: &str| pdlang_control::control::hv_hash_str(n);
    // (1) the limit
    let ev: Vec<Ev> = vec![
        Ok((h("n9"), 0.0, vec![1.0])),
        Ok((h("n8"), 0.0, vec![])),
        Ok((h("n2"), 0.0, vec![3.0])),
        Ok((h("u0"), 0.0, vec![4.0])),
        Ok((0x0BAD_F00D, 0.0, vec![1.0])),
        Err(64),
    ];
    let (prints, rcs) = jit(&pairs_pd(1, 10), &ev, &[1024]);
    assert_eq!(rcs, vec![NO_ENTRY, NO_ENTRY, 1, 1, NO_ENTRY]);
    // n2 printed twice (the loadbang's 1 and the host's 3), n9 once (the loadbang's only), u0 once (the host's 4)
    let count = |l: &str| prints.iter().filter(|p| p.1 == l).count();
    assert_eq!((count("n2"), count("n9"), count("u0")), (2, 1, 1));
    // (2) a queue bound: the pairs are out, the patch still builds
    let dels = queue_target_cap() - 2 - 5;
    let ev: Vec<Ev> = vec![
        Ok((h("n1"), 0.0, vec![1.0])),
        Ok((h("u0"), 0.0, vec![3.0])),
        Ok((0x0BAD_F00D, 0.0, vec![1.0])),
        Err(64),
    ];
    let (prints, rcs) = jit(&filled_pairs_pd(dels, 1, 3), &ev, &[1024]);
    assert_eq!(rcs, vec![NO_ENTRY, 1, NO_ENTRY]);
    assert_eq!(prints.iter().filter(|p| p.1 == "u0").count(), 1);
    assert_eq!(prints.iter().filter(|p| p.1 == "n1").count(), 1);
}
