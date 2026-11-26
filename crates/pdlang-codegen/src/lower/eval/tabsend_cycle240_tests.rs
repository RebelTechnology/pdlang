//! `tabsend~` over a table only `tabreceive~` reads, in libpd / pdlang mode (eval/tabsig.rs `pd_tabsend`, `pd_tabrecv`,
//! `tabsend_runs_first`), vanilla Pd 0.56-5's `tabsend_perform` (src/d_array.c): each DSP tick it copies the first
//! `min(n, points)` samples of its input into the table (0 for a sample `PD_BIGORSMALL` flags) at its place in the DSP
//! order. A `tabreceive~` of the table copies the first `min(points, 64)` points at its own place: the sender's samples of
//! the same tick when the sender runs first, the previous tick's (the table's load-time points on the first tick) when it
//! runs after. The JIT of the ctx module against that model, with the host buffer split at every size and a host message
//! at an offset that is no multiple of 64 (pdlang mode splits the tick there); every shape not lowered is refused with a
//! text naming `tabsend~`; hvcc mode keeps its refusal; a patch with no `tabsend~` holds no seeded ring.
use crate::lower::*;

const MODES: [pdparse::CompatMode; 2] = [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The table's load-time points: distinct values, none 0 (exact in f32).
fn points(n: usize) -> Vec<f32> {
    (1..=n).map(|i| i as f32 * 0.25).collect()
}

/// An `#X array NAME N` graph sub-patch holding [`points`].
fn array(name: &str, n: usize) -> String {
    let vals: Vec<String> = points(n).iter().map(|v| format!("{}", v)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array {name} {n} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n",
        vals.join(" ")
    )
}

/// The sender's input before the host message (`sig~ 0.75`).
const X0: f32 = 0.75;

/// A `tabsend~ tt` fed by a host-driven `sig~` (`r host` -> `sig~ 0.75`) and a `tabreceive~ tt` into `dac~`, over an
/// array `tt` of `n` points. Pd sorts from the last created object: with the receiver created first the sender (behind
/// its source `sig~`) runs first (`sender_first`); created last, the receiver runs first.
fn pair(n: usize, sender_first: bool) -> String {
    let chain = "#X obj 0 0 r host;\n#X obj 0 0 sig~ 0.75;\n#X obj 0 0 tabsend~ tt;\n";
    let rx = "#X obj 0 0 tabreceive~ tt;\n";
    let (nodes, edges) = if sender_first {
        // 0 tabreceive~, 1 r, 2 sig~, 3 tabsend~, 4 dac~
        (
            format!("{rx}{chain}"),
            "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n",
        )
    } else {
        // 0 r, 1 sig~, 2 tabsend~, 3 tabreceive~, 4 dac~
        (
            format!("{chain}{rx}"),
            "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n",
        )
    };
    format!(
        "#N canvas 0 0 1 1 10;\n{nodes}#X obj 0 0 dac~;\n{}{edges}",
        array("tt", n)
    )
}

/// Pd's `PD_BIGORSMALL(f)` (m_pd.h) on the bits of `f`.
fn big_or_small(f: f32) -> bool {
    let m = f.to_bits() & 0x6000_0000;
    m == 0 || m == 0x6000_0000
}

/// What `tabsend~` stores for the input `f`.
fn stored(f: f32) -> f32 {
    if big_or_small(f) {
        0.0
    } else {
        f
    }
}

/// dac~ channel 0 of `text` in `mode` at `sr` over `total` samples, in host buffers of `part` samples; `msg`: a host
/// float `v` into `r host` that lands at sample `k` of the stream.
fn run(
    text: &str,
    mode: pdparse::CompatMode,
    sr: f64,
    msg: Option<(f64, f32)>,
    part: usize,
    total: usize,
) -> Vec<f32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).expect("lowers");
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
    let sz = unsafe { size.call() } as usize;
    // A scribbled ctx: the ring and the tick cell must be set by `pdlang_init`, not found zero.
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, sr) };
    if let Some((k, v)) = msg {
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send_message") }.unwrap();
        let h = pdlang_control::control::hv_hash_str("host");
        let f = [v];
        unsafe { send.call(cp, h, k * 1000.0 / sr, f.as_ptr(), 1) };
    }
    let mut out = vec![0f32; 2 * part.max(1)];
    let mut l = Vec::new();
    let mut left = total;
    while left > 0 {
        let c = left.min(part);
        unsafe { proc_.call(cp, out.as_mut_ptr(), c as i32) };
        l.extend_from_slice(&out[..c]);
        left -= c;
    }
    l
}

/// Pd's output at stream sample `j`, with the sender's input `x[j] = 0.75`, and `v` from sample `k` on: a table of `n`
/// points, `sender_first` the sender's DSP place. The receiver copies `min(n, 64)` points per tick and zeros after; each
/// point is the sender's stored sample of this tick (sender first), or of the previous tick (the load-time point on the
/// first tick).
fn model(n: usize, sender_first: bool, k: usize, v: f32, j: usize) -> f32 {
    let t = j % 64;
    if t >= n.min(64) {
        return 0.0;
    }
    let x = |s: usize| if s >= k { v } else { X0 };
    if sender_first {
        stored(x(j))
    } else if j < 64 {
        points(n)[t]
    } else {
        stored(x(j - 64))
    }
}

fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    if let Some(i) = (0..got.len()).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
        panic!("{what}: sample {i}: jit {} model {}", got[i], want[i]);
    }
}

/// With no message the input stays 0.75: a table of 16, 64, 100 and 200 points, both DSP orders, both pd modes and every
/// host buffer size. The first tick of the receiver-first order is the table's load-time points.
#[test]
fn the_receiver_sees_this_tick_or_the_previous_one_by_dsp_order() {
    for mode in MODES {
        for sender_first in [true, false] {
            for n in [1usize, 16, 64, 100, 200] {
                let want: Vec<f32> = (0..384)
                    .map(|j| model(n, sender_first, usize::MAX, 0.0, j))
                    .collect();
                for part in [64usize, 37, 1, 256, 384] {
                    let got = run(&pair(n, sender_first), mode, 48000.0, None, part, 384);
                    assert_bits(
                        &got,
                        &want,
                        &format!("{mode:?} sender_first {sender_first} n {n} part {part}"),
                    );
                }
            }
        }
    }
}

/// A host message at sample 100 (or 37, or 64, or 1) splits a tick in pdlang mode: the sender stores each sample at its
/// own place in Pd's tick and the receiver reads each place, in both DSP orders, at two sample rates and every buffer size.
/// The message is the sender's input `v` from the sample it lands on.
#[test]
fn a_host_message_that_splits_a_tick_changes_the_pair_sample_by_sample() {
    for sr in [48000.0, 44100.0] {
        for sender_first in [true, false] {
            for (k, n) in [
                (100usize, 40usize),
                (100, 100),
                (37, 64),
                (64, 20),
                (1, 200),
                (200, 16),
            ] {
                let v = 0.5f32;
                let want: Vec<f32> = (0..384).map(|j| model(n, sender_first, k, v, j)).collect();
                for part in [64usize, 37, 1, 256, 384] {
                    let got = run(
                        &pair(n, sender_first),
                        pdparse::CompatMode::Pdlang,
                        sr,
                        Some((k as f64, v)),
                        part,
                        384,
                    );
                    assert_bits(
                        &got,
                        &want,
                        &format!("sr {sr} sender_first {sender_first} k {k} n {n} part {part}"),
                    );
                }
            }
        }
    }
}

/// An input of very large or very small magnitude is stored as 0 (`PD_BIGORSMALL`), whichever DSP order reads it. The
/// value reaches the sender as the `sig~`'s creation argument (`sig~ V`).
#[test]
fn a_sample_pd_flushes_is_stored_as_zero() {
    for sender_first in [true, false] {
        for v in [
            1e30f32,
            -1e30,
            1e-30,
            1e19,
            1e-19,
            3e19,
            f32::from_bits(1),
            0.5,
        ] {
            let text = pair(64, sender_first).replace("sig~ 0.75", &format!("sig~ {:e}", v));
            for mode in MODES {
                let got = run(&text, mode, 48000.0, None, 64, 192);
                let want: Vec<f32> = (0..192)
                    .map(|j| {
                        if !sender_first && j < 64 {
                            points(64)[j]
                        } else {
                            stored(v)
                        }
                    })
                    .collect();
                assert_bits(
                    &got,
                    &want,
                    &format!("{mode:?} sender_first {sender_first} v {v:e}"),
                );
            }
        }
    }
}

/// A patch with a `tabsend~` and no `tabreceive~` lowers and writes nothing observable: the output is the other signal
/// (a nameless `tabsend~` and a table nothing reads alike).
#[test]
fn a_sender_nothing_reads_and_a_nameless_one_lower() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 0.5;\n#X obj 0 0 tabsend~ tt;\n#X obj 0 0 tabsend~;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n",
        array("tt", 16)
    );
    for mode in MODES {
        let got = run(&text, mode, 48000.0, None, 64, 128);
        assert!(got.iter().all(|v| *v == 0.5), "{mode:?}: {:?}", &got[..4]);
    }
}

fn ir(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).expect("lowers");
    let s = m.print_to_string().to_string();
    drop(m);
    s
}

/// The ring and its seed exist only for a receiver that runs before its sender; a sender-first pair holds no ring and a
/// patch with no `tabsend~` holds no seed.
#[test]
fn the_ring_exists_only_for_a_receiver_that_runs_first() {
    for mode in MODES {
        assert!(
            ir(&pair(64, false), mode).contains("tabsend0_seed"),
            "{mode:?}"
        );
        assert!(
            !ir(&pair(64, true), mode).contains("tabsend0_seed"),
            "{mode:?}"
        );
        assert!(
            !ir(&pair(64, true), mode).contains("srblk0_buf"),
            "{mode:?}"
        );
    }
}

fn refusal(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
    e.unwrap_or_else(|| panic!("lowered: {text}"))
}

/// `osc~` (0) into `tabsend~ ARGS` (1) and `dac~` (2), then `extra` boxes from node 3 on, the table `tt` of 64 points
/// last, and `edges`.
fn shape(args: &str, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ {args};\n#X obj 0 0 dac~;\n{extra}{}\
         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n{edges}",
        array("tt", 64)
    )
}

/// Every shape not lowered fails with a diagnostic that names `tabsend~` and its reason, in both pd modes.
#[test]
fn each_unlowered_shape_is_refused_naming_tabsend() {
    let sig = "#X obj 0 0 sig~ 1;\n";
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "two names",
            shape("tt tt", "", ""),
            "it names more than one table",
        ),
        (
            "no such table",
            shape("nope", "", ""),
            "no `#X array` or `table` named `nope`",
        ),
        ("a number", shape("3", "", ""), "not a table name"),
        (
            "a second tabsend~",
            shape("tt", &format!("#X obj 0 0 tabsend~ tt;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "has a second writer: `tabsend~` writes it (node 3); two writers of one table are not lowered",
        ),
        (
            "a tabwrite~ writes it too",
            shape("tt", &format!("#X obj 0 0 tabwrite~ tt;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "has a second writer: `tabwrite~` writes it (node 3); two writers of one table are not lowered",
        ),
        (
            "a soundfiler may load it",
            // (Its outlet connected: an unconnected one is dropped, it has no effect without input.)
            shape(
                "tt",
                "#X obj 0 0 soundfiler;\n#X obj 0 0 print n;\n",
                "#X connect 3 0 4 0;\n",
            ),
            "`soundfiler` may load it",
        ),
        (
            "a message box names it",
            // A `loadbang` sends it (a message box nothing is wired into never sends: its chain is dropped).
            shape(
                "tt",
                "#X msg 0 0 \\; tt 1 2 3;\n#X obj 0 0 loadbang;\n",
                "#X connect 4 0 3 0;\n",
            ),
            // The control layer turns the box's `;` receiver into a `send tt`.
            "`s` sends a message to it",
        ),
        (
            "a send addresses it",
            shape("tt", "#X obj 0 0 send tt;\n", ""),
            "`send` sends a message to it",
        ),
        (
            "a tabread~ reads it",
            shape("tt", &format!("#X obj 0 0 tabread~ tt;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "is also read by `tabread~` (node 3): Pd's `tabsend~` writes the tick's 64 points in one call",
        ),
        (
            "a tabread4~ reads it",
            shape("tt", &format!("#X obj 0 0 tabread4~ tt;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "is also read by `tabread4~` (node 3)",
        ),
        (
            "a tabosc4~ reads it",
            shape("tt", &format!("#X obj 0 0 tabosc4~ tt;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "is also read by `tabosc4~` (node 3)",
        ),
        (
            "a tabplay~ reads it",
            shape("tt", "#X obj 0 0 tabplay~ tt;\n", ""),
            "is also read by `tabplay~` (node 3)",
        ),
        (
            "a tabread~ with no table",
            shape("tt", &format!("#X obj 0 0 tabread~;\n{sig}"), "#X connect 4 0 3 0;\n"),
            "is also read by `tabread~` (node 3)",
        ),
        (
            "a set message box naming it",
            shape(
                "tt",
                &format!("#X obj 0 0 tabread~ uu;\n{sig}#X msg 0 0 set tt;\n#X obj 0 0 table uu 8;\n"),
                "#X connect 4 0 3 0;\n#X connect 5 0 3 0;\n",
            ),
            "is also read by",
        ),
        (
            "a set message box into it",
            shape("tt", "#X msg 0 0 set tt;\n", "#X connect 3 0 1 0;\n"),
            "a message into `tabsend~` is not lowered",
        ),
        (
            "a float into the inlet",
            shape("tt", "#X msg 0 0 3;\n", "#X connect 3 0 1 0;\n"),
            "a message into `tabsend~` is not lowered",
        ),
        (
            "a connection out of it",
            shape("tt", "", "#X connect 1 0 2 0;\n"),
            "is out of its range (Pd's tabsend~ has no outlet)",
        ),
        (
            "a connection into inlet 1",
            shape("tt", "", "#X connect 0 0 1 1;\n"),
            "reaches its inlet 1, out of its range",
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (what, text, why) in &cases {
            let e = refusal(text, mode);
            if !(e.contains("`tabsend~`") && e.contains(why)) {
                bad.push(format!("{mode:?} {what}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A `block~` that reblocks the canvas of a `tabsend~` is refused by `lower::switch`'s `block~` refusal (it runs before
/// the lowering and names the lowest-numbered signal object of the canvas, here the `osc~`), in both pd modes.
#[test]
fn a_block_that_reblocks_a_tabsend_canvas_is_refused() {
    let text = shape("tt", "#X obj 0 0 block~ 128;\n", "");
    for mode in MODES {
        let e = refusal(&text, mode);
        assert!(
            e.contains("`block~` (node 3): reblocks its canvas")
                && e.contains("signal object `osc~` (node 0)"),
            "{mode:?}: {e}"
        );
    }
}

/// A table a control layer object writes or reads, and a table `array size` resizes, are refused by the control layer's
/// own text, which names `tabsend~` too.
#[test]
fn a_table_the_control_layer_reads_writes_or_resizes_is_refused_naming_tabsend() {
    let cases: Vec<(&str, String)> = vec![
        (
            "a control tabwrite",
            shape(
                "tt",
                "#X obj 0 0 loadbang;\n#X obj 0 0 tabwrite tt;\n",
                "#X connect 3 0 4 0;\n",
            ),
        ),
        (
            "an array set",
            shape("tt", "#X obj 0 0 array set tt;\n", ""),
        ),
        (
            "a control tabread",
            shape(
                "tt",
                "#X obj 0 0 loadbang;\n#X obj 0 0 tabread tt;\n#X obj 0 0 print;\n",
                "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            ),
        ),
        (
            "an array get",
            shape(
                "tt",
                "#X obj 0 0 loadbang;\n#X obj 0 0 array get tt;\n#X obj 0 0 print;\n",
                "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            ),
        ),
        (
            "an array size",
            shape(
                "tt",
                "#X obj 0 0 loadbang;\n#X msg 0 0 8;\n#X obj 0 0 array size tt;\n",
                "#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            ),
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (what, text) in &cases {
            let e = refusal(text, mode);
            if !e.contains("`tabsend~`") {
                bad.push(format!("{mode:?} {what}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The pair is refused when Pd's DSP order of the patch is not modelled: a `fexpr~` outlet is no signal-only class of the
/// sort.
#[test]
fn a_pair_whose_dsp_order_is_not_modelled_is_refused_naming_tabsend() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 fexpr~ $x1[-1];\n\
         #X obj 0 0 tabsend~ tt;\n#X obj 0 0 dac~;\n{}#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 4 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let e = refusal(&text, mode);
        assert!(
            e.contains("`tabsend~`")
                && e.contains("Pd's DSP order of this patch is not modelled")
                && e.contains("`tabreceive~`"),
            "{mode:?}: {e}"
        );
    }
}

/// A `tabsend~` in a signal sub-patch is refused (its place in the parent's DSP order is not modelled).
#[test]
fn a_tabsend_in_a_signal_sub_patch_is_refused() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#N canvas 0 0 1 1 sub 0;\n#X obj 0 0 inlet~;\n#X obj 0 0 tabsend~ tt;\n\
         #X connect 0 0 1 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 dac~;\n{}\
         #X connect 1 0 0 0;\n#X connect 1 0 2 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let e = refusal(&text, mode);
        assert!(
            e.contains("`tabsend~`") && e.contains("inside a signal sub-patch"),
            "{mode:?}: {e}"
        );
    }
}

/// `tabreceive~`'s own refusal over a table two `tabsend~` write, or a `tabsend~` and another writer write, names both.
#[test]
fn the_receiver_names_the_two_writers_of_its_table() {
    let two = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 tabsend~ tt;\n#X obj 0 0 tabsend~ tt;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 3 0;\n",
        array("tt", 64)
    );
    let also = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 tabsend~ tt;\n#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 dac~;\n{}\
         #X connect 0 0 3 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let p = pp(&two, mode);
        let e = tabsig::pd_tabrecv(&p, p.node(0).unwrap(), &[]).expect_err("refused");
        assert!(
            e.contains("`tabreceive~`")
                && e.contains("written by 2 `tabsend~` objects (nodes 1, 2)")
                && e.contains("two writers of one table are not lowered"),
            "{mode:?}: {e}"
        );
        let p = pp(&also, mode);
        let e = tabsig::pd_tabrecv(&p, p.node(0).unwrap(), &[]).expect_err("refused");
        assert!(
            e.contains("`tabreceive~`")
                && e.contains("`tabwrite~` writes it (node 2), besides `tabsend~` (node 1)"),
            "{mode:?}: {e}"
        );
    }
}

/// hvcc mode rejects the class as before: the class check's text (hvcc has no `tabsend~`).
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&pair(64, true), pdparse::CompatMode::Hvcc);
    assert!(
        e.contains("tabreceive~") || e.contains("tabsend~"),
        "hvcc: {e}"
    );
}
