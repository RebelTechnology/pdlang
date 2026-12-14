//! `tabreceive~` over a read-only table in libpd / pdlang mode (eval/tabsig.rs `pd_tabrecv`, `tabrecv_sample`), vanilla
//! Pd 0.56-5's `tabreceive_perform` (src/d_array.c): each DSP tick it copies the first `min(points, 64)` points of the
//! table to its output and writes zeros after them. The JIT of the ctx module against that model, with the host buffer
//! split at every size and a host message at an offset that is no multiple of 64 (pdlang mode splits the tick there, and
//! the table index must stay the sample's place in Pd's tick); every shape not lowered is refused with a text naming
//! `tabreceive~`; hvcc mode keeps its refusal; a patch with no `tabreceive~` holds no tick cell.
use crate::lower::*;

pub(super) const MODES: [pdparse::CompatMode; 2] =
    [pdparse::CompatMode::Libpd, pdparse::CompatMode::Pdlang];

pub(super) fn pp(text: &str, mode: pdparse::CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

/// The table's points: distinct values, none 0 (exact in f32).
pub(super) fn points(n: usize) -> Vec<f32> {
    (1..=n).map(|i| i as f32 * 0.25).collect()
}

/// An `#X array NAME N` graph sub-patch holding [`points`].
pub(super) fn array(name: &str, n: usize) -> String {
    let vals: Vec<String> = points(n).iter().map(|v| format!("{}", v)).collect();
    format!(
        "#N canvas 0 0 1 1 (subpatch) 0;\n#X array {name} {n} float 0;\n#A 0 {};\n#X restore 0 0 graph;\n",
        vals.join(" ")
    )
}

/// `tabreceive~ tt` (node 0) times a gain (`r host` -> `sig~ 1`, nodes 1-2; `*~` node 3) into `dac~` (node 4), over an
/// array `tt` of `n` points.
fn gained(n: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 r host;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 *~;\n\
         #X obj 0 0 dac~;\n{}#X connect 0 0 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 3 0 4 0;\n",
        array("tt", n)
    )
}

/// `tabreceive~ tt` straight into `dac~`, over an array of `n` points.
fn plain(n: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n",
        array("tt", n)
    )
}

/// dac~ channel 0 of `text` in `mode` at `sr` over `total` samples, in host buffers of `part` samples; `msg`: a host
/// float `v` into `r host` that lands at sample `k` of the stream.
pub(super) fn run(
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
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    // A scribbled ctx: the tick cell must be set by `pdlang_init`, not found zero.
    let mut ctxbuf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, sr) };
    if let Some((k, v)) = msg {
        let send = crate::lower::test_send::HostSend::get(&ee).unwrap();
        unsafe { send.send_name(cp, "host", k * 1000.0 / sr, &[v]) };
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

/// Pd's output at sample `j` of the stream: `table[j % 64]` while that is inside the table, else 0.
fn window(n: usize, j: usize) -> f32 {
    let t = j % 64;
    if t < n {
        points(n)[t]
    } else {
        0.0
    }
}

pub(super) fn assert_bits(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    if let Some(i) = (0..got.len()).find(|i| got[*i].to_bits() != want[*i].to_bits()) {
        panic!("{what}: sample {i}: jit {} model {}", got[i], want[i]);
    }
}

/// The table of 16, 64, 100 and 200 points, in both pd modes and at every host buffer size (a buffer of 37 or 1
/// sample, one of 256), is the same 64-sample window each tick: `table[j]` for j below the table's length, 0 after it.
#[test]
fn a_tabreceive_copies_the_first_64_points_every_tick() {
    for mode in MODES {
        for n in [1usize, 16, 63, 64, 65, 100, 200] {
            let want: Vec<f32> = (0..512).map(|j| window(n, j)).collect();
            for part in [64usize, 37, 1, 256, 512] {
                let got = run(&plain(n), mode, 48000.0, None, part, 512);
                assert_bits(&got, &want, &format!("{mode:?} n {n} part {part}"));
            }
        }
    }
}

/// A host message at sample 100 (or 37, or 64) splits a tick in pdlang mode: the table index of each sample stays its
/// place in Pd's tick, not its place in the run the message cut, at two sample rates and every buffer size. The
/// message is a gain `v` from the sample it lands on (`*~`'s right inlet through `sig~`).
#[test]
fn the_tick_position_survives_a_host_message_that_splits_a_tick() {
    for sr in [48000.0, 44100.0] {
        for (k, n) in [
            (100usize, 40usize),
            (100, 100),
            (37, 64),
            (64, 20),
            (1, 200),
            (200, 16),
        ] {
            let v = 0.5f32;
            let want: Vec<f32> = (0..384)
                .map(|j| window(n, j) * if j >= k { v } else { 1.0 })
                .collect();
            for part in [64usize, 37, 1, 256, 384] {
                let got = run(
                    &gained(n),
                    pdparse::CompatMode::Pdlang,
                    sr,
                    Some((k as f64, v)),
                    part,
                    384,
                );
                assert_bits(&got, &want, &format!("sr {sr} k {k} n {n} part {part}"));
            }
        }
    }
}

/// A `tabreceive~` with no argument outputs zeros (Pd's empty array name: no error); a `table` is zeros too.
#[test]
fn no_argument_and_a_table_of_zeros_are_silent() {
    let noarg =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n";
    let table = "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ z;\n#X obj 0 0 dac~;\n#X obj 0 0 table z 32;\n\
                 #X connect 0 0 1 0;\n";
    for mode in MODES {
        for text in [noarg, table] {
            let got = run(text, mode, 48000.0, None, 64, 256);
            assert!(got.iter().all(|v| v.to_bits() == 0), "{mode:?}: {text}");
        }
    }
}

/// Two `tabreceive~` of one table, and a `tabread~` of it, lower together (read-only readers do not interact).
#[test]
fn readers_of_one_table_coexist() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 *~ 0.5;\n\
         #X obj 0 0 sig~ 3;\n#X obj 0 0 tabread~ tt;\n#X obj 0 0 +~;\n#X obj 0 0 +~;\n#X obj 0 0 dac~;\n{}\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 0 0 5 0;\n#X connect 2 0 5 1;\n#X connect 5 0 6 0;\n\
         #X connect 4 0 6 1;\n#X connect 6 0 7 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let got = run(&text, mode, 48000.0, None, 64, 128);
        let want: Vec<f32> = (0..128)
            .map(|j| (window(64, j) + window(64, j) * 0.5) + points(64)[3])
            .collect();
        assert_bits(&got, &want, &format!("{mode:?}"));
    }
}

/// The ctx's tick cell exists only in a patch with a `tabreceive~` (one with none keeps its IR).
#[test]
fn a_patch_with_no_tabreceive_holds_no_tick_cell() {
    // (The binding drops the module's temporaries before `ctx`: a tail expression would outlive it.)
    #[allow(clippy::let_and_return)]
    fn ir(text: &str, mode: pdparse::CompatMode) -> String {
        let ctx = Context::create();
        let m =
            build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).expect("lowers");
        let s = m.print_to_string().to_string();
        s
    }
    let reader =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 3;\n#X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n"
            .to_string()
            + &array("tt", 64)
            + "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in MODES {
        assert!(!ir(&reader, mode).contains("srblk_tick"), "{mode:?}");
        assert!(ir(&plain(64), mode).contains("srblk_tick"), "{mode:?}");
    }
}

pub(super) fn refusal(text: &str, mode: pdparse::CompatMode) -> String {
    let ctx = Context::create();
    let e = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(text, mode), None).err();
    e.unwrap_or_else(|| panic!("lowered: {text}")).into_text()
}

/// `tabreceive~ ARGS` (node 0) into `dac~` (node 1), then `extra` boxes from node 2 on, the table `tt` of 64 points
/// last, and `edges`.
fn shape(args: &str, extra: &str, edges: &str) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ {args};\n#X obj 0 0 dac~;\n{extra}{}#X connect 0 0 1 0;\n{edges}",
        array("tt", 64)
    )
}

/// Every shape not lowered fails with a diagnostic that names `tabreceive~` and its reason, in both pd modes.
#[test]
fn each_unlowered_shape_is_refused_naming_tabreceive() {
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
            "a tabwrite~ writes it",
            shape(
                "tt",
                &format!("#X obj 0 0 tabwrite~ tt;\n{sig}"),
                "#X connect 3 0 2 0;\n",
            ),
            "table `tt` is written at run time: `tabwrite~` writes it",
        ),
        // (A `tabsend~` is lowered over the table: tabsend_tests.rs holds its shapes, the second writer's.)
        (
            "a soundfiler may load it",
            // (Its outlet connected: an unconnected one is dropped, it has no effect without input.)
            shape(
                "tt",
                "#X obj 0 0 soundfiler;\n#X obj 0 0 print n;\n",
                "#X connect 2 0 3 0;\n",
            ),
            "`soundfiler` may load it",
        ),
        (
            "a message box names it",
            shape("tt", "#X msg 0 0 \\; tt 1 2 3;\n", ""),
            // The control layer turns the box's `;` receiver into a `send tt`.
            "`s` sends a message to it",
        ),
        (
            "a send addresses it",
            shape("tt", "#X obj 0 0 send tt;\n", ""),
            "`send` sends a message to it",
        ),
        (
            "an array set writes it",
            // Nothing schedules the `array set`, so no queue holds the table's cells (over a queue the receiver reads
            // them: tabrecv_ctl_tests.rs).
            shape("tt", "#X obj 0 0 array set tt;\n", ""),
            "table `tt` is written at run time: `array` writes it (node 2)",
        ),
        (
            "a float into the inlet",
            shape("tt", "#X msg 0 0 3;\n", "#X connect 2 0 0 0;\n"),
            "its only method is `set`, which re-targets it at run time",
        ),
        (
            "a bang into the inlet",
            shape("tt", "#X msg 0 0 bang;\n", "#X connect 2 0 0 0;\n"),
            "its only method is `set`, which re-targets it at run time",
        ),
        (
            "a set message box wired in",
            shape("tt", "#X msg 0 0 set tt;\n", "#X connect 2 0 0 0;\n"),
            "its only method is `set`, which re-targets it at run time",
        ),
        (
            "a signal into the inlet",
            shape("tt", sig, "#X connect 2 0 0 0;\n"),
            "a signal from node 2 reaches its inlet",
        ),
        (
            "a block~ that reblocks",
            shape("tt", "#X obj 0 0 block~ 128;\n", ""),
            // (The block~ refusal of `lower::switch`, which runs before the lowering and names this `tabreceive~` as the
            // signal object it would reblock.)
            "`block~` (node 2): reblocks its canvas",
        ),
    ];
    let mut bad = Vec::new();
    for mode in MODES {
        for (what, text, why) in &cases {
            let e = refusal(text, mode);
            if !(e.contains("`tabreceive~`") && e.contains(why)) {
                bad.push(format!("{mode:?} {what}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A `tabreceive~` in a signal sub-patch (one with an `outlet~`) over a table nothing writes lowers: it copies the
/// table once a tick wherever its sub-patch sits in the parent's DSP order, so the output is the root form's. A patch
/// that also holds a `tabsend~` lowers too: the receiver is placed against its sender by Pd's nested DSP sort.
#[test]
fn a_tabreceive_over_a_read_only_table_in_a_signal_sub_patch_lowers() {
    let sub = format!(
        "#N canvas 0 0 1 1 10;\n#N canvas 0 0 1 1 sub 0;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 outlet~;\n\
         #X connect 0 0 1 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let want: Vec<f32> = (0..256).map(|j| window(64, j)).collect();
        assert_bits(
            &run(&sub, mode, 48000.0, None, 64, 256),
            &want,
            &format!("{mode:?}"),
        );
        assert_bits(
            &run(&plain(64), mode, 48000.0, None, 64, 256),
            &want,
            &format!("{mode:?} root"),
        );
    }
    let with_sender = format!(
        "#N canvas 0 0 1 1 10;\n#N canvas 0 0 1 1 sub 0;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 outlet~;\n\
         #X connect 0 0 1 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 dac~;\n#X obj 0 0 osc~ 100;\n#X obj 0 0 tabsend~ tt;\n\
         {}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        array("tt", 64)
    );
    // Pd sorts the `tabsend~` (created after the box) first in both forms: the receiver copies this tick's points
    let root_sender = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 tabreceive~ tt;\n#X obj 0 0 dac~;\n#X obj 0 0 osc~ 100;\n\
         #X obj 0 0 tabsend~ tt;\n{}#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let got = run(&with_sender, mode, 48000.0, None, 64, 256);
        assert_bits(
            &got,
            &run(&root_sender, mode, 48000.0, None, 64, 256),
            &format!("{mode:?} with a sender"),
        );
        assert!(got.iter().any(|v| *v != 0.0), "{mode:?}: audible");
    }
}

/// `phasor~ 750` is one ramp per Pd tick (48000 / 64 Hz): sample `j` of the tick holds `j / 64`, exactly.
const RAMP: &str = "phasor~ 750";

/// Where the `tabwrite~` of the table `tt` and its reader are: the writer (`loadbang` into a `phasor~ 750 -> tabwrite~
/// tt`) in the root or in a `pd w` sub-patch (a control `inlet` for the bang; `sig` adds a signal `inlet~` from a
/// root ramp instead), the reader (`phasor~ 750 -> *~ 64 -> tabread~ tt`, so sample `j` reads point `j`) in the root or
/// in a `pd r` sub-patch (`outlet~`). `writer_created_first`: the writer's boxes (or its sub-patch box) are created
/// before the reader's, so Pd sorts the reader first (it sorts from the last created object).
struct TabW {
    sub_writer: bool,
    sub_reader: bool,
    writer_created_first: bool,
}

impl TabW {
    fn text(&self) -> String {
        let mut nodes: Vec<String> = Vec::new();
        let mut edges: Vec<(usize, usize)> = Vec::new();
        nodes.push("#X obj 0 0 loadbang;\n".to_string());
        let writer = |nodes: &mut Vec<String>, edges: &mut Vec<(usize, usize)>| {
            if self.sub_writer {
                nodes.push(format!(
                    "#N canvas 0 0 1 1 w 0;\n#X obj 0 0 inlet;\n#X obj 0 0 {RAMP};\n#X obj 0 0 tabwrite~ tt;\n\
                     #X connect 1 0 2 0;\n#X connect 0 0 2 0;\n#X restore 0 0 pd w;\n"
                ));
                edges.push((0, nodes.len() - 1));
            } else {
                nodes.push(format!("#X obj 0 0 {RAMP};\n"));
                nodes.push("#X obj 0 0 tabwrite~ tt;\n".to_string());
                let w = nodes.len() - 1;
                edges.push((w - 1, w));
                edges.push((0, w));
            }
        };
        let reader = |nodes: &mut Vec<String>, edges: &mut Vec<(usize, usize)>| {
            let at = nodes.len();
            if self.sub_reader {
                nodes.push(format!(
                    "#N canvas 0 0 1 1 r 0;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n\
                     #X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                     #X restore 0 0 pd r;\n"
                ));
            } else {
                nodes.push(format!("#X obj 0 0 {RAMP};\n"));
                nodes.push("#X obj 0 0 *~ 64;\n".to_string());
                nodes.push("#X obj 0 0 tabread~ tt;\n".to_string());
                edges.push((at, at + 1));
                edges.push((at + 1, at + 2));
            }
            let last = nodes.len() - 1;
            nodes.push("#X obj 0 0 dac~;\n".to_string());
            edges.push((last, last + 1));
        };
        if self.writer_created_first {
            writer(&mut nodes, &mut edges);
            reader(&mut nodes, &mut edges);
        } else {
            reader(&mut nodes, &mut edges);
            writer(&mut nodes, &mut edges);
        }
        let conns: String = edges
            .iter()
            .map(|(a, b)| format!("#X connect {a} 0 {b} 0;\n"))
            .collect();
        format!(
            "#N canvas 0 0 1 1 10;\n{}{}{}",
            nodes.concat(),
            array("tt", 64),
            conns
        )
    }

    /// The reader's output when the reader runs before the writer: the table's load-time points in the first tick (the
    /// writer has not recorded yet), the previous tick's ramp (`j / 64` at point `j`) after it.
    fn reader_first(&self, total: usize) -> Vec<f32> {
        (0..total)
            .map(|j| {
                if j < 64 {
                    points(64)[j]
                } else {
                    (j % 64) as f32 / 64.0
                }
            })
            .collect()
    }
}

/// The reader runs before the writer in Pd's sort (the sub-patch box or the writer's boxes created first): the table
/// holds the load-time points in tick 0 and the writer's ramp after it, whichever of the two is in a sub-patch.
#[test]
fn a_tabwrite_in_a_sub_patch_runs_at_its_boxs_place_in_the_parents_order() {
    for mode in MODES {
        for (sub_writer, sub_reader) in [(false, false), (true, false), (false, true)] {
            let shape = TabW {
                sub_writer,
                sub_reader,
                writer_created_first: true,
            };
            let got = run(&shape.text(), mode, 48000.0, None, 64, 512);
            assert_bits(
                &got,
                &shape.reader_first(512),
                &format!("{mode:?} sub_writer {sub_writer} sub_reader {sub_reader}"),
            );
            // A host buffer that cuts the ticks does not move a sample.
            let cut = run(&shape.text(), mode, 48000.0, None, 37, 512);
            assert_bits(
                &cut,
                &got,
                &format!("{mode:?} cut sub_writer {sub_writer} sub_reader {sub_reader}"),
            );
        }
    }
}

/// The writer runs before its `tabread~` reader (its sub-patch box, or its boxes, created after the reader's): the reader
/// sees the whole tick's writes, so tick 0 already reads the ramp the writer records and every later tick reads the
/// same one. The writer's input and stores are the first segment of the cut tick, whichever of the two is in a
/// sub-patch. (A cut tick runs whole 64-sample ticks, as every patch with a block unit does: a host call of another
/// length writes nothing.)
#[test]
fn a_writer_sorted_before_its_tabread_reader_lowers_in_the_root_and_in_a_sub_patch() {
    for mode in MODES {
        for (sub_writer, sub_reader) in [(false, false), (true, false), (false, true)] {
            let shape = TabW {
                sub_writer,
                sub_reader,
                writer_created_first: false,
            };
            let want: Vec<f32> = (0..512).map(|j| (j % 64) as f32 / 64.0).collect();
            let got = run(&shape.text(), mode, 48000.0, None, 64, 512);
            assert_bits(
                &got,
                &want,
                &format!("{mode:?} sub_writer {sub_writer} sub_reader {sub_reader}"),
            );
        }
    }
}

/// The early-writer shape (`loadbang` node 0, the reader's `RAMP -> *~ 64 -> tabread~ tt -> dac~` nodes 1-4, the writer's
/// `RAMP -> tabwrite~ tt` nodes 5-6) with `boxes` from node 7 on, inserted before the table, and `edges`.
fn early_beside(boxes: &str, edges: &str) -> String {
    let base = TabW {
        sub_writer: false,
        sub_reader: false,
        writer_created_first: false,
    }
    .text();
    let tab = array("tt", 64);
    let (head, rest) = base.split_once(&tab).expect("the table declaration");
    format!("{head}{boxes}{tab}{rest}{edges}")
}

/// A block unit beside a writer sorted before its `tabread~` reader: the writer's input and stores are segment 0 of the
/// cut tick, the unit (`osc~ 100 -> rfft~`, into the right channel) runs after that segment's loop, and the reader, a
/// sink of the last segment, sees the whole tick's writes from tick 0 on.
#[test]
fn an_early_writer_beside_a_block_unit_lowers_and_its_reader_sees_the_ticks_writes() {
    let text = early_beside(
        "#X obj 0 0 osc~ 100;\n#X obj 0 0 rfft~;\n",
        "#X connect 7 0 8 0;\n#X connect 8 0 4 1;\n",
    );
    let want: Vec<f32> = (0..512).map(|j| (j % 64) as f32 / 64.0).collect();
    for mode in MODES {
        let got = run(&text, mode, 48000.0, None, 64, 512);
        assert_bits(&got, &want, &format!("{mode:?}"));
    }
}

/// Beside a block unit, a reader of the early writer's table that feeds a unit (evaluated in segment 0, before the
/// writer's stores) stays refused by name.
#[test]
fn an_early_writer_beside_a_unit_its_reader_feeds_is_refused() {
    let reader_into_unit = early_beside(
        "#X obj 0 0 rfft~;\n",
        "#X connect 3 0 7 0;\n#X connect 7 0 4 1;\n",
    );
    for mode in MODES {
        let e = refusal(&reader_into_unit, mode);
        assert!(
            e.contains("`tabwrite~` (node 6)")
                && e.contains("its reader (node 3) feeds a block unit"),
            "{mode:?}: {e}"
        );
    }
}

/// The identity unit (`unit::COPY_UNIT`).
const COPY: &str = crate::lower::unit::COPY_UNIT;

/// An early writer whose recorded signal reads a block unit: the reader's ramp (node 1) also goes through the identity
/// unit (node 7) into the writer, so the writer records `2 j / 64` at point `j`. Pd runs the unit, then the writer, then
/// the reader; the cut tick records the writer in the segment after the unit (a segment of its own before the last),
/// so the reader sees the whole tick's writes from tick 0 on.
#[test]
fn an_early_writer_whose_input_reads_a_block_unit_records_after_the_unit() {
    let text = early_beside(
        &format!("#X obj 0 0 {COPY};\n"),
        "#X connect 1 0 7 0;\n#X connect 7 0 6 0;\n",
    );
    let want: Vec<f32> = (0..512).map(|j| (j % 64) as f32 / 32.0).collect();
    for mode in MODES {
        let got = run(&text, mode, 48000.0, None, 64, 512);
        assert_bits(&got, &want, &format!("{mode:?}"));
    }
}

/// What a cut tick evaluates before such a writer's stores (its segment follows an identity unit) stays refused by
/// name: a reader that feeds a second unit (node 8) of the writer's level (it also reads unit 7), and a reader inside
/// a `block~` region of level 0 (`[pd r]`, node 1, created before the writer so Pd sorts it after), which runs after
/// segment 0.
#[test]
fn readers_before_a_writer_that_reads_a_unit_are_refused() {
    let into_unit = early_beside(
        &format!("#X obj 0 0 {COPY};\n#X obj 0 0 {COPY};\n"),
        "#X connect 1 0 7 0;\n#X connect 7 0 6 0;\n#X connect 3 0 8 0;\n#X connect 7 0 8 0;\n#X connect 8 0 4 1;\n",
    );
    let in_region = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 r 0;\n#X obj 0 0 block~ 128 1;\n\
         #X obj 0 0 tabreceive~ tt;\n#X obj 0 0 outlet~;\n#X connect 1 0 2 0;\n#X restore 0 0 pd r;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 {RAMP};\n#X obj 0 0 {COPY};\n#X obj 0 0 tabwrite~ tt;\n{}\
         #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 0 0 5 0;\n",
        array("tt", 128)
    );
    for mode in MODES {
        let e = refusal(&into_unit, mode);
        assert!(
            e.contains("`tabwrite~` (node 6)")
                && e.contains("its reader (node 3) feeds a block unit"),
            "{mode:?}: {e}"
        );
        let e = refusal(&in_region, mode);
        assert!(
            e.contains("`tabwrite~` (node 5)")
                && e.contains("is in the region of `block~`")
                && e.contains("runs before the writer's stores"),
            "{mode:?}: {e}"
        );
    }
}

/// L and R of `text` in `mode` at 48 kHz over `total` samples in host calls of 64.
fn run_lr(text: &str, mode: pdparse::CompatMode, total: usize) -> (Vec<f32>, Vec<f32>) {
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
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut ctxbuf = vec![0u128; sz / 16 + 1];
    let cp = ctxbuf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = vec![0f32; 128];
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for _ in 0..total / 64 {
        unsafe { proc_.call(cp, out.as_mut_ptr(), 64) };
        l.extend_from_slice(&out[..64]);
        r.extend_from_slice(&out[64..]);
    }
    (l, r)
}

/// euclidean_patterns1's `[pd bufferfx1s]` seam: `osc~ 440` into a `block~ N O` region (`rfft~ -> rifft~ -> *~`),
/// whose output goes into `[pd looper]` and to the right channel. In the looper the reader's `phasor~ -> *~ 2048 ->
/// tabread~ tt` chain is created first, then the `inlet~`, the `loadbang` writer `tabwrite~ tt` and the reader, so Pd
/// runs the writer before the reader, after the region. The reader reads point `j` at sample `j` (`phasor~ 23.4375` is
/// one ramp per 2048 samples), which the writer recorded in the same tick: the left channel is the right one.
fn region_seam(block: usize, overlap: usize) -> String {
    format!(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#N canvas 0 22 450 300 fx 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 50 block~ {block} {overlap};\n#X obj 20 80 rfft~;\n#X obj 20 110 rifft~;\n#X obj 20 140 *~ {};\n\
         #X obj 20 170 outlet~;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 3 1;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n#X restore 20 50 pd fx;\n#N canvas 0 22 450 300 looper 0;\n#X obj 20 20 outlet~;\n\
         #X obj 20 50 phasor~ 23.4375;\n#X obj 20 80 *~ 2048;\n#X obj 20 110 loadbang;\n#X obj 20 140 inlet~;\n\
         #X obj 20 170 tabwrite~ tt;\n#X obj 20 200 tabread~ tt;\n#X obj 20 230 table tt 2048;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 6 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 6 0 0 0;\n\
         #X restore 20 80 pd looper;\n#X obj 20 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 1 0 3 1;\n",
        1.0 / (block * overlap) as f64
    )
}

#[test]
fn an_early_writer_after_a_regions_output_lowers_and_its_reader_sees_the_ticks_writes() {
    for (block, overlap) in [(256, 2), (1024, 4)] {
        let text = region_seam(block, overlap);
        for mode in MODES {
            let (l, r) = run_lr(&text, mode, 2048);
            assert!(
                r.iter().any(|v| *v != 0.0),
                "{mode:?} {block} {overlap}: audible"
            );
            assert_bits(&l, &r, &format!("{mode:?} block~ {block} {overlap}"));
        }
    }
}

/// A mix of readers before and after the writer keeps the refusal that names the order: the reader created after the
/// writer's boxes is sorted before it, the one created before them after it.
#[test]
fn readers_on_both_sides_of_the_writer_keep_the_refusal() {
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 loadbang;\n#X obj 0 0 {RAMP};\n#X obj 0 0 tabwrite~ tt;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n\
         #X obj 0 0 tabread~ tt;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 4 0 6 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n",
        array("tt", 64)
    );
    for mode in MODES {
        let e = refusal(&text, mode);
        assert!(
            e.contains("`tabwrite~`") && e.contains("Pd runs the writer before its reader"),
            "{mode:?}: {e}"
        );
    }
}

/// In a signal sub-patch (one with an `outlet~`) over a table no signal object writes, the order-class refusal does not
/// apply in the pd modes: a `tabosc4~` and a `tabplay~` that nothing bangs lower (their table changes only between
/// ticks, so their place in the sort does not matter), and so does a `throw~` (its `catch~`, if any, reads it by Pd's
/// sort); a `catch~` or an `r~` with a signal connection in lowers too, the connection dropped as at the root (Pd
/// ignores a signal into their message inlet).
#[test]
fn table_readers_and_throws_in_a_signal_sub_patch() {
    for mode in MODES {
        for (obj, refused) in [
            ("tabosc4~ tt", None::<&str>),
            ("tabplay~ tt", None),
            ("throw~ x", None),
            ("catch~ x", None),
            ("r~ x", None),
        ] {
            let text = format!(
                "#N canvas 0 0 1 1 10;\n#N canvas 0 0 1 1 sub 0;\n#X obj 0 0 sig~ 100;\n#X obj 0 0 {obj};\n#X obj 0 0 outlet~;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X restore 0 0 pd sub;\n#X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n",
                array("tt", 64)
            );
            match refused {
                Some(why) => {
                    let e = refusal(&text, mode);
                    assert!(e.contains(why), "{mode:?} {obj}: {e}");
                }
                None => {
                    let ctx = Context::create();
                    let r = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(&text, mode), None);
                    assert!(r.is_ok(), "{mode:?} {obj}: {:?}", r.err());
                }
            }
        }
    }
}

/// Does hvcc mode emit the one `tabwrite~` of `text` before its readers (`hv_tabw_table`'s order)?
fn hv_early(text: &str) -> bool {
    let p = pp(text, pdparse::CompatMode::Hvcc);
    let w = p
        .nodes
        .iter()
        .find(|n| n.name == "tabwrite~")
        .expect("a tabwrite~");
    super::hv_tabw_table(&p, w).expect("ordered").1
}

/// hvcc mode: a `tabread~` / `tabread4~` in a signal sub-patch over a table nothing writes reads what the same readers
/// read at the root (the table never changes, so where hvcc runs the sub-graph cannot change it).
#[test]
fn hvcc_mode_lowers_a_reader_in_a_signal_sub_patch_over_an_unwritten_table() {
    let hv = pdparse::CompatMode::Hvcc;
    for obj in ["tabread~ tt", "tabread4~ tt"] {
        let sub = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#N canvas 0 0 1 1 r 0;\n#X obj 0 0 inlet~;\n\
             #X obj 0 0 {obj};\n#X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd r;\n\
             #X obj 0 0 dac~;\n{}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            array("tt", 64)
        );
        let root = format!(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 {obj};\n#X obj 0 0 dac~;\n{}\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            array("tt", 64)
        );
        let got = run(&sub, hv, 48000.0, None, 64, 256);
        assert_bits(&got, &run(&root, hv, 48000.0, None, 64, 256), obj);
        assert!(got.iter().any(|v| *v != 0.0), "{obj}: audible");
    }
}

/// hvcc mode: a `tabwrite~` and its `tabread~` reader, either or both in a signal sub-patch, in both creation orders.
/// hvcc runs a sub-graph contiguously at its place in its parent's order: the writer's graph (or box) is a kept leaf
/// with no outlet and the reader is reached only from `dac~`, which hvcc re-adds at the end of its graph, so the
/// writer runs first in every shape, as at the root, and each shape renders what the root shape renders.
#[test]
fn hvcc_mode_orders_a_tabwrite_and_its_reader_across_signal_sub_patches() {
    let hv = pdparse::CompatMode::Hvcc;
    for writer_created_first in [true, false] {
        let root = TabW {
            sub_writer: false,
            sub_reader: false,
            writer_created_first,
        }
        .text();
        assert!(hv_early(&root), "root {writer_created_first}");
        let want = run(&root, hv, 48000.0, None, 64, 512);
        assert!(want.iter().any(|v| *v != 0.0), "audible");
        for (sub_writer, sub_reader) in [(false, true), (true, false), (true, true)] {
            let text = TabW {
                sub_writer,
                sub_reader,
                writer_created_first,
            }
            .text();
            let what = format!(
                "sub_writer {sub_writer} sub_reader {sub_reader} writer_created_first {writer_created_first}"
            );
            assert!(hv_early(&text), "{what}");
            assert_bits(&run(&text, hv, 48000.0, None, 64, 512), &want, &what);
            assert_bits(
                &run(&text, hv, 48000.0, None, 37, 512),
                &want,
                &format!("cut {what}"),
            );
        }
    }
}

/// hvcc mode: a reader that feeds its table's writer runs before it (the writer's input chain reaches it), with the
/// reader in a signal sub-patch and the writer at the root, or the writer in a sub-patch (its bang through a control
/// `inlet`, its signal through an `inlet~`) and the reader at the root: each renders what the root shape renders.
#[test]
fn hvcc_mode_runs_a_reader_that_feeds_the_writer_first_across_signal_sub_patches() {
    let hv = pdparse::CompatMode::Hvcc;
    let tail = |edges: &str| format!("{}{edges}", array("tt", 64));
    // loadbang 0, RAMP 1, *~ 64 2, tabread~ 3, dac~ 4, tabwrite~ 5
    let root = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 tabwrite~ tt;\n{}",
        tail("#X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 0;\n")
    );
    // loadbang 0, RAMP 1, pd r 2 (inlet~, *~ 64, tabread~, outlet~), dac~ 3, tabwrite~ 4
    let sub_reader = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {RAMP};\n#N canvas 0 0 1 1 r 0;\n#X obj 0 0 inlet~;\n\
         #X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n#X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X restore 0 0 pd r;\n#X obj 0 0 dac~;\n#X obj 0 0 tabwrite~ tt;\n{}",
        tail("#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n")
    );
    // loadbang 0, RAMP 1, *~ 64 2, tabread~ 3, dac~ 4, pd w 5 (inlet, inlet~, tabwrite~)
    let sub_writer = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n\
         #X obj 0 0 dac~;\n#N canvas 0 0 1 1 w 0;\n#X obj 0 0 inlet;\n#X obj 50 0 inlet~;\n#X obj 0 0 tabwrite~ tt;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd w;\n{}",
        tail("#X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 1;\n")
    );
    assert!(!hv_early(&root), "root");
    let want = run(&root, hv, 48000.0, None, 64, 512);
    assert!(want.iter().any(|v| *v != 0.0), "audible");
    for (what, text) in [("sub reader", &sub_reader), ("sub writer", &sub_writer)] {
        assert!(!hv_early(text), "{what}");
        assert_bits(&run(text, hv, 48000.0, None, 64, 512), &want, what);
    }
}

/// hvcc mode: a writer in a signal sub-patch with readers on both sides of it in hvcc's order keeps the one-order
/// refusal, as at the root.
#[test]
fn hvcc_mode_refuses_readers_on_both_sides_of_a_sub_patch_writer() {
    // loadbang 0, RAMP 1, *~ 64 2, tabread~ 3 (feeds the writer: before it), dac~ 4, pd w 5, tabread~ 6 (after it)
    let text = format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {RAMP};\n#X obj 0 0 *~ 64;\n#X obj 0 0 tabread~ tt;\n\
         #X obj 0 0 dac~;\n#N canvas 0 0 1 1 w 0;\n#X obj 0 0 inlet;\n#X obj 50 0 inlet~;\n#X obj 0 0 tabwrite~ tt;\n\
         #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X restore 0 0 pd w;\n#X obj 0 0 tabread~ tt;\n{}\
         #X connect 0 0 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 1;\n\
         #X connect 2 0 6 0;\n#X connect 6 0 4 1;\n",
        array("tt", 64)
    );
    let e = refusal(&text, pdparse::CompatMode::Hvcc);
    assert!(
        e.contains(super::HV_TABW_REFUSAL) && e.contains("(one order per table is lowered)"),
        "{e}"
    );
}

/// Of the two writer shapes the control layer owns, a control `tabwrite` lowers (the receiver copies the table's queue
/// cells, tabrecv_ctl_tests.rs) and an `array size` resize is refused, naming `tabreceive~`.
#[test]
fn a_table_the_control_layer_writes_lowers_and_one_it_resizes_is_refused() {
    let tw = shape(
        "tt",
        "#X obj 0 0 loadbang;\n#X msg 0 0 0.5;\n#X obj 0 0 tabwrite tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    let rs = shape(
        "tt",
        "#X obj 0 0 loadbang;\n#X msg 0 0 8;\n#X obj 0 0 array size tt;\n",
        "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    );
    for mode in MODES {
        let ctx = Context::create();
        let r = build_ctx_module_from_graph_seeded(&ctx, "t", &pp(&tw, mode), None).err();
        if let Some(e) = r {
            panic!("{mode:?}: refused: {e}");
        }
        let e = refusal(&rs, mode);
        assert!(
            e.contains("`tabreceive~`") && e.contains("resized at run time"),
            "{mode:?}: {e}"
        );
    }
}

/// hvcc mode rejects the class as before: the walk's unknown-class text, which the driver prints as
/// "unsupported object class 'tabreceive~'".
#[test]
fn hvcc_mode_keeps_its_refusal() {
    let e = refusal(&plain(64), pdparse::CompatMode::Hvcc);
    assert!(
        e.contains("node 1 inlet 0 is driven by `tabreceive~`, expected osc~/phasor~/sig~"),
        "{e}"
    );
}
