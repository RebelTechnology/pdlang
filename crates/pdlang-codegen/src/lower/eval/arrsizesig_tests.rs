//! The pd-mode `tabread~` / `tabread4~` / `tabosc4~` over a table `array size` resizes at run time read the table's
//! length cell (eval/tabsig.rs `mtab_len`, docs/DESIGN-control-runtime.md section 61). The JIT of the ctx module
//! against the scalar models (`tabsig_ref`, `tabosc_ref_tick`) on the table's points up to its current length as the
//! queue's reference machine holds them (`QueuePlan::run_cell` of each point and of the length cell), sample for sample
//! in both pd modes. The renders against libpd: the p191 rows of the compliance suite (tests/cases/vanobj.mk).
use super::*;
use crate::lower::*;
use pdlang_control::control::CellId;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

const TICKS: usize = 40;
const N: usize = TICKS * 64;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// Both dac~ channels of `p` over `n` samples (48 kHz, host blocks of 64).
fn run(p: &Patch, n: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", p, None).expect("lowers");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    let mut out = vec![0f32; 2 * 64];
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    unsafe { init.call(cp, 48000.0) };
    while l.len() < n {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    l.truncate(n);
    r.truncate(n);
    (l, r)
}

/// Table `ta` (node 0: 7 points), `objs` from node 1 (their signal outlets to dac~ left / right by `edges`), then a
/// loadbang metro (2 ms) counter whose step `k` sends `sizes[k]` into `array size ta` (from node `n0` on).
fn patch(objs: &[&str], edges: &str, sizes: &[u32]) -> String {
    let n0 = 1 + objs.len();
    let mut s = String::from(
        "#N canvas 0 0 1 1 10;\n#N canvas 0 0 450 250 (subpatch) 0;\n#X array ta 7 float 3;\n\
         #A 0 0.11 -0.52 0.93 0.31 -0.74 0.27 0.66;\n#X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
    );
    for o in objs {
        s += &format!("#X obj 0 0 {};\n", o);
    }
    let sel: Vec<String> = (0..sizes.len()).map(|k| k.to_string()).collect();
    s += &format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 2;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 sel {};\n\
         #X obj 0 0 array size ta;\n",
        sel.join(" ")
    );
    for z in sizes {
        s += &format!("#X msg 0 0 {};\n", z);
    }
    s += edges;
    let (lb, met, f, inc, sl, rs) = (n0, n0 + 1, n0 + 2, n0 + 3, n0 + 4, n0 + 5);
    s += &format!(
        "#X connect {lb} 0 {met} 0;\n#X connect {met} 0 {f} 0;\n#X connect {f} 0 {inc} 0;\n\
         #X connect {inc} 0 {f} 1;\n#X connect {f} 0 {sl} 0;\n"
    );
    for k in 0..sizes.len() {
        s += &format!(
            "#X connect {sl} {k} {} 0;\n#X connect {} 0 {rs} 0;\n",
            rs + 1 + k,
            rs + 1 + k
        );
    }
    s
}

/// The table's points up to its current length at the start of each tick, as the queue's reference machine holds them.
fn tick_tables(p: &Patch) -> Vec<Vec<f32>> {
    let q = pdlang_control::control::ControlPlan::build(&pdlang_control::control::desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let (_, first, cap) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| t == "ta")
        .cloned()
        .expect("ta is resized at run time");
    let key = pdlang_control::control::pd_mtab_len_key("ta");
    let (_, lc, _) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| *t == key)
        .cloned()
        .expect("its length cell");
    let cols: Vec<Vec<f32>> = (0..cap)
        .map(|i| q.run_cell(48000.0, N as u64, CellId::new(first + i)).0)
        .collect();
    let lens = q.run_cell(48000.0, N as u64, CellId::new(lc)).0;
    (0..TICKS)
        .map(|t| {
            let s = t * 64;
            let n = lens[s] as usize;
            cols[..n].iter().map(|c| c[s]).collect()
        })
        .collect()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// `tabread~` and `tabread4~` (index `[sig~ x]`) over `ta` grown past its load length, shrunk under 4 points and
/// grown back, against `tabsig_ref` at each tick's length, bit for bit, both pd modes.
#[test]
fn readers_follow_the_current_length() {
    for mode in MODES {
        for x in ["-1", "0.5", "2.25", "5.75", "9.5", "14.2", "40"] {
            let objs = [
                &format!("sig~ {}", x) as &str,
                "tabread~ ta",
                "tabread4~ ta",
                "dac~",
            ];
            let edges = "#X connect 1 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n";
            let p = pp(&patch(&objs, edges, &[16, 3, 2, 11, 5, 16]), mode);
            let tabs = tick_tables(&p);
            let lens: Vec<usize> = tabs.iter().map(|t| t.len()).collect();
            assert!(
                lens.contains(&16) && lens.contains(&2),
                "{mode:?}: {lens:?}"
            );
            let (l, r) = run(&p, N);
            let xv = x.parse::<f32>().unwrap();
            for s in 0..N {
                let t = &tabs[s / 64];
                let el = tabsig_ref(t, false, xv, 0.0);
                let er = tabsig_ref(t, true, xv, 0.0);
                assert_eq!(
                    l[s].to_bits(),
                    el.to_bits(),
                    "{mode:?} tabread~ {x} @{s} n={}",
                    t.len()
                );
                assert_eq!(
                    r[s].to_bits(),
                    er.to_bits(),
                    "{mode:?} tabread4~ {x} @{s} n={}",
                    t.len()
                );
            }
        }
    }
}

/// `tabosc4~` (`[sig~ 1000]`) running while `ta` takes 7, 11, 19 and 35 points, against `tabosc_ref_tick` on each
/// tick's points (its phase carried through every resize), bit for bit, both pd modes.
#[test]
fn tabosc4_follows_the_current_length() {
    for mode in MODES {
        let objs = ["sig~ 1000", "tabosc4~ ta", "dac~"];
        let edges = "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
        let p = pp(&patch(&objs, edges, &[11, 35, 7, 19, 11]), mode);
        let tabs = tick_tables(&p);
        let (l, r) = run(&p, N);
        let mut xph = 0.0f64;
        let mut want = Vec::new();
        for t in &tabs {
            want.extend_from_slice(&tabosc_ref_tick(
                t,
                1.0f32 / 48000.0,
                &mut xph,
                &[1000.0; 64],
            ));
        }
        assert_eq!(bits(&l), bits(&want), "{mode:?}");
        assert_eq!(bits(&r), bits(&want), "{mode:?}");
        // The capacity alone (35 points throughout) would differ.
        let mut xph0 = 0.0f64;
        let cap: Vec<f32> = tabs
            .iter()
            .flat_map(|t| {
                let mut c = t.clone();
                c.resize(35, 0.0);
                tabosc_ref_tick(&c, 1.0f32 / 48000.0, &mut xph0, &[1000.0; 64])
            })
            .collect();
        assert_ne!(bits(&cap), bits(&want), "{mode:?}");
    }
}
