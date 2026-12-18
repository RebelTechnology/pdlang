//! The pd modes' `hip~` whose cutoff inlet has a control edge (its `HipFc` carrier, `control/desugar.rs`
//! `pd_sigmeth_inlets`): the kernel reads the carrier's value each sample. A carrier no message reaches has no
//! control-plan cell, so the slot keeps its creation cutoff's constant coefficients; in a cut tick's later segment the
//! carrier is seeded from its cell, as the first segment seeds it. Both lower, verify and render bit for bit as the
//! patch without what they add.
use super::noalias_tests::ctx_module;
use super::test_proc::PlanarProcIn;
use crate::lower::delay::DEFAULT_MAX_SR;
use crate::lower::test_send::HostSend;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const SR: f64 = 48000.0;
const TOTAL: usize = 64 * 40;

/// `[adc~] -> [hip~ 500] -> dac~` both channels, with `[* 0.9]` (nothing feeds it) into the cutoff when `dead`.
fn dead_patch(dead: bool) -> String {
    let mut s = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 * 0.9;\n\
                 #X obj 20 110 hip~ 500;\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X connect 3 0 1 1;\n"
        .to_string();
    if dead {
        s.push_str("#X connect 2 0 3 1;\n");
    }
    s
}

/// `[adc~] -> [hip~ 500] -> dac~` both channels, a host bang into `[r pin]` starting a `[metro 2]` whose counter
/// times 300 sets the cutoff, and `adc~ -> tabwrite~ t` banged by the `metro`. With `cut` the table's `tabread4~` is
/// the first box, so Pd runs the writer before its reader and the tick is cut in two, the `hip~` a sink of the last
/// segment; without it that box is an `osc~ 1` nothing reads (the same box indices, no cut).
fn cut_patch(cut: bool) -> String {
    let first = if cut { "tabread4~ t" } else { "osc~ 1" };
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 {first};\n#N canvas 0 0 450 300 (subpatch) 0;\n\
         #X array t 64 float 0;\n#X coords 0 1 64 -1 200 140 1 0 0;\n#X restore 20 50 graph;\n\
         #X obj 20 80 adc~;\n#X obj 20 110 dac~;\n#X obj 20 140 r pin;\n#X obj 20 170 hip~ 500;\n\
         #X obj 20 200 tabwrite~ t;\n#X obj 120 140 metro 2;\n#X obj 120 170 f;\n#X obj 160 170 + 1;\n\
         #X obj 120 200 * 300;\n#X connect 2 0 5 0;\n#X connect 2 0 6 0;\n#X connect 4 0 7 0;\n\
         #X connect 7 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 8 1;\n\
         #X connect 8 0 10 0;\n#X connect 10 0 5 1;\n#X connect 5 0 3 0;\n#X connect 5 0 3 1;\n"
    )
}

/// A deterministic host input in [-1, 1).
fn input() -> Vec<f32> {
    let mut x = 0x2545_f491u32;
    (0..TOTAL)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32) * 2.0 - 1.0
        })
        .collect()
}

/// `text`'s unoptimised ctx module in `mode`: whether its IR holds `needle`, and its left output over [`input`] in
/// host calls of 64 frames (a host bang into `pin` before the first when `bang`).
fn render(text: &str, mode: CompatMode, bang: bool, needle: &str) -> (bool, Vec<f32>) {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    let c = inkwell::context::Context::create();
    let m = pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), || {
        ctx_module(&c, text, mode, DEFAULT_MAX_SR)
    });
    m.verify().expect("verifies");
    let has = m.print_to_string().to_string().contains(needle);
    let ee = m
        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
        .expect("jit");
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let pr = PlanarProcIn::get(&ee).expect("pdlang_process_in");
    let sz = unsafe { size.call() } as usize;
    let mut st = vec![0u128; sz / 16 + 1];
    let cp = st.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    if bang {
        let send = HostSend::get(&ee).expect("pdlang_send");
        assert_eq!(unsafe { send.send_name(cp, "pin", 0.0, &[]) }, 1, "queued");
    }
    let inp = input();
    let mut lo = Vec::new();
    for at in (0..TOTAL).step_by(64) {
        let mut o = vec![0f32; 128];
        unsafe { pr.call(cp, inp[at..at + 64].as_ptr(), 1, o.as_mut_ptr(), 64) };
        lo.extend_from_slice(&o[..64]);
    }
    (has, lo)
}

fn on_big_stack(f: fn()) {
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(f)
        .expect("thread")
        .join()
        .expect("joins");
}

fn first_diff(a: &[f32], b: &[f32]) -> Option<usize> {
    (0..a.len()).find(|&s| a[s].to_bits() != b[s].to_bits())
}

/// A cutoff edge from a box that never sends: the `hip~` renders as the one without the edge, its creation cutoff.
#[test]
fn a_cutoff_no_message_reaches_keeps_the_creation_cutoff() {
    on_big_stack(|| {
        for mode in PD_MODES {
            let (_, got) = render(&dead_patch(true), mode, false, "");
            let (_, want) = render(&dead_patch(false), mode, false, "");
            assert_eq!(
                first_diff(&got, &want),
                None,
                "{mode:?}: first differing frame"
            );
            assert!(got.iter().any(|v| *v != 0.0), "{mode:?}: silent");
        }
    });
}

/// A queue-driven cutoff read in a cut tick's last segment: the segment loads the carrier's cell (`seg.msig`), and
/// the `hip~` renders as in the uncut patch, its cutoff moving with the counter.
#[test]
fn a_cut_ticks_last_segment_reads_the_carrier() {
    on_big_stack(|| {
        for mode in PD_MODES {
            let (cut_ir, got) = render(&cut_patch(true), mode, true, "seg.msig");
            let (plain_ir, want) = render(&cut_patch(false), mode, true, "seg.msig");
            assert!(
                cut_ir && !plain_ir,
                "{mode:?}: the carrier's later-segment load"
            );
            assert_eq!(
                first_diff(&got, &want),
                None,
                "{mode:?}: first differing frame"
            );
            let (_, idle) = render(&cut_patch(false), mode, false, "");
            assert!(
                first_diff(&got, &idle).is_some(),
                "{mode:?}: the cutoff never moved"
            );
        }
    });
}
