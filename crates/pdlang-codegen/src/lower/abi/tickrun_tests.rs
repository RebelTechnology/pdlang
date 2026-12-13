//! The sample loop's own costs on thumbv7em -O2 (the OWL build): the counter is an i32, so no i64 add is left in
//! the loop; and the pd filters with a block-end flush (lop~, hip~, slop~, rpole~, cpole~, vcf~, bp~) take no per-sample
//! test of their place in the tick, the loop flushing them after a run that ends a tick (`eval::PD_TICK_RUN_KEY`).
//! The flush still lands after each tick's last sample, whatever the host's call sizes.
use super::super::*;
use super::hdrtick_tests::sites_where;
use super::noalias_tests::{ctx_module, m7_o2};
use super::test_proc::PlanarProcIn;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `[adc~] -> [<obj>] -> [dac~]`, and with `pin` an `[r pin]` into that inlet, built with `pin` a host receive (an
/// OWL parameter, the census's `--host-receive-all`): a control plan, so the loop is the block loop. Without, the
/// sample loop with its own tick-run header.
fn probe(obj: &str, pin: Option<usize>) -> String {
    let mut s = format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n#X obj 20 80 r pin;\n\
         #X obj 20 110 {};\n#X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X connect 3 0 1 1;\n",
        obj
    );
    if let Some(i) = pin {
        s.push_str(&format!("#X connect 2 0 3 {};\n", i));
    }
    s
}

/// `f` with `[r pin]` a host receive.
fn with_pin<R>(f: impl FnOnce() -> R) -> R {
    pdlang_control::control::with_host_receives(Some(vec!["pin".to_string()]), f)
}

/// Each filter of the loop census (its `plc_*.pd` probes, kept outside this repository) in each loop: (its name, the block loop?,
/// the patch).
fn filter_probes() -> Vec<(&'static str, bool, String)> {
    let objs = [
        ("lop~", "lop~ 500", 1),
        ("hip~", "hip~ 500", 1),
        ("rpole~", "rpole~ 0.9", 1),
        ("cpole~", "cpole~ 0.9 0", 2),
        ("slop~", "slop~ 1000 0.5 0.5 0.5 0.5", 1),
        ("bp~", "bp~ 1000 10", 1),
        ("vcf~", "vcf~ 2", 2),
    ];
    let mut v = Vec::new();
    for (name, obj, inlet) in objs {
        // vcf~'s centre inlet is wired too (`plc_vcf`: the build refuses it unconnected)
        let extra = if name == "vcf~" {
            "#X connect 0 0 3 1;\n"
        } else {
            ""
        };
        v.push((name, false, probe(obj, None) + extra));
        v.push((name, true, probe(obj, Some(inlet)) + extra));
    }
    v
}

/// A test of a place in the tick, as the census counts one: `icmp eq|ne i32 %x, 63|64` or `and i32 %x, 63`.
fn tick_test(l: &str) -> bool {
    let cmp = l.contains("icmp eq i32 ") || l.contains("icmp ne i32 ");
    (cmp && (l.ends_with(", 64") || l.ends_with(", 63")))
        || (l.contains("and i32 ") && l.ends_with(", 63"))
}

/// An i64 add or sub (the adds / adc pair of a 32-bit target).
fn i64_add(l: &str) -> bool {
    (l.contains(" = add ") || l.contains(" = sub ")) && l.contains(" i64 ")
}

#[test]
fn the_sample_loop_steps_an_i32_counter() {
    for (name, blk, text) in filter_probes() {
        for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            if name == "slop~" && mode == CompatMode::Hvcc {
                continue;
            }
            // the pd vcf~'s tabfudge has i64 adds of its own, in its integer arm behind a branch
            // (`kernels::pd_vcf_tabfudge_int`): not the loop's counter
            if name == "vcf~" && mode != CompatMode::Hvcc {
                continue;
            }
            let ir = with_pin(|| m7_o2(&text, mode));
            let (inside, _) = sites_where(&ir, i64_add);
            assert!(
                inside.is_empty(),
                "{} blk={} {:?}: an i64 add in the sample loop: {:?}\n{}",
                name,
                blk,
                mode,
                inside,
                ir
            );
        }
    }
}

#[test]
fn the_pd_filters_test_no_tick_place_per_sample() {
    for (name, blk, text) in filter_probes() {
        for mode in PD_MODES {
            let ir = with_pin(|| m7_o2(&text, mode));
            assert_eq!(
                ir.contains("blk."),
                blk,
                "{} blk={} {:?}: the loop\n{}",
                name,
                blk,
                mode,
                ir
            );
            let (inside, outside) = sites_where(&ir, tick_test);
            assert!(
                inside.is_empty(),
                "{} blk={} {:?}: a tick test in the sample loop: {:?}\n{}",
                name,
                blk,
                mode,
                inside,
                ir
            );
            // The run's end tests it once (`tr.tend`), outside the sample loop.
            assert!(
                outside > 0,
                "{} blk={} {:?}: no tick-end test\n{}",
                name,
                blk,
                mode,
                ir
            );
        }
    }
}

/// `[adc~] -> [rpole~ 1] -> [dac~]`, with `blk` an `[r pin]` (a host receive, never sent) into its coefficient.
fn rpole_patch(blk: bool) -> String {
    probe("rpole~ 1", blk.then_some(1))
}

/// `rpole~ 1` holds what it is fed until Pd flushes it after a tick's last sample: 1e-30 (`PD_BIGORSMALL`) at frames
/// 0 and 70 is held to the end of its tick (64, 128), 0.5 at frame 100 is never flushed. The same output for every
/// split of the 192 frames into host calls, in both loops and both pd modes.
#[test]
fn the_flush_lands_at_each_ticks_end_for_any_call_sizes() {
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type SizeFn = unsafe extern "C" fn() -> i32;
    let total = 192usize;
    let tiny = 1e-30f32;
    let mut input = vec![0f32; total];
    input[0] = tiny;
    input[70] = tiny;
    input[100] = 0.5;
    let want: Vec<f32> = (0..total)
        .map(|i| match i {
            0..=63 => tiny,
            64..=69 => 0.0,
            70..=99 => tiny,
            _ => 0.5 + tiny,
        })
        .collect();
    let splits: [&[usize]; 5] = [
        &[192],
        &[64, 64, 64],
        &[48, 48, 48, 48],
        &[100, 28, 64],
        &[1, 63, 1, 65, 62],
    ];
    inkwell::targets::Target::initialize_native(&inkwell::targets::InitializationConfig::default())
        .expect("native");
    for blk in [false, true] {
        let text = rpole_patch(blk);
        for mode in PD_MODES {
            let c = Context::create();
            let m = with_pin(|| ctx_module(&c, &text, mode, DEFAULT_MAX_SR));
            let ir = m.print_to_string().to_string();
            let hdr = if blk { "blk.hdr:" } else { "tr.hdr:" };
            assert!(
                ir.contains(hdr),
                "{:?} blk={}: no {}\n{}",
                mode,
                blk,
                hdr,
                ir
            );
            let ee = m
                .create_jit_execution_engine(inkwell::OptimizationLevel::None)
                .expect("jit");
            let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
            let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
            let pr = PlanarProcIn::get(&ee).unwrap();
            for split in splits {
                let sz = unsafe { size.call() } as usize;
                let mut st = vec![0u128; sz / 16 + 1];
                unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
                let mut out = Vec::with_capacity(total);
                let mut at = 0;
                for &n in split {
                    let mut o = vec![0f32; 2 * n];
                    let inp = &input[at..at + n];
                    unsafe {
                        pr.call(
                            st.as_mut_ptr() as *mut u8,
                            inp.as_ptr(),
                            1,
                            o.as_mut_ptr(),
                            n as i32,
                        )
                    };
                    out.extend_from_slice(&o[..n]);
                    at += n;
                }
                let bad: Vec<usize> = (0..total)
                    .filter(|&i| out[i].to_bits() != want[i].to_bits())
                    .collect();
                assert!(
                    bad.is_empty(),
                    "{:?} blk={} split {:?}: frames {:?} differ (first: {} vs {})",
                    mode,
                    blk,
                    split,
                    bad,
                    out[bad[0]],
                    want[bad[0]]
                );
            }
        }
    }
}
