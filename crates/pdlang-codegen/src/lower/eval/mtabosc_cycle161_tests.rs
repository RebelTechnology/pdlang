//! Cycle 161 (w1-mtabosc, D5 / B-OP10 step 3 part 3b first half, B88): the pd-mode `tabosc4~` / `tabplay~` over a
//! table a control `tabwrite` / `array set` writes at run time read the table's queue cells (eval/tabsig.rs
//! `mtab_buf`). The JIT of the ctx module against the scalar models (`tabosc_ref_tick`; tabplay_cycle149_tests.rs's
//! `ref_msg` / `ref_tick`) on the table's contents at each tick's start as the queue's reference machine holds them
//! (`QueuePlan::run_cell`), sample for sample in both pd modes; a written table tabosc4~ rejects; every shape still
//! refused, by its text; hvcc mode unchanged. The renders against libpd: 35ea9b65:harness/evidence/mtabosc-cycle161/RESULTS.md.
use super::tabsig::*;
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

const TICKS: usize = 8;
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
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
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

/// The table `t`'s contents at each tick's start (`TICKS` ticks), as the queue's reference machine holds them; every
/// sample of a tick holds the same contents (Pd runs a tick's messages before its DSP).
fn tick_contents(p: &Patch, len: u32) -> Vec<Vec<f32>> {
    // The `sig~` lower inserts in front of a float-driven `tabosc4~` (`tabosc_scalar_inlets`), as the build does.
    let q = pdlang_control::control::ControlPlan::build(&pdlang_control::control::desugar_gui(
        &tabosc_scalar_inlets(p),
    ))
    .expect("lowers")
    .expect("engaged")
    .queue
    .expect("a run-time queue plan");
    let (_, first, n) = q
        .mtabs
        .iter()
        .find(|(t, _, _)| t == "t")
        .cloned()
        .expect("t is written at run time");
    assert_eq!(n, len);
    let cols: Vec<Vec<f32>> = (0..n)
        .map(|i| q.run_cell(48000.0, N as u64, first + i).0)
        .collect();
    let at = |s: usize| -> Vec<f32> { cols.iter().map(|c| c[s]).collect() };
    (0..TICKS)
        .map(|t| {
            let c = at(64 * t);
            for s in 64 * t..64 * t + 64 {
                assert_eq!(at(s), c, "contents move inside tick {t} (sample {s})");
            }
            c
        })
        .collect()
}

/// A metro (1 ms) counter `c`, from node 5: `tabwrite t` stores `0.37 c` at point `(c * step) % len` (the index
/// inlet first); at load `array set t` writes `0.5 -0.5 0.25` from point 0.
fn writer(len: u32, step: u32) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t f f;\n\
         #X obj 0 0 * {step};\n#X obj 0 0 % {len};\n#X obj 0 0 * 0.37;\n#X obj 0 0 tabwrite t;\n\
         #X msg 0 0 0.5 -0.5 0.25;\n#X obj 0 0 array set t;\n\
         #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 7 1;\n#X connect 7 0 9 0;\n\
         #X connect 9 1 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 13 1;\n#X connect 9 0 12 0;\n\
         #X connect 12 0 13 0;\n#X connect 5 0 14 0;\n#X connect 14 0 15 0;\n"
    )
}

/// `tabosc4~ t` (node 2) -> both dac~ channels (node 3), table `t` (node 4: an `#X array` of `len` points with `#A`
/// values), frequency 1000 Hz as a signal (`sig~ 1000`, node 0; an idle `r pin`, node 1) or as a loadbang float
/// (nodes 0 / 1, through the inserted `sig~`).
fn osc_patch(float: bool, len: u32) -> String {
    let vals: Vec<String> = (0..len)
        .map(|i| format!("{}", ((i * 7) % 11) as f32 * 0.17 - 0.8))
        .collect();
    let head = if float {
        "#X obj 0 0 loadbang;\n#X msg 0 0 1000;\n"
    } else {
        "#X obj 0 0 sig~ 1000;\n#X obj 0 0 r pin;\n"
    };
    let feed = if float {
        "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    } else {
        "#X connect 0 0 2 0;\n"
    };
    format!(
        "#N canvas 0 0 1 1 10;\n{head}#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         #N canvas 0 0 450 250 (subpatch) 0;\n#X array t {len} float 3;\n#A 0 {};\n\
         #X coords 0 1 {len} -1 200 140 1 0 0;\n#X restore 0 0 graph;\n{}{feed}\
         #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n",
        vals.join(" "),
        writer(len, 7)
    )
}

/// `[loadbang]` (node 0) -> `[<msg>(` (node 1) -> `tabplay~ t` (node 2) -> both dac~ channels (node 3), over `table t
/// 400` (node 4), the metro writer stepping by 97 points (ahead of the play).
fn play_patch(msg: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 {msg};\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 table t 400;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 3 1;\n",
        writer(400, 97)
    )
}

/// DoD 2: `tabosc4~` (a signal and a float frequency) over a 19-point table (2^4 + 3) a metro `tabwrite` and a
/// load-time `array set` write, against `tabosc_ref_tick` on each tick's contents, bit for bit, both pd modes.
#[test]
fn tabosc4_over_a_written_table_equals_the_model() {
    for mode in MODES {
        for float in [false, true] {
            let p = pp(&osc_patch(float, 19), mode);
            let tab = tick_contents(&p, 19);
            assert!(
                tab.iter().any(|t| *t != tab[0]),
                "{mode:?}: no write moves the table"
            );
            let (l, r) = run(&p, N);
            let mut xph = 0.0f64;
            let mut want = Vec::new();
            for t in &tab {
                want.extend_from_slice(&tabosc_ref_tick(
                    t,
                    1.0f32 / 48000.0,
                    &mut xph,
                    &[1000.0; 64],
                ));
            }
            for s in 0..N {
                assert_eq!(
                    l[s].to_bits(),
                    want[s].to_bits(),
                    "{mode:?} float={float} @{s}: {} vs {}",
                    l[s],
                    want[s]
                );
                assert_eq!(l[s].to_bits(), r[s].to_bits());
            }
            // The load-time global alone would differ (else this test could not tell the cells from it).
            let mut xph0 = 0.0f64;
            let stale: Vec<f32> = (0..TICKS)
                .flat_map(|_| tabosc_ref_tick(&tab[0], 1.0f32 / 48000.0, &mut xph0, &[1000.0; 64]))
                .collect();
            assert_ne!(
                bits(&stale),
                bits(&want),
                "{mode:?}: the writes do not move the output"
            );
        }
    }
}

/// A written table whose size tabosc4~ rejects (8 points, not 2^k + 3) behaves as a read-only one of that size: zeros.
#[test]
fn tabosc4_over_a_written_table_it_rejects_gives_zeros() {
    for mode in MODES {
        let p = pp(&osc_patch(false, 8), mode);
        let (l, _) = run(&p, N);
        assert!(
            l.iter().all(|v| v.to_bits() == 0),
            "{mode:?}: {:?}",
            &l[..4]
        );
    }
}

const STOPPED: i32 = 0x7fff_ffff;

/// Pd's 64-bit `cvttss2si` (NaN and |v| >= 2^63: INT64_MIN).
fn cvt(v: f32) -> i64 {
    if (-9223372036854775808.0..9223372036854775808.0).contains(&v) {
        v as i64
    } else {
        i64::MIN
    }
}

/// `tabplay_tilde_list` on Pd's `d_phase` / `x_limit` (tabplay_cycle149_tests.rs `ref_msg`).
fn ref_msg(ph: &mut i32, lim: &mut i32, s: f32, l: f32) {
    let start = cvt(s).max(0);
    let length = cvt(l);
    *lim = if length > 0 {
        start.wrapping_add(length) as i32
    } else {
        STOPPED
    };
    *ph = start as i32;
}

/// One tick of `tabplay_tilde_perform` over `data` (tabplay_cycle149_tests.rs `ref_tick`).
fn ref_tick(data: &[f32], ph: &mut i32, lim: i32) -> [f32; 64] {
    let mut out = [0.0f32; 64];
    let np = data.len() as i32;
    if np <= *ph {
        return out;
    }
    let end = if np > lim { lim } else { np };
    let nx = (end - *ph).min(64);
    for k in 0..nx.max(0) {
        out[k as usize] = data[(*ph + k) as usize];
    }
    if *ph + nx < end {
        *ph += nx;
    } else {
        *ph = STOPPED;
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// DoD 2: `tabplay~` (bang, a float start, a (start, length) list, a negative start) over a 400-point table a metro
/// `tabwrite` and a load-time `array set` write while it plays, against the model on each tick's contents, both pd
/// modes.
#[test]
fn tabplay_over_a_written_table_equals_the_model() {
    let msgs: [(&str, f32, f32); 5] = [
        ("bang", 0.0, 0.0),
        ("37", 37.0, 0.0),
        ("5 300", 5.0, 300.0),
        ("-3 200", -3.0, 200.0),
        ("120.75 200.5", 120.75, 200.5),
    ];
    for mode in MODES {
        for (m, s, len) in msgs {
            let p = pp(&play_patch(m), mode);
            let tab = tick_contents(&p, 400);
            let (l, r) = run(&p, N);
            let (mut ph, mut lim) = (STOPPED, 0);
            ref_msg(&mut ph, &mut lim, s, len);
            let mut want = Vec::new();
            for t in &tab {
                want.extend_from_slice(&ref_tick(t, &mut ph, lim));
            }
            assert_eq!(bits(&l), bits(&want), "{mode:?} `{m}`");
            assert_eq!(bits(&r), bits(&want), "{mode:?} `{m}` right");
            let (mut ph0, mut lim0) = (STOPPED, 0);
            ref_msg(&mut ph0, &mut lim0, s, len);
            let stale: Vec<f32> = (0..TICKS)
                .flat_map(|_| ref_tick(&tab[0], &mut ph0, lim0))
                .collect();
            assert_ne!(
                bits(&stale),
                bits(&want),
                "{mode:?} `{m}`: the writes do not move the output"
            );
        }
    }
}

/// A table written at run time by `tabwrite tt` (node 5) from a metro, plus `more` (objects from node 8 on).
fn written(more: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 table tt 8;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 tabwrite tt;\n#X obj 0 0 r pin;\n#X obj 0 0 print p;\n{}\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n#X connect 3 0 5 0;\n{}",
        more, edges
    )
}

fn refusal(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
    e.unwrap_or_else(|| panic!("lowered: {text}"))
}

fn lowers(text: &str, mode: pdparse::CompatMode) {
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
    if let Some(e) = e {
        panic!("{mode:?}: refused: {e}\n{text}");
    }
}

/// DoD 2: the shapes cycle 160 refused for `tabosc4~` / `tabplay~` over a written table now lower; every shape still
/// not built over a table written at run time is refused, its text naming it.
#[test]
fn each_unbuilt_shape_keeps_its_refusal() {
    let sig = "#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1;\n";
    let sig_e = "#X connect 10 0 8 0;\n#X connect 8 0 9 0;\n";
    for mode in MODES {
        lowers(
            &written(&format!("#X obj 0 0 tabosc4~ tt;\n{sig}"), sig_e),
            mode,
        );
        lowers(
            &written(
                "#X obj 0 0 tabplay~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n",
                sig_e,
            ),
            mode,
        );
    }
    let cases: Vec<(String, String)> = vec![
        (
            written("#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n", "#X connect 8 0 9 0;\n"),
            // `tabreceive~` is lowered over a read-only table only: over a table a control `tabwrite` writes at run
            // time the refusal names `tabreceive~` and the written table.
            "`tabreceive~` (node 8): `tabreceive~` over table `tt`, which `tabwrite` (node 5) writes at run time"
                .to_string(),
        ),
        (
            written(&format!("#X obj 0 0 tabwrite~ tt;\n{sig}"), "#X connect 10 0 8 0;\n"),
            "`tabwrite~` (node 8) may write it (a second writer".to_string(),
        ),
        (
            written(
                &format!("#X obj 0 0 tabwrite~ tt;\n{sig}#X obj 0 0 tabosc4~ tt;\n"),
                "#X connect 10 0 8 0;\n#X connect 10 0 11 0;\n#X connect 11 0 9 0;\n",
            ),
            "`tabwrite~` (node 8) may write it (a second writer".to_string(),
        ),
        (
            // A `tabsend~` is lowered over a table only `tabreceive~` reads; as the second writer of a table a control
            // `tabwrite` writes, the control layer's refusal names it and the second writer.
            written(&format!("#X obj 0 0 tabsend~ tt;\n{sig}"), "#X connect 10 0 8 0;\n"),
            "`tabsend~` (node 8) may write it (a second writer".to_string(),
        ),
        (
            written("#X obj 0 0 soundfiler;\n#X msg 0 0 read x.wav tt;\n", "#X connect 9 0 8 0;\n"),
            "`soundfiler`".to_string(),
        ),
        // Cycle 162 (w1-ctltr4): the control `tabread4` over a written table is built (ctltr4_cycle162_tests.rs).
        (
            written(
                "#X obj 0 0 array size tt;\n#X msg 0 0 4;\n#X obj 0 0 tabplay~ tt;\n#X obj 0 0 dac~;\n",
                "#X connect 1 0 9 0;\n#X connect 9 0 8 0;\n#X connect 8 0 7 0;\n#X connect 1 0 10 0;\n\
                 #X connect 10 0 11 0;\n",
            ),
            // A constant resize is lowered; `tabplay~` over a resized table is not.
            "which `array size` (node 8) resizes at run time (a `tabplay~` over a table resized at run time is not \
             built"
                .to_string(),
        ),
        (
            written(
                "#X obj 0 0 array size tt;\n#X msg 0 0 4;\n#X obj 0 0 tabosc4~ tt;\n#X obj 0 0 dac~;\n",
                "#X connect 1 0 9 0;\n#X connect 9 0 8 0;\n#X connect 10 0 11 0;\n",
            ),
            // `tabosc4~` over a resized table is built (arrsizesig_tests.rs), but not at 8 points (8 - 3 is no power
            // of 2), the length of `tt`.
            "`tabosc4~` (node 10) over table `tt`, which `array size` (node 8) resizes to 8 points (Pd's `tabosc4~` \
             needs a power of 2 plus three points"
                .to_string(),
        ),
        (
            written(
                "#X obj 0 0 tabosc4~ tt;\n#X obj 0 0 dac~;\n#X msg 0 0 set uu;\n#X obj 0 0 table uu 11;\n",
                "#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 8 0;\n",
            ),
            // A `set` into the reader: a message into a signal object on the queue (plan.rs's queue-coupling text,
            // as cycle 160's `tabread~` case).
            "`tabosc4~` (node 8): a message into this signal object (a `set` or a float into a signal table reader, \
             say) is not lowered in a patch the run-time queue lowers"
                .to_string(),
        ),
        (
            written(
                "#X obj 0 0 tabplay~ tt;\n#X obj 0 0 dac~;\n#X msg 0 0 set uu;\n#X obj 0 0 table uu 8;\n",
                "#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 8 0;\n",
            ),
            "`tabplay~` (node 8): a `set` message into `tabplay~` (Pd's tabplay_tilde_set".to_string(),
        ),
        (
            // Cycle 167 (w1-tabset): a constant `set` from a message box wired to the `tabwrite` is lowered (control
            // tabset_cycle167_tests.rs); one relayed through a `t a` keeps the refusal.
            written(
                "#X obj 0 0 tabosc4~ tt;\n#X obj 0 0 dac~;\n#X msg 0 0 set uu;\n#X obj 0 0 table uu 8;\n\
                 #X obj 0 0 sig~ 1;\n#X obj 0 0 t a;\n",
                "#X connect 12 0 8 0;\n#X connect 8 0 9 0;\n#X connect 1 0 10 0;\n#X connect 10 0 13 0;\n\
                 #X connect 13 0 5 0;\n",
            ),
            "`tabwrite` a `set` naming another table (it re-targets the box at run time) that does not come from a \
             message box wired to its inlet 0"
                .to_string(),
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (text, want) in &cases {
            let e = refusal(text, mode);
            if !e.contains(want.as_str()) {
                bad.push(format!("{mode:?}: want `{want}` in: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// hvcc mode: `tabosc4~` over a table a control `tabwrite` writes keeps the walk's class refusal. `tabplay~` is
/// lowered there as Pd's class (a vanilla row of `docs/DESIGN-compat.md`), so the same patch names the first object of
/// its writer that hvcc mode does not lower (the `array`), not the player.
#[test]
fn hvcc_mode_keeps_its_refusal() {
    // A float frequency (no idle `r pin`, which hvcc mode refuses first).
    let e = refusal(&osc_patch(true, 19), pdparse::CompatMode::Hvcc);
    assert!(e.contains("`tabosc4~` (node 2)"), "{e}");
    assert!(!e.contains(TABSIG_REFUSAL), "{e}");
    let e = refusal(&play_patch("bang"), pdparse::CompatMode::Hvcc);
    assert!(e.contains("`array` (node 15)"), "{e}");
    assert!(!e.contains("`tabplay~`"), "{e}");
    assert!(!e.contains(TABSIG_REFUSAL), "{e}");
}
