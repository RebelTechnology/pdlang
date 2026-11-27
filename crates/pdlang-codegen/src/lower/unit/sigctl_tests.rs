//! A cut tick with a signal -> control object or a `vd~` (`lower/unit.rs` `early_vds`, `emit_tick_loop`): the
//! run-time queue's `env~`, `threshold~` and `snapshot~` run as sinks of the last segment, and a `vd~` reads what Pd
//! reads, so each patch renders the bits of the same patch without its identity unit, in both pd modes; a `vd~` that
//! would read this tick's samples before the cut writes them is refused by name.
use super::super::*;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const UNIT: &str = "block_unit_copy~";
/// The stand-in for the unit in the reference patch: a box that passes its signal through (`+~ 0`).
const PLAIN: &str = "+~ 0";

fn parsed(text: &str, mode: CompatMode) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn lower(text: &str, mode: CompatMode) -> Result<(), String> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).map(|m| {
        m.verify().expect("verifies");
    })
}

#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

thread_local! {
    static SEEN: std::cell::RefCell<Vec<(u32, String, Vec<u32>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The host's print hook: `(time stamp, label, each float atom's bits)`.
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
    let v = atoms.iter().map(|x| x.f.to_bits()).collect();
    SEEN.with(|s| s.borrow_mut().push((ts, l, v)));
}

/// What one render gives: the two channels and the prints.
type Rendered = (Vec<f32>, Vec<f32>, Vec<(u32, String, Vec<u32>)>);

/// JIT the ctx module and render `n` frames, `call` frames a call.
fn render(text: &str, mode: CompatMode, n: usize, call: usize) -> Rendered {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m =
        build_ctx_module_from_graph_seeded(&ctx, "t", &parsed(text, mode), None).expect("builds");
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    if let Some(f) = m.get_function("pdlang_host_print") {
        ee.add_global_mapping(&f, hook as *const () as usize);
    }
    SEEN.with(|s| s.borrow_mut().clear());
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
    let proc_ = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16 + 1];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for _ in 0..n / call {
        let mut out = vec![f32::from_bits(0x7fc0_1234); 2 * call];
        unsafe { proc_.call(cp, out.as_mut_ptr(), call as i32) };
        l.extend_from_slice(&out[..call]);
        r.extend_from_slice(&out[call..]);
    }
    (l, r, SEEN.with(|s| s.borrow().clone()))
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// `shape` with `@U` the identity unit, against `shape` with `@U` a pass-through box: the same bits on both channels
/// and the same prints in both pd modes, and the right channel audible after `from` frames.
fn assert_same(shape: &str, from: usize) {
    let unit = format!("#N canvas 0 0 450 300 12;\n{}", shape.replace("@U", UNIT));
    let plain = format!("#N canvas 0 0 450 300 12;\n{}", shape.replace("@U", PLAIN));
    for mode in MODES {
        for call in [64, 512] {
            let u = render(&unit, mode, 4096, call);
            let p = render(&plain, mode, 4096, call);
            assert_eq!(bits(&u.0), bits(&p.0), "{:?} call {}: left", mode, call);
            assert_eq!(bits(&u.1), bits(&p.1), "{:?} call {}: right", mode, call);
            assert_eq!(u.2, p.2, "{:?} call {}: prints", mode, call);
            // a shape with a signal -> control object prints its messages: more than the `del`'s one
            assert!(
                !shape.contains("print") || u.2.len() > 4,
                "{:?}: prints {:?}",
                mode,
                u.2
            );
            assert!(
                u.1[from..].iter().any(|x| *x != 0.0),
                "{:?}: the right channel is audible",
                mode
            );
        }
    }
}

fn refusal(shape: &str, mode: CompatMode) -> String {
    let unit = format!("#N canvas 0 0 450 300 12;\n{}", shape.replace("@U", UNIT));
    lower(&unit, mode).expect_err("refused")
}

/// `osc~ 440 -> @U -> dac~` left; `@U`'s signal into `env~`, whose dB drive a `sig~` on the right and a `print E`;
/// `loadbang -> del 1 -> print D` puts the control on the run-time queue (nodes: 0 osc~ 440, 1 @U, 2 env~, 3 sig~,
/// 4 dac~, 5 `- 50` (the dB around 0), 6 print E, 7 loadbang, 8 del, 9 print D).
const ENV: &str = "#X obj 10 10 osc~ 440;\n#X obj 10 40 @U;\n#X obj 100 70 env~ 256 128;\n\
     #X obj 100 130 sig~;\n#X obj 10 160 dac~;\n#X obj 100 100 - 50;\n#X obj 200 100 print E;\n\
     #X obj 300 10 loadbang;\n#X obj 300 40 del 1;\n#X obj 300 70 print D;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 0 2 0;\n#X connect 2 0 5 0;\n\
     #X connect 5 0 3 0;\n#X connect 3 0 4 1;\n#X connect 2 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n";

#[test]
fn an_env_after_a_unit_renders_the_same() {
    assert_same(ENV, 512);
}

/// A root `env~` beside the unit, which reads only the unit's input.
#[test]
fn an_env_beside_a_unit_renders_the_same() {
    let beside = ENV.replace("#X connect 1 0 2 0;", "#X connect 0 0 2 0;");
    assert_same(&beside, 512);
}

/// `phasor~ 30 -> @U -> threshold~ 0.7 0 0.3 0`: its trigger outlet sends `1`, its rest outlet `0` to a `sig~` on
/// the right and a `print T`, on the run-time queue (nodes: 0 phasor~, 1 @U, 2 threshold~, 3 msg 1, 4 msg 0, 5 sig~,
/// 6 dac~, 7 print T, 8 loadbang, 9 del, 10 print D).
#[test]
fn a_threshold_after_a_unit_renders_the_same() {
    let s = "#X obj 10 10 phasor~ 30;\n#X obj 10 40 @U;\n#X obj 100 70 threshold~ 0.7 0 0.3 0;\n\
         #X msg 100 100 1;\n#X msg 160 100 0;\n#X obj 100 130 sig~;\n#X obj 10 160 dac~;\n\
         #X obj 200 130 print T;\n#X obj 300 10 loadbang;\n#X obj 300 40 del 1;\n#X obj 300 70 print D;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 6 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 1 4 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 1;\n\
         #X connect 3 0 7 0;\n#X connect 4 0 7 0;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n";
    assert_same(s, 2048);
}

/// `osc~ 50 -> @U -> snapshot~`, banged by a `metro 3` from a `loadbang`, into a `sig~` on the right (nodes: 0 osc~,
/// 1 @U, 2 snapshot~, 3 sig~, 4 dac~, 5 loadbang, 6 metro, 7 print S).
#[test]
fn a_snapshot_after_a_unit_renders_the_same() {
    let s = "#X obj 10 10 osc~ 50;\n#X obj 10 40 @U;\n#X obj 100 70 snapshot~;\n#X obj 100 130 sig~;\n\
         #X obj 10 160 dac~;\n#X obj 200 10 loadbang;\n#X obj 200 40 metro 3;\n#X obj 200 100 print S;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 4 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 1;\n#X connect 5 0 6 0;\n#X connect 6 0 2 0;\n#X connect 2 0 7 0;\n";
    assert_same(s, 512);
}

/// `osc~ 440 -> delwrite~ d 100` (node 2) and `sig~ ms -> vd~ d` (node 3). Pd's sort starts from the source created
/// last (`ugen_add` prepends): `vd_first` creates the `osc~` first, so the `sig~` and the `vd~` are scheduled before
/// the writer (`x_zerodel` 64); else the `osc~` is created after the `sig~` and the writer runs first. `into_unit`:
/// `vd~ -> @U -> dac~` right, else `vd~ -> dac~` right and `osc~ -> @U -> dac~` left (4 @U, 5 dac~).
fn vd_shape(ms: &str, vd_first: bool, into_unit: bool) -> String {
    let (o, g) = if vd_first { (0, 1) } else { (1, 0) };
    let mut boxes = [
        String::new(),
        String::new(),
        "#X obj 10 40 delwrite~ d 100;\n".to_string(),
        "#X obj 100 40 vd~ d;\n".to_string(),
        "#X obj 10 70 @U;\n".to_string(),
        "#X obj 10 160 dac~;\n".to_string(),
    ];
    boxes[o] = "#X obj 10 10 osc~ 440;\n".to_string();
    boxes[g] = format!("#X obj 100 10 sig~ {};\n", ms);
    let mut s: String = boxes.concat();
    s.push_str(&format!(
        "#X connect {} 0 2 0;\n#X connect {} 0 3 0;\n",
        o, g
    ));
    if into_unit {
        s.push_str(&format!(
            "#X connect 3 0 4 0;\n#X connect 4 0 5 1;\n#X connect {} 0 5 0;\n",
            o
        ));
    } else {
        s.push_str(&format!(
            "#X connect 3 0 5 1;\n#X connect {} 0 4 0;\n#X connect 4 0 5 0;\n",
            o
        ));
    }
    s
}

/// A `vd~` Pd sorts before its writer reads 65 samples back at least: the cut reads it before the tick's writes.
#[test]
fn a_vd_sorted_before_its_writer_feeds_a_unit() {
    for ms in ["0", "0.5", "1.3", "2", "50"] {
        assert_same(&vd_shape(ms, true, true), 200);
    }
}

/// A `vd~` the last segment evaluates (it feeds no unit) runs beside its writer: either order.
#[test]
fn a_vd_that_feeds_no_unit_is_built_in_either_order() {
    for vd_first in [true, false] {
        for ms in ["0", "1", "50"] {
            assert_same(&vd_shape(ms, vd_first, false), 200);
        }
    }
}

/// A `vd~` Pd sorts after its writer can read the tick's own samples, which a cut tick writes after the unit.
#[test]
fn a_vd_sorted_after_its_writer_into_a_unit_is_refused() {
    for mode in MODES {
        let e = refusal(&vd_shape("50", false, true), mode);
        assert_eq!(
            e,
            "`vd~ d` (node 3) reads its delay line in the same tick: Pd runs its `delwrite~` first, so it reads from 1 \
             sample back, and its signal reaches the block unit block_unit_copy~ (node 4), which a cut tick runs \
             before the tick's delay writes",
            "{:?}",
            mode
        );
    }
}

/// `pd r` (a `block~ <block>` canvas: `inlet~ -> delwrite~ d 100`, `sig~ 5 -> vd~ d` created last, so Pd sorts it
/// first, `-> outlet~`), fed by `osc~ 440`; `into_unit`: `pd r -> @U -> dac~` right, else `pd r -> dac~` right and
/// `osc~ -> @U -> dac~` left (root nodes: 0 osc~, 1 pd r, 2 @U, 3 dac~).
fn canvas_vd(block: &str, into_unit: bool) -> String {
    let inner = format!(
        "#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ {};\n#X obj 100 40 sig~ 5;\n\
         #X obj 10 70 delwrite~ d 100;\n#X obj 100 70 vd~ d;\n\
         #X connect 0 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 1 0;\n",
        block
    );
    let wires = if into_unit {
        "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 1;\n#X connect 0 0 3 0;\n"
    } else {
        "#X connect 0 0 1 0;\n#X connect 1 0 3 1;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n"
    };
    format!(
        "#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 r 0;\n{}#X restore 10 50 pd r;\n#X obj 10 90 @U;\n\
         #X obj 10 130 dac~;\n{}",
        inner, wires
    )
}

/// A `vd~` in a `block~ 1` canvas beside the unit (sprayloops' `pd delayline`) runs in the last segment.
#[test]
fn a_vd_in_a_block_1_canvas_beside_a_unit_renders_the_same() {
    assert_same(&canvas_vd("1", false), 200);
}

/// Into the unit it can read 2 samples back, which the cut has not written yet.
#[test]
fn a_vd_in_a_block_1_canvas_into_a_unit_is_refused() {
    for mode in MODES {
        let e = refusal(&canvas_vd("1", true), mode);
        assert!(
            e.contains("`vd~ d`")
                && e.contains(
                    "it runs in a canvas of block 1, where Pd reads it from 2 samples back"
                )
                && e.contains("block_unit_copy~"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// clickstrings1's shape: `pd r` (canvas_vd's `block~ 1` line) records into a root `tabwrite~ t` (node `w`) that Pd
/// runs before every reader of `t`, so a cut tick evaluates its input, the `vd~`, in its first segment. `region`: the
/// reader is a `block~ 128` region `pd u` (`phasor~ 100 -> *~ 60 -> tabread4~ t -> outlet~`, created first so that Pd
/// sorts it last) into the right channel; else a root `tabread4~ t` there, and the cut tick has no unit.
fn early_writer_vd(region: bool) -> (String, usize) {
    let r = "#N canvas 0 0 450 300 r 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 outlet~;\n#X obj 100 10 block~ 1;\n\
             #X obj 100 40 sig~ 5;\n#X obj 10 70 delwrite~ d 100;\n#X obj 100 70 vd~ d;\n#X connect 0 0 4 0;\n\
             #X connect 3 0 5 0;\n#X connect 5 0 1 0;\n#X restore 10 50 pd r;\n";
    let tail = "#X obj 10 90 tabwrite~ t;\n#X obj 100 60 loadbang;\n#X obj 10 130 dac~;\n#X obj 200 130 table t 64;\n";
    if region {
        let u = "#N canvas 0 0 450 300 u 0;\n#X obj 100 10 block~ 128;\n#X obj 10 10 phasor~ 100;\n\
                 #X obj 10 40 *~ 60;\n#X obj 10 70 tabread4~ t;\n#X obj 10 100 outlet~;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X restore 200 10 pd u;\n";
        let s = format!(
            "#N canvas 0 0 450 300 12;\n{u}#X obj 10 10 osc~ 440;\n{r}{tail}#X connect 0 0 5 1;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 3 0;\n#X connect 2 0 5 0;\n"
        );
        (s, 3)
    } else {
        let s = format!(
            "#N canvas 0 0 450 300 12;\n#X obj 200 10 phasor~ 100;\n#X obj 200 40 *~ 60;\n\
             #X obj 200 70 tabread4~ t;\n#X obj 10 10 osc~ 440;\n{r}{tail}#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 7 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 5 0;\n\
             #X connect 4 0 7 0;\n"
        );
        (s, 5)
    }
}

/// The `vd~` reaches the early writer, not a unit's input: the refusal names the writer, and that pdlang writes every
/// delay line in the tick's last segment.
#[test]
fn a_block_1_vd_into_an_early_table_writer_is_refused_naming_the_writer() {
    for region in [true, false] {
        let (s, w) = early_writer_vd(region);
        let readers = if region {
            " in the block unit block~ (node "
        } else {
            ", so a cut tick records that writer in its first segment, before its readers;"
        };
        for mode in MODES {
            let e = lower(&s, mode).expect_err("refused");
            assert!(
                e.starts_with("`vd~ d` (node ")
                    && e.contains(&format!(
                        "reads its delay line in the same tick: it runs in a canvas of block 1, where Pd reads it \
                         from 2 samples back, and its signal reaches the `tabwrite~` (node {}) that Pd runs before \
                         its table's readers",
                        w
                    ))
                    && e.contains(readers)
                    && e.ends_with(
                        "pdlang writes every delay line in the tick's last segment, so that read is not modelled"
                    ),
                "{:?} region {}: {}",
                mode,
                region,
                e
            );
        }
    }
}

/// A `snapshot~` / `threshold~` with no timing class in the patch takes the static schedule's kernels (its timed
/// plan), which a cut tick does not carry: refused by name.
#[test]
fn a_static_schedule_snapshot_beside_a_unit_is_refused() {
    let s = "#X obj 10 10 osc~ 50;\n#X obj 10 40 @U;\n#X obj 100 70 snapshot~;\n#X obj 10 160 dac~;\n\
         #X obj 200 10 loadbang;\n#X obj 200 100 print S;\n#X obj 300 70 threshold~ 0.5 0 0.1 0;\n\
         #X obj 300 100 print T;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 0 2 0;\n#X connect 4 0 2 0;\n#X connect 2 0 5 0;\n\
         #X connect 1 0 6 0;\n#X connect 6 0 7 0;\n";
    for mode in MODES {
        assert_eq!(
            refusal(s, mode),
            "block_unit_copy~ (node 1) is a block unit, and a patch with a block unit does not build a `snapshot~` / \
             `threshold~` of the static control schedule yet",
            "{:?}",
            mode
        );
    }
}
