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
    };
    let opts = pdlang_control::control::HostOpts {
        host_gui: gui,
        ..Default::default()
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
