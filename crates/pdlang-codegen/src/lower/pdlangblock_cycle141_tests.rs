//! Cycle 141 (w2-pdlangblock, B111 step 2, operator decision K7): pdlang mode's block loop. The ctx ABI's
//! `pdlang_process` takes the block header `blk.hdr` in pdlang mode (as libpd mode since cycle 140), with the host
//! split `blk.hwait` (`queue_init::emit_pdlang_host_run`): a run ends at the tick end, the buffer end or the sample
//! where a waiting host message is due (K4), and the header delivers at every run start what the per-sample loop
//! delivers at that sample. Host messages at offsets 0, 1, 37 and 63 of a block (sent at a block start and mid-tick)
//! and two in one block give, for host buffers of 64, 37 and 1 samples (and 256), the queue's reference machine's
//! output bit for bit (`QueuePlan::run_host_cell`, the machine master's per-sample loop matched in
//! `pdsample_cycle124_tests`), each message at its own sample. Declared from `abi.rs` (lower.rs is not this task's).
use super::super::*;
use pdlang_front::pdparse::CompatMode;

type Ev = pdlang_control::control::HostEvent;

fn patch(pd: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdparse::parse_patch(pd).expect("parses");
    p.compat = mode;
    p
}

/// (The binding drops the module's temporaries before `ctx`: a tail expression would outlive it.)
#[allow(clippy::let_and_return)]
fn ctx_ir(pd: &str, mode: CompatMode) -> String {
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    let s = m.print_to_string().to_string();
    s
}

/// dac~ channel 0 of `pd` in `mode` at `sr`, driven by `ev` (`Err(n)`: process n samples in host buffers of `part`;
/// `Ok`: `pdlang_send_message`), and the send results.
fn jit(pd: &str, mode: CompatMode, sr: f64, ev: &[Ev], part: usize) -> (Vec<f32>, Vec<i32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch(pd, mode), None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    type SendFn = unsafe extern "C" fn(*mut u8, u32, f64, *const f32, i32) -> i32;
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sendf = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * part];
    let mut l = Vec::new();
    let mut rcs = Vec::new();
    unsafe { init.call(cp, sr) };
    for e in ev {
        match e {
            Ok((h, ms, f)) => {
                rcs.push(unsafe { sendf.call(cp, *h, *ms, f.as_ptr(), f.len() as i32) })
            }
            Err(n) => {
                let mut left = *n as usize;
                while left > 0 {
                    let c = left.min(part);
                    unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
                    l.extend_from_slice(&out[..c]);
                    left -= c;
                }
            }
        }
    }
    (l, rcs)
}

/// The queue's reference machine: the `sig~` cell at user node `node` after each sample's deliveries.
fn reference(pd: &str, sr: f64, ev: &[Ev], node: usize) -> (Vec<f32>, Vec<i32>) {
    let q = pdlang_control::control::ControlPlan::build(&patch(pd, CompatMode::Pdlang))
        .unwrap()
        .unwrap()
        .queue
        .expect("a queue plan");
    assert!(q.pd && q.sclock);
    let c = q
        .sig_cells
        .iter()
        .find(|(n, _)| *n == node)
        .map(|(_, c)| *c)
        .expect("a queue-driven sig~");
    q.run_host_cell(sr, ev, c)
}

/// The host buffers of the task (64, 37, 1) and one longer than a tick.
const PARTS: [usize; 4] = [64, 37, 1, 256];

/// pdlang-mode JIT == reference machine, every bit, every host buffer size; returns the output.
fn check(pd: &str, sr: f64, ev: &[Ev], node: usize) -> Vec<f32> {
    let (want, wrc) = reference(pd, sr, ev, node);
    let mut first = None;
    for part in PARTS {
        let (got, rc) = jit(pd, CompatMode::Pdlang, sr, ev, part);
        assert_eq!(rc, wrc, "part {}", part);
        assert_eq!(got.len(), want.len());
        if let Some(i) = (0..got.len()).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
            panic!(
                "sr {} part {}: sample {} jit {} ref {}",
                sr, part, i, got[i], want[i]
            );
        }
        first.get_or_insert(got);
    }
    first.unwrap()
}

fn changes(v: &[f32]) -> Vec<(usize, f32)> {
    (0..v.len())
        .filter(|i| v[*i].to_bits() != if *i == 0 { 0 } else { v[i - 1].to_bits() })
        .map(|i| (i, v[i]))
        .collect()
}

const HOST: &str =
    "#N canvas 0 0 100 100 10;\n#X obj 0 0 r host;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// `metro 1.37` into a counter into the `sig~` that `r host` also sets: patch nodes at tick starts and host nodes
/// at their own samples in one queue.
const METRO: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1.37;\n#X obj 0 0 f;\n\
#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n#X obj 0 0 r host;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 5 0 4 0;\n#X connect 4 0 6 0;\n";

fn send(sr: f64, k: f64, v: f32) -> Ev {
    Ok((
        pdlang_control::control::hv_hash_str("host"),
        k * 1000.0 / sr,
        vec![v],
    ))
}

/// The ctx ABI's process loop takes the block header in libpd and pdlang mode, with the host split in pdlang mode
/// only; hvcc mode keeps the per-sample loop.
#[test]
fn pdlang_ctx_takes_blk_hdr() {
    for pd in [HOST, METRO] {
        let s = ctx_ir(pd, CompatMode::Pdlang);
        assert!(s.contains("blk.hdr"), "pdlang\n{}", pd);
        assert!(s.contains("blk.hwait"), "pdlang host split\n{}", pd);
        let s = ctx_ir(pd, CompatMode::Libpd);
        assert!(s.contains("blk.hdr") && !s.contains("blk.hwait"), "libpd");
        assert!(!ctx_ir(pd, CompatMode::Hvcc).contains("blk.hdr"), "hvcc");
    }
}

/// One host message at offset k = 0, 1, 37, 63 of a call that starts at a tick start (256) or mid-tick (293): it lands
/// at sample `start + k` (in the next tick for 293 + 37 and 293 + 63), at 48 and 44.1 kHz.
#[test]
fn host_message_at_offsets_of_a_block() {
    for sr in [48000.0, 44100.0] {
        for start in [256u32, 293] {
            for k in [0usize, 1, 37, 63] {
                let ev = vec![Err(start), send(sr, k as f64, 1.0), Err(512)];
                let got = check(HOST, sr, &ev, 1);
                assert_eq!(
                    changes(&got),
                    vec![(start as usize + k, 1.0)],
                    "sr {} start {} k {}",
                    sr,
                    start,
                    k
                );
            }
        }
    }
}

/// Two host messages in one block (offsets 10 and 37, sent in the order 37 then 10), two at the same offset (FIFO),
/// and two across a tick end: each at its own sample, in time order.
#[test]
fn two_host_messages_in_one_block() {
    let sr = 48000.0;
    let ev = vec![Err(256), send(sr, 37.0, 2.0), send(sr, 10.0, 1.0), Err(256)];
    assert_eq!(
        changes(&check(HOST, sr, &ev, 1)),
        vec![(266, 1.0), (293, 2.0)]
    );
    let ev = vec![Err(256), send(sr, 5.0, 1.0), send(sr, 5.0, 2.0), Err(256)];
    assert_eq!(changes(&check(HOST, sr, &ev, 1)), vec![(261, 2.0)]);
    let ev = vec![Err(300), send(sr, 3.0, 1.0), send(sr, 30.0, 2.0), Err(256)];
    assert_eq!(
        changes(&check(HOST, sr, &ev, 1)),
        vec![(303, 1.0), (330, 2.0)]
    );
}

/// Host messages between a patch's own `metro` nodes (tick starts): JIT == reference machine at every host buffer
/// size, offsets 0, 1, 37 and 63 and two in one block, at 48 and 44.1 kHz.
#[test]
fn host_messages_among_metro_ticks() {
    for sr in [48000.0, 44100.0] {
        let mut ev: Vec<Ev> = Vec::new();
        for (j, k) in [0.0, 1.0, 37.0, 63.0].iter().enumerate() {
            ev.push(Err(256 + 37 * j as u32));
            ev.push(send(sr, *k, 1000.0 + j as f32));
        }
        ev.push(Err(128));
        ev.push(send(sr, 40.0, 3000.0));
        ev.push(send(sr, 12.0, 2000.0));
        ev.push(Err(640));
        let got = check(METRO, sr, &ev, 4);
        // A host message holds back the patch nodes queued after it (K4, `pdsample_cycle124_tests::
        // patch_node_waits_for_an_earlier_host_message`), so some metro counts land mid-tick with it, at its sample,
        // and overwrite its value there: the reference machine decides; here, that mid-tick runs happen.
        let mid = changes(&got).iter().filter(|(i, _)| i % 64 != 0).count();
        assert!(mid >= 4, "sr {}: {} mid-tick changes", sr, mid);
        for v in [1001.0f32, 2000.0] {
            assert!(got.contains(&v), "sr {}: the host value {} lands", sr, v);
        }
    }
}
