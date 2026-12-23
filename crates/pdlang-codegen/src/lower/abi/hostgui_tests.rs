//! `-fhost-gui`'s box table (docs/DESIGN-host-gui.md section 2): which boxes are listed, their ids by the index path
//! from the root canvas, their canonical classes and flags, and the two entry points that read it from the object.

use super::*;
use pdlang_front::pdparse::CompatMode;
use pdlang_front::pdtree::{ItemKind, PdFile};

/// The probe's abstraction: an `inlet`, a `tgl`, a message box and an `outlet` (boxes 0-3 of each instance).
const ABS: &str = "#N canvas 0 0 450 300 12;
#X obj 20 20 inlet;
#X obj 20 50 tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;
#X msg 20 80 set \\$1;
#X obj 20 110 outlet;
#X connect 0 0 1 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
";

/// A root `bng` (0), a comment (1) between it and a `tgl` (2), a `[pd sub]` (3) holding an `hsl` (3/1), a
/// graph-on-parent sub-patch (4) holding a `vsl` (4/0), a message box (5), a floatatom (6), two instances of
/// `phg_abs` (7, 8) each holding a `tgl` (k/1) and a message box (k/2), and a `print` (9). Every listed box is an
/// end of one of the file's `#X connect` lines, written with Pd's count.
const ROOT: &str = "#N canvas 0 0 600 400 12;
#X obj 30 30 bng 19 250 50 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000;
#X text 30 60 a comment between two boxes;
#X obj 30 90 tgl 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1;
#N canvas 0 0 450 300 sub 0;
#X obj 20 20 inlet;
#X obj 20 50 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;
#X connect 0 0 1 0;
#X restore 30 120 pd sub;
#N canvas 0 0 450 300 gop 0;
#X obj 10 10 vsl 15 128 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;
#X obj 40 10 outlet;
#X connect 0 0 1 0;
#X coords 0 -1 1 1 100 150 1 0 0;
#X restore 30 150 pd gop;
#X msg 30 200 1 2;
#X floatatom 30 230 5 0 0 0 - - - 0;
#X obj 30 260 phg_abs;
#X obj 130 260 phg_abs;
#X obj 30 300 print out;
#X connect 0 0 2 0;
#X connect 2 0 3 0;
#X connect 4 0 6 0;
#X connect 5 0 7 0;
#X connect 6 0 8 0;
#X connect 7 0 9 0;
#X connect 8 0 9 0;
";

/// A fresh directory holding `files` (name, text), for one test.
fn probe_dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdlang_hostgui_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

/// Every `#X connect` end of `text`, as the id path of the box it names (`prefix` then the canvas's own path).
fn connect_ends(text: &str, prefix: &[usize]) -> Vec<Vec<usize>> {
    let f = PdFile::parse("x.pd", text);
    // the index path of each canvas within the file
    let mut paths: Vec<Vec<usize>> = vec![Vec::new(); f.canvases.len()];
    for c in &f.canvases {
        for it in &c.items {
            if let ItemKind::Sub(child) = it.kind {
                let mut p = paths[c.id].clone();
                p.push(it.ordinal);
                paths[child] = p;
            }
        }
    }
    let mut out = Vec::new();
    for c in &f.canvases {
        for k in &c.connects {
            for end in [k.src, k.dst] {
                let mut p = prefix.to_vec();
                p.extend(&paths[c.id]);
                p.push(end);
                out.push(p);
            }
        }
    }
    out
}

fn hb(id: &str, cls: &'static str, flags: u32) -> HostBox {
    HostBox {
        id: id.to_string(),
        cls,
        flags,
    }
}

/// The table of the probe equals the hand-counted list: the comment and the sub-patch, instance and `print` boxes
/// are not listed but take their indices, a GOP sub-patch's widget is a box of the sub-patch, each instance numbers
/// its own boxes. Each listed box is an end of one of the files' `#X connect` lines at that path, and the pd-mode
/// loader drops none of those lines (a connection to a missing box or port would warn).
#[test]
fn the_box_table_lists_gui_and_message_boxes_by_index_path() {
    let d = probe_dir("table", &[("phg_t.pd", ROOT), ("phg_abs.pd", ABS)]);
    let path = d.join("phg_t.pd").to_string_lossy().into_owned();
    let t = box_table(&path, ROOT, &[]).expect("loads");
    let io = BOX_IN | BOX_OUT;
    let want = vec![
        hb("0", "bng", io),
        hb("2", "tgl", io),
        hb("3/1", "hsl", io),
        hb("4/0", "vsl", io),
        hb("5", "msg", BOX_IN),
        hb("6", "floatatom", io),
        hb("7/1", "tgl", io),
        hb("7/2", "msg", BOX_IN),
        hb("8/1", "tgl", io),
        hb("8/2", "msg", BOX_IN),
    ];
    assert_eq!(t, want);
    let mut ends = connect_ends(ROOT, &[]);
    ends.extend(connect_ends(ABS, &[7]));
    ends.extend(connect_ends(ABS, &[8]));
    for b in &t {
        let id: Vec<usize> = b.id.split('/').map(|s| s.parse().unwrap()).collect();
        assert!(ends.contains(&id), "{} is no #X connect end", b.id);
    }
    let (_, info) =
        pdlang_front::pdtree::load_patch_file_mode(&path, ROOT, CompatMode::Libpd).expect("loads");
    assert!(info.warnings.is_empty(), "{:?}", info.warnings);
    assert_eq!(info.instances, 2);
    let _ = std::fs::remove_dir_all(&d);
}

/// The listed classes under every creator name Pd has for them, by canonical name; `vu` is OUT only, a message box IN
/// only; the old dials `hdl` / `vdl` and ELSE's `knob` are listed under their own names; `cnv`, comments, graphs' and
/// sub-patches' boxes and other objects are not listed.
#[test]
fn listed_classes_and_their_flags() {
    let io = Some(("x", BOX_IN | BOX_OUT));
    let cls = listed_class;
    for (alias, canon) in [
        ("bng", "bng"),
        ("tgl", "tgl"),
        ("toggle", "tgl"),
        ("hsl", "hsl"),
        ("hslider", "hsl"),
        ("vsl", "vsl"),
        ("vslider", "vsl"),
        ("nbx", "nbx"),
        ("my_numbox", "nbx"),
        ("hradio", "hradio"),
        ("rdb", "hradio"),
        ("radiobut", "hradio"),
        ("radiobutton", "hradio"),
        ("vradio", "vradio"),
        ("hdl", "hdl"),
        ("vdl", "vdl"),
        ("knob", "knob"),
        ("else/knob", "knob"),
    ] {
        assert_eq!(
            cls("obj", Some(alias)),
            io.map(|(_, f)| (canon, f)),
            "{}",
            alias
        );
    }
    assert_eq!(cls("obj", Some("vu")), Some(("vu", BOX_OUT)));
    for atom in ["floatatom", "symbolatom", "listbox"] {
        assert_eq!(cls(atom, None), Some((atom, BOX_IN | BOX_OUT)));
    }
    assert_eq!(cls("msg", None), Some(("msg", BOX_IN)));
    for c in ["cnv", "my_canvas", "print", "pd", "else/cnv"] {
        assert_eq!(cls("obj", Some(c)), None, "{}", c);
    }
    assert_eq!(cls("obj", None), None);
    for sel in ["text", "restore", "scalar"] {
        assert_eq!(cls(sel, None), None, "{}", sel);
    }
}

/// include/pdlang.h's `pdlang_box_info_t`.
#[repr(C)]
struct BoxInfo {
    id: *const std::os::raw::c_char,
    cls: *const std::os::raw::c_char,
    flags: u32,
}

/// A patch of a `toggle` box (listed as `tgl`), a comment, a message box, a `[pd sub]` holding a floatatom and an
/// `hsl`, a `vu` and an `osc~ -> dac~` (the lowering needs a `dac~`).
const SMALL: &str = "#N canvas 0 0 450 300 12;
#X obj 20 20 toggle 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;
#X text 20 50 note;
#X msg 20 80 bang;
#N canvas 0 0 450 300 sub 0;
#X floatatom 20 20 5 0 0 0 - - - 0;
#X obj 20 50 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;
#X connect 0 0 1 0;
#X restore 20 110 pd sub;
#X obj 20 140 vu 15 120 empty empty -1 -8 0 10 #404040 #000000 1 0;
#X obj 200 20 osc~ 440;
#X obj 200 50 dac~;
#X connect 0 0 2 0;
#X connect 5 0 6 0;
";

/// The ctx module of `text` (at `path`) in `mode`, `-fhost-gui` on or off.
fn ctx_module<'c>(
    ctx: &'c Context,
    path: &str,
    text: &str,
    mode: CompatMode,
    gui: bool,
) -> Module<'c> {
    let opts = pdlang_control::control::HostOpts {
        host_gui: gui,
        ..Default::default()
    };
    ctx_module_with(ctx, path, text, mode, opts)
}

/// The ctx module of `text` (at `path`) in `mode`, built with the host options `opts`.
fn ctx_module_with<'c>(
    ctx: &'c Context,
    path: &str,
    text: &str,
    mode: CompatMode,
    opts: pdlang_control::control::HostOpts,
) -> Module<'c> {
    let req = crate::compile::Request {
        path,
        text,
        compat: mode,
        random_seeds: None,
        noise_seeds: None,
        max_sr: 48000,
        abi: crate::compile::Abi::Ctx,
        include: &[],
        finite_math_only: false,
        math_host: false,
        precision: pdlang_front::pdparse::Precision::Double,
        sym_prefix: "",
        text_line_cap: 64,
        max_pending_messages: pdlang_control::control::PD_DELAY_SLOTS_MAX,
        host_atoms: pdlang_control::control::HostAtoms::All,
        host_receives: None,
        host_block_multiple: 1,
    };
    pdlang_control::control::with_host_opts(opts, || {
        match crate::compile::build(ctx, &req, |_, _| -> Result<(), ()> { Ok(()) }) {
            Ok((m, _)) => m,
            Err(crate::compile::Failure::Lower(e, _)) => panic!("lower: {e}"),
            Err(crate::compile::Failure::Verify(e)) => panic!("verify: {e}"),
            Err(_) => panic!("load / check failed"),
        }
    })
}

/// The compiled object's table read through `pdlang_box_count` / `pdlang_box_info` (JIT) is the table, in libpd and
/// pdlang mode: ids, classes and flags; an index out of range (the count, -1) answers 0 and leaves `info` untouched;
/// a NULL `info` answers 1 for an index in range. Without the flag the object defines neither entry point.
#[test]
fn the_object_reads_its_box_table_through_the_entry_points() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    type CountFn = unsafe extern "C" fn() -> i32;
    type InfoFn = unsafe extern "C" fn(i32, *mut BoxInfo) -> i32;
    let io = BOX_IN | BOX_OUT;
    let want = [
        hb("0", "tgl", io),
        hb("2", "msg", BOX_IN),
        hb("3/0", "floatatom", io),
        hb("3/1", "hsl", io),
        hb("4", "vu", BOX_OUT),
    ];
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = ctx_module(&ctx, "phg_small.pd", SMALL, mode, true);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        // SAFETY: the signatures of include/pdlang.h; the table's strings are static in the module.
        let count = unsafe { ee.get_function::<CountFn>("pdlang_box_count") }.expect("count");
        let info = unsafe { ee.get_function::<InfoFn>("pdlang_box_info") }.expect("info");
        let n = unsafe { count.call() };
        assert_eq!(n, want.len() as i32, "{:?}", mode);
        let cstr = |p: *const std::os::raw::c_char| {
            unsafe { std::ffi::CStr::from_ptr(p) }
                .to_string_lossy()
                .into_owned()
        };
        let mut got = Vec::new();
        for i in 0..n {
            let mut e = BoxInfo {
                id: std::ptr::null(),
                cls: std::ptr::null(),
                flags: 99,
            };
            assert_eq!(unsafe { info.call(i, &mut e) }, 1);
            got.push((cstr(e.id), cstr(e.cls), e.flags));
            assert_eq!(unsafe { info.call(i, std::ptr::null_mut()) }, 1);
        }
        let want_t: Vec<(String, String, u32)> = want
            .iter()
            .map(|b| (b.id.clone(), b.cls.to_string(), b.flags))
            .collect();
        assert_eq!(got, want_t, "{:?}", mode);
        for bad in [n, n + 5, -1, i32::MIN] {
            let mut e = BoxInfo {
                id: std::ptr::null(),
                cls: std::ptr::null(),
                flags: 99,
            };
            assert_eq!(unsafe { info.call(bad, &mut e) }, 0, "{}", bad);
            assert!(e.id.is_null() && e.cls.is_null() && e.flags == 99);
        }
        let plain = Context::create();
        let m = ctx_module(&plain, "phg_small.pd", SMALL, mode, false);
        for f in ["pdlang_box_count", "pdlang_box_info"] {
            assert!(m.get_function(f).is_none(), "{} without -fhost-gui", f);
        }
    }
}

/// Four value boxes (0-3: `nbx` A, `hsl` B, `nbx` C, an unconnected `nbx` D) and the loadbang's two delays, at 72
/// and 84 samples (48 kHz): the first sends 7 to A, 3 to B and 9 to C, the second 8 to A and 0 to C (C back to its
/// value).
const REPORT: &str = "#N canvas 0 0 600 400 10;
#X obj 20 20 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;
#X obj 20 50 hsl 128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;
#X obj 20 80 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;
#X obj 20 110 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;
#X obj 200 20 loadbang;
#X obj 200 50 delay 1.5;
#X obj 300 50 delay 1.75;
#X msg 200 80 7;
#X msg 240 80 3;
#X msg 280 80 9;
#X msg 320 80 8;
#X msg 360 80 0;
#X connect 4 0 5 0;
#X connect 4 0 6 0;
#X connect 5 0 7 0;
#X connect 5 0 8 0;
#X connect 5 0 9 0;
#X connect 6 0 10 0;
#X connect 6 0 11 0;
#X connect 7 0 0 0;
#X connect 8 0 1 0;
#X connect 9 0 2 0;
#X connect 10 0 0 0;
#X connect 11 0 2 0;
";

thread_local! {
    /// The `pdlang_host_gui` calls of the running test: (index, ts, the float atoms).
    static GUI_SEEN: std::cell::RefCell<Vec<(i32, u32, Vec<f32>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The test's `pdlang_host_gui` (include/pdlang.h): records the call; every atom must be a float.
extern "C" fn gui_hook(_ctx: *mut u8, index: i32, ts: u32, atoms: *const Atom, n: i32) {
    // SAFETY: the module passes `n` atoms at `atoms`, valid during the call.
    let a = unsafe { std::slice::from_raw_parts(atoms, n as usize) };
    assert!(a.iter().all(|x| x.ty == 1), "float atoms");
    GUI_SEEN.with(|s| {
        s.borrow_mut()
            .push((index, ts, a.iter().map(|x| x.f).collect()))
    });
}

/// include/pdlang.h's `pdlang_atom`.
#[repr(C)]
struct Atom {
    ty: u32,
    f: f32,
    s: *const std::os::raw::c_char,
}

/// The report at the end of `pdlang_process` (docs/DESIGN-host-gui.md section 4), JIT-run in libpd and pdlang mode
/// over three 64-sample calls: the first reports every value box once (its value at the end of the call, ts 0);
/// the second, where A changes twice, B once and C changes and changes back, reports A with its last value and B,
/// in box-index order, each with the ts of its last change (pdlang mode's sample clock: the delays' own samples; libpd
/// mode: Pd's logical time, the same here), and nothing for C or the unchanged D; the third reports nothing. The
/// patch has no print: the report is its only output.
#[test]
fn the_report_is_one_call_per_changed_box_in_index_order() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = ctx_module(&ctx, "phg_report.pd", REPORT, mode, true);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_gui")
            .expect("imports pdlang_host_gui");
        ee.add_global_mapping(&f, gui_hook as *const () as usize);
        // SAFETY: the signatures of include/pdlang.h.
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let process = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz.div_ceil(16)];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut l = vec![0f32; 64];
        let mut r = vec![0f32; 64];
        let chans = [l.as_mut_ptr(), r.as_mut_ptr()];
        GUI_SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        assert!(
            GUI_SEEN.with(|s| s.borrow().is_empty()),
            "no report from pdlang_init"
        );
        let mut calls = Vec::new();
        for _ in 0..3 {
            unsafe { process.call(cp, chans.as_ptr(), 64) };
            calls.push(GUI_SEEN.with(|s| std::mem::take(&mut *s.borrow_mut())));
        }
        let first: Vec<(i32, u32, Vec<f32>)> = (0..4).map(|i| (i, 0, vec![0.0])).collect();
        assert_eq!(calls[0], first, "{:?}: the first call", mode);
        assert_eq!(
            calls[1],
            vec![(0, 84, vec![8.0]), (1, 72, vec![3.0])],
            "{:?}: the second call",
            mode
        );
        assert!(calls[2].is_empty(), "{:?}: the third call", mode);
        // Without the flag the object has no report and no host GUI import.
        let plain = Context::create();
        let m = ctx_module(&plain, "phg_report.pd", REPORT, mode, false);
        assert!(m.get_function("pdlang_host_gui").is_none());
        assert!(m.get_function("pdlang_gui_report").is_none());
    }
}

/// The user-action probe: an `hsl` of range 100..0 (box 0), an `hradio` of 8 cells (1), a `vu` (2, OUT only), a
/// `tgl` (3), a message box `7` (4) into an `nbx` (5). Nothing prints: the report shows each box's value.
const INPUT: &str = "#N canvas 0 0 600 400 12;
#X obj 20 20 hsl 128 15 100 0 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1;
#X obj 20 50 hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0;
#X obj 20 80 vu 15 120 empty empty -1 -8 0 10 #404040 #000000 1 0;
#X obj 20 220 tgl 15 0 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;
#X msg 20 250 7;
#X obj 20 280 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;
#X connect 4 0 5 0;
";

/// `pdlang_gui_input` and `pdlang_box_click` (docs/DESIGN-host-gui.md section 4, "Index addressing"), JIT-run in libpd
/// and pdlang mode at `--max-host-pending=4`: `pdlang_gui_input` answers 0 for an index out of range (the count, -1),
/// the OUT-only `vu`, a bang into the slider (its mask lacks it), a float into the `msg` (only a click queues to it),
/// `n` past `--max-host-atoms` (4), a symbol atom and a full pending pool (the fifth input of a call); it clips a
/// float into the slider to its range given in either order (-5 -> 0, 150 -> 100, the slider's start) and truncates a radio's before its
/// cell clip (2.7 -> 2, 9 -> 7, -1 -> 0), and a bang into the `tgl` is its click (flip to 1). `pdlang_box_click`
/// answers 0 for every box but the `msg`, whose click outputs its `7` into the `nbx`. Each accepted input is seen in
/// the next call's report.
#[test]
fn the_user_action_is_queued_clipped_and_refused_by_the_index_table() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
    type InputFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
    type ClickFn = unsafe extern "C" fn(*mut u8, i32, f64) -> i32;
    let fl = |v: f32| Atom {
        ty: 1,
        f: v,
        s: std::ptr::null(),
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let opts = pdlang_control::control::HostOpts {
            host_gui: true,
            max_pending: 4,
            ..Default::default()
        };
        let m = ctx_module_with(&ctx, "phg_input.pd", INPUT, mode, opts);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_gui")
            .expect("imports pdlang_host_gui");
        ee.add_global_mapping(&f, gui_hook as *const () as usize);
        // SAFETY: the signatures of include/pdlang.h.
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let process = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let input = unsafe { ee.get_function::<InputFn>("pdlang_gui_input") }.unwrap();
        let click = unsafe { ee.get_function::<ClickFn>("pdlang_box_click") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz.div_ceil(16)];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut l = vec![0f32; 64];
        let mut r = vec![0f32; 64];
        let chans = [l.as_mut_ptr(), r.as_mut_ptr()];
        unsafe { init.call(cp, 48000.0) };
        let run = || {
            GUI_SEEN.with(|s| s.borrow_mut().clear());
            unsafe { process.call(cp, chans.as_ptr(), 64) };
            GUI_SEEN
                .with(|s| std::mem::take(&mut *s.borrow_mut()))
                .into_iter()
                .map(|(i, _, v)| (i, v))
                .collect::<Vec<_>>()
        };
        let first = run();
        assert_eq!(
            first.len(),
            5,
            "{:?}: every value box once: {:?}",
            mode,
            first
        );
        let send = |i: i32, atoms: &[Atom]| unsafe {
            input.call(cp, i, 0.0, atoms.as_ptr(), atoms.len() as i32)
        };
        let sym = Atom {
            ty: 2,
            f: 0.0,
            s: c"x".as_ptr(),
        };
        let refused: [(i32, Vec<Atom>, &str); 7] = [
            (6, vec![fl(1.0)], "index past the table"),
            (-1, vec![fl(1.0)], "a negative index"),
            (2, vec![fl(1.0)], "the OUT-only vu"),
            (0, vec![], "a bang into the slider"),
            (4, vec![fl(1.0)], "a float into the msg"),
            (
                0,
                (0..5).map(|k| fl(k as f32)).collect(),
                "n past --max-host-atoms",
            ),
            (0, vec![sym], "a symbol into the slider"),
        ];
        for (i, a, what) in &refused {
            assert_eq!(send(*i, a), 0, "{:?}: {}", mode, what);
        }
        for i in [0, 1, 2, 3, 5, 6, -1] {
            assert_eq!(
                unsafe { click.call(cp, i, 0.0) },
                0,
                "{:?}: click {}",
                mode,
                i
            );
        }
        assert!(
            run().is_empty(),
            "{:?}: a refused input changes nothing",
            mode
        );
        assert_eq!(send(0, &[fl(-5.0)]), 1);
        assert_eq!(send(1, &[fl(2.7)]), 1);
        assert_eq!(send(3, &[]), 1, "{:?}: the tgl's click", mode);
        assert_eq!(
            unsafe { click.call(cp, 4, 0.0) },
            1,
            "{:?}: the msg's click",
            mode
        );
        assert_eq!(
            send(0, &[fl(1.0)]),
            0,
            "{:?}: the pool's fifth message",
            mode
        );
        assert_eq!(
            run(),
            vec![
                (0, vec![0.0]),
                (1, vec![2.0]),
                (3, vec![1.0]),
                (5, vec![7.0])
            ],
            "{:?}: the clipped slider, the truncated radio, the flipped tgl, the clicked msg's nbx",
            mode
        );
        assert_eq!(send(0, &[fl(150.0)]), 1);
        assert_eq!(send(1, &[fl(9.0)]), 1);
        assert_eq!(
            run(),
            vec![(0, vec![100.0]), (1, vec![7.0])],
            "{:?}: the clips' other ends",
            mode
        );
        assert_eq!(send(1, &[fl(-1.0)]), 1);
        assert_eq!(run(), vec![(1, vec![0.0])], "{:?}: a radio's -1", mode);
    }
}

/// The G3b probe: an unconnected `bng` (box 0), an old dial `hdl` of 4 cells with its change flag (1) into a `[list]`
/// (its lowering needs an outgoing connection), and a `tgl` with its init flag, saved value 4 and nonzero 4 (3).
/// Nothing prints: the report shows each box's value.
const G3B: &str = "#N canvas 0 0 600 400 12;
#X obj 20 20 bng 19 250 50 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000;
#X obj 20 50 hdl 15 1 0 4 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0;
#X obj 20 80 list;
#X obj 20 110 tgl 15 1 empty empty empty 17 7 0 10 #fcfcfc #000000 #000000 4 4;
#X connect 1 0 2 0;
";

/// The `bng`, the old dial and a `tgl` with its init flag under `-fhost-gui` (docs/DESIGN-host-gui.md section 3),
/// JIT-run in libpd and pdlang mode: the first call reports the dial's cell 0 and the `tgl`'s 4 (its init flag: the
/// value the load left) but not the `bng`, which has not banged; `pdlang_gui_input` answers 0 for a float into the
/// `bng`, a bang into the dial, and the indices 3 and -1, and `pdlang_box_click` for the `bng`. Two clicks on the
/// `bng` in one call report once with no atoms; a call without a click reports nothing for it. A dial's float is
/// truncated and clipped to its cells (2.9 -> 2, 9 -> 3, -4 -> 0); a click on the `tgl` flips 4 -> 0 -> 4.
#[test]
fn the_bng_is_one_call_per_banging_process_call_and_a_dials_float_is_clipped() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
    type InputFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
    type ClickFn = unsafe extern "C" fn(*mut u8, i32, f64) -> i32;
    let fl = |v: f32| Atom {
        ty: 1,
        f: v,
        s: std::ptr::null(),
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = ctx_module(&ctx, "phg_g3b.pd", G3B, mode, true);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_gui")
            .expect("imports pdlang_host_gui");
        ee.add_global_mapping(&f, gui_hook as *const () as usize);
        // SAFETY: the signatures of include/pdlang.h.
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let process = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let input = unsafe { ee.get_function::<InputFn>("pdlang_gui_input") }.unwrap();
        let click = unsafe { ee.get_function::<ClickFn>("pdlang_box_click") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz.div_ceil(16)];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut l = vec![0f32; 64];
        let mut r = vec![0f32; 64];
        let chans = [l.as_mut_ptr(), r.as_mut_ptr()];
        unsafe { init.call(cp, 48000.0) };
        let run = || {
            GUI_SEEN.with(|s| s.borrow_mut().clear());
            unsafe { process.call(cp, chans.as_ptr(), 64) };
            GUI_SEEN
                .with(|s| std::mem::take(&mut *s.borrow_mut()))
                .into_iter()
                .map(|(i, _, v)| (i, v))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            run(),
            vec![(1, vec![0.0]), (2, vec![4.0])],
            "{:?}: the first call: the dial and the init tgl, not the bng",
            mode
        );
        let send = |i: i32, atoms: &[Atom]| unsafe {
            input.call(cp, i, 0.0, atoms.as_ptr(), atoms.len() as i32)
        };
        let refused: [(i32, Vec<Atom>, &str); 4] = [
            (0, vec![fl(1.0)], "a float into the bng"),
            (1, vec![], "a bang into the dial"),
            (3, vec![fl(1.0)], "index past the table"),
            (-1, vec![fl(1.0)], "a negative index"),
        ];
        for (i, a, what) in &refused {
            assert_eq!(send(*i, a), 0, "{:?}: {}", mode, what);
        }
        assert_eq!(
            unsafe { click.call(cp, 0, 0.0) },
            0,
            "{:?}: click bng",
            mode
        );
        assert!(
            run().is_empty(),
            "{:?}: a refused input changes nothing",
            mode
        );
        assert_eq!(send(0, &[]), 1, "{:?}: the bng's click", mode);
        assert_eq!(send(0, &[]), 1, "{:?}: its second click", mode);
        assert_eq!(send(1, &[fl(2.9)]), 1);
        assert_eq!(
            run(),
            vec![(0, vec![]), (1, vec![2.0])],
            "{:?}: two clicks, one call; the truncated dial",
            mode
        );
        assert!(run().is_empty(), "{:?}: no click, no call", mode);
        assert_eq!(send(1, &[fl(9.0)]), 1);
        assert_eq!(send(2, &[]), 1, "{:?}: the init tgl's click", mode);
        assert_eq!(
            run(),
            vec![(1, vec![3.0]), (2, vec![0.0])],
            "{:?}: the dial's last cell; the tgl off",
            mode
        );
        assert_eq!(send(1, &[fl(-4.0)]), 1);
        assert_eq!(send(2, &[]), 1);
        assert_eq!(
            run(),
            vec![(1, vec![0.0]), (2, vec![4.0])],
            "{:?}: the dial's first cell; the tgl back to its nonzero",
            mode
        );
    }
}

/// The G3c probe: a `symbolatom` (box 0), a `listbox` (1), an ELSE `knob` of range 100..0 (2) into an `nbx` (3),
/// a `knob` in its infinite mode (4, argument 12 `x_circular` 2), and a loadbang's `[symbol hello(` into a
/// `[symbol]`'s right inlet (5-7), which names `hello` in the plan's symbol table (the `[symbol]` never outputs).
/// Nothing prints: the report shows each box's value.
const G3C: &str = "#N canvas 0 0 600 400 12;
#X symbolatom 20 20 10 0 0 0 - - - 0;
#X listbox 20 50 20 0 0 0 - - - 0;
#X obj 20 80 knob 50 100 0 0 0 empty empty;
#X obj 20 140 nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256;
#X obj 120 80 knob 50 0 127 0 0 empty empty #dfdfdf #7c7c7c #000000 1 2;
#X obj 200 20 loadbang;
#X msg 200 50 symbol hello;
#X obj 200 80 symbol;
#X connect 2 0 3 0;
#X connect 5 0 6 0;
#X connect 6 0 7 1;
#X connect 7 0 0 0;
";

/// One atom a typed `pdlang_host_gui` call reported.
#[derive(Debug, PartialEq)]
enum Seen {
    F(f32),
    S(String),
}

thread_local! {
    /// The typed `pdlang_host_gui` calls of the running test: (index, the atoms).
    static TYPED_SEEN: std::cell::RefCell<Vec<(i32, Vec<Seen>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The test's `pdlang_host_gui` for typed atoms: records each float and each symbol's string.
extern "C" fn typed_hook(_ctx: *mut u8, index: i32, _ts: u32, atoms: *const Atom, n: i32) {
    // SAFETY: the module passes `n` atoms at `atoms`, valid during the call, a symbol's string NUL-terminated.
    let a = unsafe { std::slice::from_raw_parts(atoms, n as usize) };
    let v = a
        .iter()
        .map(|x| match x.ty {
            1 => Seen::F(x.f),
            2 => {
                assert!(!x.s.is_null(), "a symbol atom's string");
                Seen::S(
                    unsafe { std::ffi::CStr::from_ptr(x.s) }
                        .to_string_lossy()
                        .into_owned(),
                )
            }
            t => panic!("atom type {t}"),
        })
        .collect();
    TYPED_SEEN.with(|s| s.borrow_mut().push((index, v)));
}

/// The atom boxes and ELSE's `knob` under `-fhost-gui` (docs/DESIGN-host-gui.md section 3), JIT-run in libpd and
/// pdlang mode: the first call reports the `symbolatom`'s empty symbol, the `listbox`'s no atoms and each float
/// box's 0. `pdlang_gui_input` takes a symbol the plan names into the `symbolatom` and answers 0 for one it does not
/// name, a float, no atoms and two atoms; the `listbox` takes a list of floats and symbols and answers 0 past
/// `--max-host-atoms` (5 atoms), for no atoms and for an unknown symbol; a `knob`'s float is clipped to its range
/// given in either order (150 -> 100, -5 -> 0) and output (the `nbx` it feeds shows it), not clipped in the infinite
/// mode. A value set again is not reported again; a one-symbol list is the symbol.
#[test]
fn the_atom_boxes_take_symbols_and_lists_and_a_knobs_float_is_clipped() {
    use inkwell::targets::{InitializationConfig, Target};
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
    type InputFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
    let fl = |v: f32| Atom {
        ty: 1,
        f: v,
        s: std::ptr::null(),
    };
    let sy = |s: &'static std::ffi::CStr| Atom {
        ty: 2,
        f: 0.0,
        s: s.as_ptr(),
    };
    let s = |x: &str| Seen::S(x.to_string());
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let m = ctx_module(&ctx, "phg_g3c.pd", G3C, mode, true);
        let ee = m
            .create_jit_execution_engine(inkwell::OptimizationLevel::None)
            .expect("jit");
        let f = m
            .get_function("pdlang_host_gui")
            .expect("imports pdlang_host_gui");
        ee.add_global_mapping(&f, typed_hook as *const () as usize);
        // SAFETY: the signatures of include/pdlang.h.
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let process = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.unwrap();
        let input = unsafe { ee.get_function::<InputFn>("pdlang_gui_input") }.unwrap();
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz.div_ceil(16)];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let mut l = vec![0f32; 64];
        let mut r = vec![0f32; 64];
        let chans = [l.as_mut_ptr(), r.as_mut_ptr()];
        unsafe { init.call(cp, 48000.0) };
        let run = || {
            TYPED_SEEN.with(|s| s.borrow_mut().clear());
            unsafe { process.call(cp, chans.as_ptr(), 64) };
            TYPED_SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
        };
        assert_eq!(
            run(),
            vec![
                (0, vec![s("")]),
                (1, vec![]),
                (2, vec![Seen::F(0.0)]),
                (3, vec![Seen::F(0.0)]),
                (4, vec![Seen::F(0.0)]),
            ],
            "{:?}: the first call: the empty symbol, no atoms, the floats' 0",
            mode
        );
        let send = |i: i32, atoms: &[Atom]| unsafe {
            input.call(cp, i, 0.0, atoms.as_ptr(), atoms.len() as i32)
        };
        let refused: [(i32, Vec<Atom>, &str); 8] = [
            (0, vec![sy(c"nope")], "a symbol the plan does not name"),
            (0, vec![fl(1.0)], "a float into the symbolatom"),
            (0, vec![], "no atoms into the symbolatom"),
            (
                0,
                vec![sy(c"hello"), sy(c"hello")],
                "two atoms into the symbolatom",
            ),
            (
                1,
                (0..5).map(|k| fl(k as f32)).collect(),
                "5 atoms into the listbox",
            ),
            (1, vec![], "no atoms into the listbox"),
            (1, vec![fl(1.0), sy(c"nope")], "an unknown symbol in a list"),
            (2, vec![sy(c"hello")], "a symbol into the knob"),
        ];
        for (i, a, what) in &refused {
            assert_eq!(send(*i, a), 0, "{:?}: {}", mode, what);
        }
        assert!(
            run().is_empty(),
            "{:?}: a refused input changes nothing",
            mode
        );
        assert_eq!(send(0, &[sy(c"hello")]), 1, "{:?}: the symbolatom", mode);
        assert_eq!(
            send(1, &[fl(1.0), sy(c"hello"), fl(-2.5), fl(4.0)]),
            1,
            "{:?}: a list of 4",
            mode
        );
        assert_eq!(send(2, &[fl(150.0)]), 1);
        assert_eq!(send(4, &[fl(1000.0)]), 1);
        assert_eq!(
            run(),
            vec![
                (0, vec![s("hello")]),
                (
                    1,
                    vec![Seen::F(1.0), s("hello"), Seen::F(-2.5), Seen::F(4.0)]
                ),
                (2, vec![Seen::F(100.0)]),
                (3, vec![Seen::F(100.0)]),
                (4, vec![Seen::F(1000.0)]),
            ],
            "{:?}: the symbol, the list, the clipped knob and its output, the infinite knob",
            mode
        );
        assert_eq!(send(0, &[sy(c"hello")]), 1);
        assert_eq!(send(1, &[sy(c"hello")]), 1);
        assert_eq!(send(2, &[fl(-5.0)]), 1);
        assert_eq!(
            run(),
            vec![
                (1, vec![s("hello")]),
                (2, vec![Seen::F(0.0)]),
                (3, vec![Seen::F(0.0)])
            ],
            "{:?}: the same symbol again (no call), a one-symbol list, the knob's other end",
            mode
        );
        assert_eq!(send(1, &[sy(c"hello")]), 1);
        assert!(run().is_empty(), "{:?}: the same list again", mode);
    }
}

/// `host-gui-box`: one warning per listed box without its input target (an IN box) or its display entry (an OUT
/// box), saying which it lacks, with the box's index, id and node; a box with both, an OUT-only `vu` with its
/// display entry and an IN-only `msg` with its target give none.
#[test]
fn a_listed_box_without_its_target_or_display_entry_is_warned() {
    use pdlang_control::control::warn;
    let io = BOX_IN | BOX_OUT;
    let t = [
        hb("0", "symbolatom", io),
        hb("1", "floatatom", io),
        hb("2/0", "vu", BOX_OUT),
        hb("3", "msg", BOX_IN),
        hb("4", "tgl", io),
        hb("5", "msg", BOX_IN),
        hb("6", "nbx", io),
    ];
    let node = |i: u32| (i != 4).then_some(NodeId::new(10 + i as usize));
    let w = dead_box_warnings(&t, &[1, 3, 6], &[1, 2, 4], node);
    let got: Vec<(&str, Option<usize>, &str)> = w
        .iter()
        .map(|w| (w.name, w.node.map(|n| n.untyped()), w.text.as_str()))
        .collect();
    let both = "takes no user action from the host (`pdlang_gui_input` on it answers 0) and never reports its \
                displayed value (`pdlang_host_gui` is never called for it)";
    let tail = ": pdlang does not lower this form of the box in this build";
    assert_eq!(
        got,
        vec![
            (
                warn::HOST_GUI_BOX,
                Some(10),
                format!("control: `symbolatom` (node 10): listed box 0 (id `0`) {}{}", both, tail).as_str()
            ),
            (
                warn::HOST_GUI_BOX,
                None,
                format!(
                    "control: `tgl`: listed box 4 (id `4`) takes no user action from the host (`pdlang_gui_input` \
                     on it answers 0){}",
                    tail
                )
                .as_str()
            ),
            (
                warn::HOST_GUI_BOX,
                Some(15),
                format!(
                    "control: `msg` (node 15): listed box 5 (id `5`) takes no click from the host \
                     (`pdlang_box_click` on it answers 0){}",
                    tail
                )
                .as_str()
            ),
            (
                warn::HOST_GUI_BOX,
                Some(16),
                format!(
                    "control: `nbx` (node 16): listed box 6 (id `6`) never reports its displayed value \
                     (`pdlang_host_gui` is never called for it){}",
                    tail
                )
                .as_str()
            ),
        ]
    );
    assert!(dead_box_warnings(&[], &[], &[], node).is_empty());
}
