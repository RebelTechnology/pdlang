//! hvcc-mode `tabosc4~` (libs/pd/tabosc4~.pd under HV_SIMD_NONE) against a scalar model of hvcc's graph, bit for bit
//! through the JIT of the ctx module: the heavy phasor (signal-rate `__phasor~f` and k-rate `__phasor_k~f`), the `*~`
//! by `n - 2`, `__floor~f` / `__cast~fi`, the two `__tabread~if`s and the fused interpolation; the front-end split
//! (`expand_hv_tabosc`); each refused shape by its text; libpd / pdlang mode unchanged.
use super::tabsig::*;
use crate::lower::*;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, pdparse::CompatMode::Hvcc), None)
        .map(|_| ())
}

fn refusal(text: &str) -> String {
    match lower(text) {
        Ok(()) => panic!("hvcc mode lowered: {text}"),
        Err(e) => e.into_text(),
    }
}

const SR: f64 = 48000.0;
const N: usize = 256;

/// The left dac~ channel of `text` in hvcc mode over `N` samples at 48 kHz (four 64-sample calls).
fn run(text: &str) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let patch = pp(text, pdparse::CompatMode::Hvcc);
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &patch, None).expect("lowers");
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
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, SR) };
    let mut left = Vec::new();
    for _ in 0..N / 64 {
        let mut out = vec![0f32; 2 * 64];
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        left.extend_from_slice(&out[..64]);
    }
    left
}

/// hvcc's phasor output (`__hv_phasor_f` / `__hv_phasor_k_f`, HV_SIMD_NONE): the phase's top 23 bits as a float in
/// [1, 2), minus 1.
fn ph_out(phase: u32) -> f32 {
    f32::from_bits((phase >> 9) | 0x3F80_0000) - 1.0
}

/// `__phasor~f` over a constant input `x`: phase 0 (`sPhasor_init`), then `phase += (int) (x * f2sc)` with
/// `f2sc = (float) (2^32 / sr)`, output before the advance.
fn sig_phasor(x: f32, n: usize) -> Vec<f32> {
    let f2sc = (4294967296.0 / SR) as f32;
    let step = (x * f2sc) as i32;
    let mut phase = 0u32;
    (0..n)
        .map(|_| {
            let o = ph_out(phase);
            phase = phase.wrapping_add(step as u32);
            o
        })
        .collect()
}

/// `__phasor_k~f` at frequency `f` from sample 0: `inc = (hv_int32_t) (f * (2^32 / r))` (sPhasor_k_updateFrequency).
fn k_phasor(f: f32, n: usize) -> Vec<f32> {
    let inc = (f as f64 * (4294967296.0 / SR)) as i32;
    let mut phase = 0u32;
    (0..n)
        .map(|_| {
            let o = ph_out(phase);
            phase = phase.wrapping_add(inc as u32);
            o
        })
        .collect()
}

/// libs/pd/tabosc4~.pd at one phasor output `p` over the table `b` (n >= 2 points): `c = p * (n - 2)` (`*~`),
/// `f = floorf(c)`, `i = (int) f`, then `fmaf(b[i + 1] - b[i], c - f, b[i])` (hvcc's fma_replacement fuses the
/// interpolation's `*~` into its `+~`).
fn hv_tabosc_ref(b: &[f32], p: f32) -> f32 {
    let c = p * (b.len() as f32 - 2.0);
    let f = c.floor();
    let i = f as i32 as usize;
    (b[i + 1] - b[i]).mul_add(c - f, b[i])
}

fn array_decl(name: &str, vals: &[f32]) -> String {
    let v: Vec<String> = vals.iter().map(|x| format!("{x}")).collect();
    format!(
        "#N canvas 0 0 450 250 (subpatch) 0;\n#X array {name} {} float 3;\n#A 0 {};\n\
         #X coords 0 1 7 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
        vals.len(),
        v.join(" ")
    )
}

/// `[sig~ x]` -> `tabosc4~ t` -> dac~ left.
fn sig_patch(x: &str, tab: &[f32]) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ {x};\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
        array_decl("t", tab)
    )
}

/// `[loadbang]` -> `[f(` -> `tabosc4~ t` -> dac~ left.
fn msg_patch(f: &str, tab: &[f32]) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 {f};\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{}",
        array_decl("t", tab)
    )
}

const T11: [f32; 11] = [0.0, 0.1, -0.2, 0.3, -0.4, 0.5, -0.6, 0.7, -0.8, 0.95, -0.99];

fn tables() -> Vec<Vec<f32>> {
    vec![
        vec![0.37, -0.81],
        vec![0.9, -0.4, 0.25, -0.8],
        vec![0.1, 0.7, -0.6, 0.3, -0.2],
        T11.to_vec(),
        (0..259)
            .map(|i| ((i * 37 % 101) as f32 / 50.0 - 1.0) * 0.9)
            .collect(),
    ]
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            g.to_bits(),
            w.to_bits(),
            "{what} sample {i}: got {g} want {w}"
        );
    }
}

/// A signal frequency (`__phasor~f`): every table size, positive, negative and tiny frequencies.
#[test]
fn hv_tabosc_signal_jit_equals_hvcc_model() {
    for tab in tables() {
        for x in ["300", "-770", "5000", "-0.3", "0", "12345.6"] {
            let got = run(&sig_patch(x, &tab));
            let want: Vec<f32> = sig_phasor(x.parse::<f64>().unwrap() as f32, N)
                .into_iter()
                .map(|p| hv_tabosc_ref(&tab, p))
                .collect();
            assert_bits(&got, &want, &format!("n {} sig~ {x}", tab.len()));
        }
    }
}

/// A frequency message at load (`__phasor_k~f`).
#[test]
fn hv_tabosc_message_jit_equals_hvcc_model() {
    for tab in tables() {
        for f in ["440", "-1000", "0.25", "7000"] {
            let got = run(&msg_patch(f, &tab));
            let want: Vec<f32> = k_phasor(f.parse::<f64>().unwrap() as f32, N)
                .into_iter()
                .map(|p| hv_tabosc_ref(&tab, p))
                .collect();
            assert_bits(&got, &want, &format!("n {} msg {f}", tab.len()));
        }
    }
}

/// The model by hand: linear between i and i + 1 over `n - 2` segments, the last phase just below 1 reaching the
/// point before the last, a 2-point table reading point 0 only.
#[test]
fn hv_tabosc_model_hand_values() {
    let lin = [0.0f32, 1.0, 2.0, 3.0, 4.0];
    assert_eq!(hv_tabosc_ref(&lin, 0.0), 0.0);
    assert_eq!(hv_tabosc_ref(&lin, 0.5), 1.5);
    assert_eq!(hv_tabosc_ref(&lin, 0.25), 0.75);
    // the top phase (1 - 2^-23): c just below 3, i = 2, b[3] = 3 is never reached and b[4] never read
    let top = ph_out(u32::MAX);
    assert_eq!(top, 1.0 - f32::EPSILON);
    let v = hv_tabosc_ref(&lin, top);
    assert!(v < 3.0 && v > 2.999_99, "{v}");
    assert_eq!(hv_tabosc_ref(&[0.37, -0.81], 0.9), 0.37);
    // linear, not Pd's 4-point interpolation
    assert_eq!(hv_tabosc_ref(&[0.0, 1.0, 4.0, 9.0], 0.75), 2.5);
}

/// The interpolation is ONE fmaf: a phase whose split mul + add rounds differently gives the fused value.
#[test]
fn hv_tabosc_is_fused() {
    let tab = [0.1f32, 0.7, -0.3];
    let mut differs = 0;
    for x in sig_phasor(4321.0, 4096) {
        let a = tab[0];
        if ((tab[1] - a) * x + a).to_bits() != hv_tabosc_ref(&tab, x).to_bits() {
            differs += 1;
        }
    }
    assert!(differs > 0, "no phase separates fused from split");
    let got = run(&sig_patch("4321", &tab));
    let want: Vec<f32> = sig_phasor(4321.0, N)
        .into_iter()
        .map(|p| hv_tabosc_ref(&tab, p))
        .collect();
    assert_bits(&got, &want, "fused");
}

/// The front-end split: a `phasor~` (no argument) at the canvas's next ordinal takes every edge into the `tabosc4~`,
/// inlet for inlet, and feeds the `tabosc4~`'s inlet 0; the `tabosc4~` keeps its index and outlet edges.
#[test]
fn hv_tabosc_split_shape() {
    let pd = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 300;\n#X msg 0 0 0.5;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n{}",
        array_decl("t", &T11)
    );
    let p = pp(&pd, pdparse::CompatMode::Hvcc);
    let q = expand_hv_tabosc(&p).expect("splits");
    let max = p.nodes.iter().map(|n| n.index).max().unwrap();
    let ph = q
        .node(NodeId::from_untyped(max.untyped() + 1))
        .expect("the phasor~");
    assert_eq!((ph.name.as_str(), ph.args.len()), ("phasor~", 0));
    assert_eq!(
        q.node(NodeId::new(2)).map(|n| n.name.as_str()),
        Some("tabosc4~")
    );
    let ends: Vec<(usize, usize, usize, usize)> = q
        .edges
        .iter()
        .map(|e| {
            (
                e.src_node.untyped(),
                e.src_outlet.index(),
                e.dst_node.untyped(),
                e.dst_inlet.index(),
            )
        })
        .collect();
    assert_eq!(
        ends,
        vec![
            (0, 0, max.untyped() + 1, 0),
            (1, 0, max.untyped() + 1, 1),
            (2, 0, 3, 0),
            (max.untyped() + 1, 0, 2, 0)
        ]
    );
    // libpd / pdlang mode: unchanged
    for mode in [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang] {
        let p = pp(&pd, mode);
        assert_eq!(expand_hv_tabosc(&p).expect("unchanged"), p);
    }
}

/// libs/pd/tabosc4~.pd's text for each refused shape, naming the box and the cause.
#[test]
fn hv_tabosc_refusals_name_the_cause() {
    let pre = |n: usize| format!("`tabosc4~` (node {n}): {HV_TABOSC_REFUSAL}: ");
    let t = array_decl("t", &T11);
    let cases: Vec<(String, String)> = vec![
        (
            sig_patch("300", &T11).replace("tabosc4~ t", "tabosc4~"),
            "it names no table".into(),
        ),
        (
            sig_patch("300", &T11).replace("tabosc4~ t", "tabosc4~ t u"),
            "it has more than one argument".into(),
        ),
        (
            sig_patch("300", &T11).replace("tabosc4~ t", "tabosc4~ 3"),
            "its argument is not a table name".into(),
        ),
        (
            format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 300;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 tabosc4~ t;\n\
                 #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n{t}"
            ),
            "a signal from node 1 reaches its phase inlet".into(),
        ),
        (
            format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 300;\n#X msg 0 0 set u;\n#X obj 0 0 tabosc4~ t;\n\
                 #X obj 0 0 dac~;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{t}"
            ),
            "both a signal (node 0) and a message (node 1) reach its frequency inlet".into(),
        ),
        (
            format!(
                "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 440 \\, set u;\n#X obj 0 0 tabosc4~ t;\n\
                 #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n{t}"
            ),
            "a `set` message (node 1) re-targets it at run time".into(),
        ),
        (
            sig_patch("300", &[0.5]),
            "table `t` has 1 point".into(),
        ),
        (
            sig_patch("300", &T11).replace("tabosc4~ t", "tabosc4~ nope"),
            "no `#X array` or `table` named `nope` in the patch".into(),
        ),
    ];
    for (pd, why) in cases {
        let e = refusal(&pd);
        // the tabosc4~'s node: the second box of a `sig_patch`, the third of the others
        let at = if pd.contains("\n#X obj 0 0 sig~ 300;\n#X obj 0 0 tabosc4~") {
            1
        } else {
            2
        };
        let want = format!("{}{why}", pre(at));
        assert!(e.starts_with(&want), "want {want}\n got {e}");
    }
    // an outlet the abstraction does not have
    let e = refusal(&sig_patch("300", &T11).replace("#X connect 1 0 2 0;", "#X connect 1 1 2 0;"));
    assert!(
        e.starts_with(&format!(
            "{}a connection from node 1 outlet 1 to node 2 inlet 0 is out of its range",
            pre(1)
        )),
        "{e}"
    );
}

/// A table a control object other than `tabwrite` writes (an `array set`) is refused by the control layer, with the
/// same prefix (its copy of the text in control/msg.rs must equal this one). A table a loadbang-only control
/// `tabwrite` writes, in a patch whose other boxes all build on the static route, takes the run-time queue for the
/// table's cells alone (plan.rs `build_static_family`, `hv_mtab_entry`) and lowers.
#[test]
fn hv_tabosc_control_written_table_is_refused_with_the_same_text() {
    let pd = |writer: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 300;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 loadbang;\n#X msg 0 0 0.5 3;\n#X obj 0 0 {writer};\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n{}",
            array_decl("t", &T11)
        )
    };
    let e = refusal(&pd("array set t"));
    assert!(
        e.contains(&format!(
            "`tabosc4~` (node 1): {HV_TABOSC_REFUSAL}: table `t`: "
        )),
        "{e}"
    );
    // the control layer's cause (plan.rs), not lower's (`writer_of`)
    assert!(e.contains("a control `array` writes it (node 5)"), "{e}");
    assert_eq!(lower(&pd("tabwrite t")), Ok(()));
}

/// hvcc mode: a `tabosc4~` over a table a control `tabwrite` writes reads the run-time queue's cells of the table, as
/// hvcc's `__tabread~if`s read the HvTable its `cTabwrite` writes. At 0 Hz (no inlet connected) the reader reads
/// point 0 exactly (`fmaf(b[1] - b[0], 0, b[0])`). A metro (1 ms = 48 samples) counter `c` stores `0.25 c` at point
/// 0: each write is read from its delivery on, and the load value 0.37 never (the loadbang's write of 0 comes first;
/// rows tests/cases/hvtabo.mk vs hvcc's C), whichever of the metro and the reader comes first in box order. A
/// `[loadbang] -> [delay 1] -> [0(` writer in place of the metro counter, with no message into a signal object, takes
/// the queue for the table's cells alone (plan.rs `build_static_family`): one write of 0 at sample 48, 0.37 up to
/// it, 0 from it on.
#[test]
fn hv_tabosc_reads_the_cells_a_control_tabwrite_writes() {
    let text = |timer: &str| {
        format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {timer};\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
             #X obj 0 0 * 0.25;\n#X obj 0 0 tabwrite t;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n{}",
            array_decl("t", &[0.37, -0.81])
        )
    };
    let got = run(&text("metro 1"));
    let want: Vec<f32> = (0..N).map(|s| 0.25 * (s / 48) as f32).collect();
    assert_bits(&got, &want, "metro 1");
    let del = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 delay 1;\n#X msg 0 0 0;\n#X obj 0 0 tabwrite t;\n\
         #X obj 0 0 tabosc4~ t;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 4 0 5 0;\n{}",
        array_decl("t", &[0.37, -0.81])
    );
    let got = run(&del);
    let want1: Vec<f32> = (0..N).map(|s| if s < 48 { 0.37 } else { 0.0 }).collect();
    assert_bits(&got, &want1, "delay 1");
    let reader_first = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabosc4~ t;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 * 0.25;\n#X obj 0 0 tabwrite t;\n#X obj 0 0 dac~;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
         #X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 0 0 7 0;\n{}",
        array_decl("t", &[0.37, -0.81])
    );
    assert_bits(&run(&reader_first), &want, "metro 1, reader first");
}
