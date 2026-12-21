//! The box-index rule ([`boxindex::x_record`], `docs/DESIGN-parser.md` "Box indices") per record kind: the tree's
//! ordinals in each reading and the loaded patch's connections in each mode; and `boxindex_corpus`, the check of the
//! rule against every `#X connect` of a set of corpora.

use super::*;
use crate::pdparse::CompatMode;
use crate::pdparse::NodeId;

const MODES: [CompatMode; 3] = [CompatMode::Libpd, CompatMode::Pdlang, CompatMode::Hvcc];

/// A fresh directory for one test (scratch, removed by the test).
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_boxindex_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (name, text) in files {
        std::fs::write(d.join(name), text).unwrap();
    }
    d
}

/// Load `text` as the root file `pbi_<tag>.pd` in mode `m`.
fn load(tag: &str, text: &str, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let name = format!("pbi_{}.pd", tag);
    let d = dir(&format!("{}_{:?}", tag, m), &[(&name, text)]);
    let p = d.join(&name);
    let r = load_patch_file_mode(p.to_str().unwrap(), text, m);
    let _ = std::fs::remove_dir_all(&d);
    r
}

/// Each edge of `p` as (source name, outlet, destination name, inlet).
fn ends(p: &Patch) -> Vec<(String, OutletIdx, String, usize)> {
    let name = |i: usize| {
        p.node(NodeId::from_untyped(i))
            .map(|n| n.name.clone())
            .unwrap_or_default()
    };
    let mut v: Vec<_> = p
        .edges
        .iter()
        .map(|e| {
            (
                name(e.src_node.untyped()),
                e.src_outlet,
                name(e.dst_node.untyped()),
                e.dst_inlet.index(),
            )
        })
        .collect();
    v.sort();
    v
}

fn e(s: &str, o: OutletIdx, d: &str, i: usize) -> (String, OutletIdx, String, usize) {
    (s.to_string(), o, d.to_string(), i)
}

/// The class (or kind) of each item of canvas `c`.
fn items(f: &PdFile, c: CanvasId) -> Vec<String> {
    f.canvases[c]
        .items
        .iter()
        .map(|it| item_text(f, it))
        .collect()
}

/// `#X declare` (a canvas record) takes no index; a `[declare]` box (`#X obj ... declare`) takes one like any box;
/// `#X f` after a box sets its width and takes none.
#[test]
fn declare_record_declare_box_and_width_after_a_box() {
    let t = "#N canvas 0 0 450 300 12;\n#X declare -path pbi_lib;\n#X obj 10 200 declare -path pbi_lib;\n\
             #X obj 10 10 loadbang;\n#X msg 10 40 7;\n#X f 12;\n#X obj 10 80 print x;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for f in [PdFile::parse("t.pd", t), PdFile::parse_hvcc("t.pd", t)] {
        assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
        assert_eq!(
            items(&f, 0),
            vec!["declare", "loadbang", "message box", "print"]
        );
        assert_eq!(f.canvases[0].items[2].width, Some(12));
        assert_eq!(f.canvases[0].declares.len(), 1);
    }
    for m in MODES {
        let (p, _) = load("declare", t, m).expect("loads");
        assert_eq!(
            ends(&p),
            vec![
                e("loadbang", OutletIdx::new(0), "msg", 0),
                e("msg", OutletIdx::new(0), "print", 0)
            ],
            "{:?}",
            m
        );
    }
}

/// `#X f` after a `#X restore` is the width of the sub-patch's box; the boxes after it keep their indices.
#[test]
fn width_after_a_restore() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#N canvas 0 0 200 200 s 0;\n\
             #X obj 10 10 inlet;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n#X restore 10 40 pd s;\n\
             #X f 20;\n#X obj 10 80 print x;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for f in [PdFile::parse("t.pd", t), PdFile::parse_hvcc("t.pd", t)] {
        assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
        assert_eq!(items(&f, 0), vec!["loadbang", "pd s", "print"]);
        assert_eq!(f.canvases[0].items[1].width, Some(20));
        assert_eq!(items(&f, 1), vec!["inlet", "outlet"]);
    }
    for m in MODES {
        let (p, _) = load("fsub", t, m).expect("loads");
        assert_eq!(
            ends(&p),
            vec![e("loadbang", OutletIdx::new(0), "print", 0)],
            "{:?}",
            m
        );
    }
}

/// A graph with an array, its `#X coords` and its axis labels: in Pd's reading `#X xlabel` / `#X ylabel` are a
/// graph's records with no box (src/g_graph.c:1177, 1181), so the boxes after the graph keep Pd's indices and the pd
/// modes load the patch; hvcc does not read them (an `unknown-record`, and in hvcc mode a placeholder node whose
/// refusal names it).
#[test]
fn a_graph_with_array_coords_and_labels() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#N canvas 0 0 450 250 (subpatch) 0;\n\
             #X array pbi_arr 10 float 0;\n#X coords 0 1 10 -1 200 140 1 0 0;\n#X xlabel -1.1 0 10;\n\
             #X ylabel -0.5 -1 1;\n#X restore 100 100 graph;\n#X msg 10 40 7;\n#X obj 10 80 print x;\n\
             #X connect 0 0 2 0;\n#X connect 2 0 3 0;\n";
    let f = PdFile::parse("t.pd", t);
    assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
    assert_eq!(
        items(&f, 0),
        vec!["loadbang", "graph", "message box", "print"]
    );
    assert!(f.canvases[1].items.is_empty());
    assert_eq!(f.canvases[1].arrays.len(), 1);
    let h = PdFile::parse_hvcc("t.pd", t);
    let unknown: Vec<usize> = h
        .diags
        .iter()
        .filter(|d| d.id == Some("unknown-record"))
        .map(|d| d.pos().unwrap().line as usize)
        .collect();
    assert_eq!(unknown, vec![6, 7]);
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, _) = load("graph", t, m).expect("loads");
        assert!(
            p.nodes.iter().all(|n| !n.name.ends_with("label")),
            "{:?}",
            m
        );
        assert_eq!(
            ends(&p),
            vec![
                e("loadbang", OutletIdx::new(0), "msg", 0),
                e("msg", OutletIdx::new(0), "print", 0)
            ],
            "{:?}",
            m
        );
        assert_eq!(p.arrays.len(), 1);
    }
    let (p, _) = load("graph", t, CompatMode::Hvcc).expect("hvcc mode keeps its reading");
    assert!(p.nodes.iter().any(|n| n.name == "xlabel"));
}

/// A scalar with its template (`#N struct`, which Pd saves before the root canvas): in Pd's reading the template is
/// read and ignored and the scalar is a box with no inlet or outlet (object 1 here) that the lowering drops as a
/// comment; hvcc mode refuses `#N struct` as it always did.
#[test]
fn a_scalar_with_its_struct() {
    let t = "#N struct pbi_s float x float y;\n#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n\
             #X scalar pbi_s 50 50 \\;;\n#X msg 10 40 7;\n#X obj 10 80 print x;\n#X connect 0 0 2 0;\n\
             #X connect 2 0 3 0;\n";
    let f = PdFile::parse("t.pd", t);
    assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
    assert_eq!(f.records[0].canvas, None);
    assert_eq!(
        items(&f, 0),
        vec!["loadbang", "scalar", "message box", "print"]
    );
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, _) = load("scalar", t, m).expect("loads");
        let names: Vec<&str> = p.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["loadbang", "text", "msg", "print"], "{:?}", m);
        assert_eq!(
            ends(&p),
            vec![
                e("loadbang", OutletIdx::new(0), "msg", 0),
                e("msg", OutletIdx::new(0), "print", 0)
            ]
        );
    }
    match load("scalar", t, CompatMode::Hvcc) {
        Err(LoadError::Parse(pe)) => {
            assert_eq!(pe.record, 1);
            assert!(
                pe.reason.contains("unsupported #N chunk `struct`"),
                "{}",
                pe
            );
        }
        r => panic!("{:?}", r.map(|(p, _)| p.nodes)),
    }
    // a template and a scalar inside a sub-patch: the flattening still applies
    let sub = "#N struct pbi_s float x float y;\n#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n\
               #N canvas 0 0 200 200 s 0;\n#X obj 10 10 inlet;\n#X scalar pbi_s 5 5 \\;;\n#X obj 10 40 print in;\n\
               #X connect 0 0 2 0;\n#X restore 10 40 pd s;\n#X connect 0 0 1 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, _) = load("scalarsub", sub, m).expect("loads");
        assert!(!p.nesting.is_empty(), "flattened");
        assert_eq!(
            ends(&p),
            vec![e("loadbang", OutletIdx::new(0), "print", 0)],
            "{:?}",
            m
        );
    }
}

/// A list box: a box in Pd's reading (`canvas_listbox`, src/g_canvas.c:2124); hvcc does not read it.
#[test]
fn a_listbox_in_each_mode() {
    let t =
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#X listbox 10 40 5 0 0 0 - - - 0;\n\
             #X msg 10 70 7;\n#X obj 10 100 print x;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n";
    let f = PdFile::parse("t.pd", t);
    assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
    assert_eq!(
        items(&f, 0),
        vec!["loadbang", "listbox", "message box", "print"]
    );
    let h = PdFile::parse_hvcc("t.pd", t);
    assert_eq!(items(&h, 0), vec!["loadbang", "message box", "print"]);
    for m in MODES {
        // the lowering numbers the list box in every mode (in hvcc mode as a placeholder hvcc refuses)
        let (p, _) = load("listbox", t, m).expect("loads");
        assert_eq!(
            ends(&p),
            vec![
                e("loadbang", OutletIdx::new(0), "msg", 0),
                e("msg", OutletIdx::new(0), "print", 0)
            ],
            "{:?}",
            m
        );
    }
}

/// Sub-patches two deep, each canvas numbered on its own, with the records that take no index in each.
#[test]
fn nested_sub_patches() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#N canvas 0 0 200 200 a 0;\n\
             #X declare -path pbi_lib;\n#X obj 10 10 inlet;\n#N canvas 0 0 200 200 b 0;\n#X obj 10 10 inlet;\n\
             #X text 50 50 a comment;\n#X obj 10 40 outlet;\n#X connect 0 0 2 0;\n#X restore 10 40 pd b;\n\
             #X f 9;\n#X obj 10 70 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 40 pd a;\n\
             #X obj 10 80 print x;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for f in [PdFile::parse("t.pd", t), PdFile::parse_hvcc("t.pd", t)] {
        assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
        assert_eq!(items(&f, 0), vec!["loadbang", "pd a", "print"]);
        assert_eq!(items(&f, 1), vec!["inlet", "pd b", "outlet"]);
        assert_eq!(items(&f, 2), vec!["inlet", "comment", "outlet"]);
        assert_eq!(f.canvases[1].items[1].width, Some(9));
    }
    for m in MODES {
        let (p, _) = load("nested", t, m).expect("loads");
        assert_eq!(
            ends(&p),
            vec![e("loadbang", OutletIdx::new(0), "print", 0)],
            "{:?}",
            m
        );
    }
}

/// The `unknown-record` diagnostics of `f`: (severity, line).
fn unknown_records(f: &PdFile) -> Vec<(Severity, u32)> {
    f.diags
        .iter()
        .filter(|d| d.id == Some("unknown-record"))
        .map(|d| (d.severity, d.pos().unwrap().line))
        .collect()
}

/// An `#X` selector Pd's canvas has no method for: Pd posts "canvas: no method for 'bogus'", makes no box and loads
/// the patch (src/m_class.c:300; the suite's `tests/cases/xrecord.mk` rows). The pd modes load it with an
/// `unknown-record` warning at the record, the record taking no index, so the connect is Pd's; hvcc mode keeps its
/// placeholder node (hvcc: "Don't know how to parse line"), whose refusal names it.
#[test]
fn an_unknown_record_is_a_warning_and_takes_no_index() {
    let t =
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#X bogus 1 2;\n#X obj 10 80 print x;\n\
             #X connect 0 0 1 0;\n";
    let f = PdFile::parse("t.pd", t);
    assert_eq!(unknown_records(&f), vec![(Severity::Warning, 3)]);
    assert_eq!(f.errors().count(), 0, "{:?}", f.diags);
    assert_eq!(items(&f, 0), vec!["loadbang", "print"]);
    let h = PdFile::parse_hvcc("t.pd", t);
    assert_eq!(unknown_records(&h), vec![(Severity::Error, 3)]);
    assert_eq!(items(&h, 0), vec!["loadbang", "print"]);
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, info) = load("bogus", t, m).expect("loads");
        assert_eq!(
            ends(&p),
            vec![e("loadbang", OutletIdx::new(0), "print", 0)],
            "{:?}",
            m
        );
        assert_eq!(info.warnings.len(), 1, "{:?}", info.warnings);
        assert_eq!(info.warnings[0].name, crate::diag::UNKNOWN_RECORD);
        let w = info.warnings[0].line();
        assert!(w.starts_with("pdlang: warning: "), "{}", w);
        assert!(
            w.contains("pbi_bogus.pd:3:1: `#X bogus` is ignored"),
            "{}",
            w
        );
        assert!(
            w.contains("(Pd: \"canvas: no method for 'bogus'\", no box)"),
            "{}",
            w
        );
    }
    let (p, info) = load("bogus", t, CompatMode::Hvcc).expect("hvcc mode keeps its placeholder");
    assert_eq!(p.nodes[1].name, "bogus");
    assert!(info.warnings.is_empty(), "{:?}", info.warnings);
}

/// The same inside a sub-patch, before a `t b b` fan-out the sub-patch's connects name by index, and after the
/// root's connects: each record a warning in parse order, no index, every connection Pd's.
#[test]
fn an_unknown_record_in_a_sub_patch_takes_no_index() {
    let t = "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#N canvas 0 0 450 300 sub 0;\n\
             #X obj 10 10 inlet;\n#X bogus;\n#X obj 10 40 t b b;\n#X obj 10 80 print a;\n#X obj 90 80 print b;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X restore 10 40 pd sub;\n\
             #X connect 0 0 1 0;\n#X frobnicate 7;\n";
    let f = PdFile::parse("t.pd", t);
    assert_eq!(
        unknown_records(&f),
        vec![(Severity::Warning, 5), (Severity::Warning, 14)]
    );
    assert_eq!(items(&f, 1), vec!["inlet", "t", "print", "print"]);
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, info) = load("bogsub", t, m).expect("loads");
        let ends = ends(&p);
        assert!(
            ends.contains(&e("t", OutletIdx::new(0), "print", 0)),
            "{:?}",
            ends
        );
        assert!(
            ends.contains(&e("t", OutletIdx::new(1), "print", 0)),
            "{:?}",
            ends
        );
        assert_eq!(info.warnings.len(), 2, "{:?}", info.warnings);
        assert!(info.warnings[0].contains(":5:1: `#X bogus` is ignored"));
        assert!(info.warnings[1].contains(":14:1: `#X frobnicate` is ignored"));
    }
}

/// A canvas method that is no record of a saved file stays refused in the pd modes, the reason saying what Pd would
/// do: a box-making editor command (`#X bng`: Pd would make a box, so the indices would not be pdlang's) or another
/// command Pd runs as it reads the file (`#X pop`).
#[test]
fn a_canvas_command_record_is_refused() {
    for (sel, says) in [("bng", "makes a box here"), ("pop", "runs as it reads")] {
        let t = format!(
            "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#X {} 1 2;\n#X obj 10 80 print x;\n\
             #X connect 0 0 1 0;\n",
            sel
        );
        let f = PdFile::parse("t.pd", &t);
        assert_eq!(unknown_records(&f), vec![(Severity::Error, 3)]);
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            match load(&format!("cmd_{}", sel), &t, m) {
                Err(LoadError::Parse(pe)) => {
                    assert_eq!(pe.record, 3);
                    assert!(pe.reason.contains(&format!("`#X {}`", sel)), "{}", pe);
                    assert!(pe.reason.contains(says), "{}", pe);
                }
                r => panic!("{:?}", r.map(|(p, _)| p.nodes)),
            }
        }
    }
}

/// The lowering's node places follow the same rule: past a graph's labels and a scalar, a box's place is its
/// ordinal in Pd's reading.
#[test]
fn places_follow_the_rule() {
    let t = "#N struct pbi_s float x;\n#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n\
             #N canvas 0 0 450 250 (subpatch) 0;\n#X array pbi_arr 10 float 0;\n#X coords 0 1 10 -1 200 140 1 0 0;\n\
             #X xlabel -1.1 0 10;\n#X ylabel -0.5 -1 1;\n#X restore 100 100 graph;\n#X scalar pbi_s 5 \\;;\n\
             #N canvas 0 0 200 200 s 0;\n#X obj 10 10 inlet;\n#X obj 10 40 print in;\n#X connect 0 0 1 0;\n\
             #X restore 10 40 pd s;\n#X connect 0 0 3 0;\n";
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        let (p, i) = load("places", t, m).expect("loads");
        let print = p.nodes.iter().find(|n| n.name == "print").expect("print");
        let pl = i.places.get(&print.index.untyped()).expect("placed");
        assert_eq!((pl.ordinal, pl.class.as_str()), (1, "print"), "{:?}", m);
        assert_eq!(pl.canvas_path, vec!["pd s".to_string()]);
        let lb = p.nodes.iter().find(|n| n.name == "loadbang").unwrap();
        assert_eq!(
            i.places.get(&lb.index.untyped()).map(|pl| pl.ordinal),
            Some(0)
        );
    }
}

/// The files of this repository whose invalid connections are in the file itself, not in the count: the deliberate
/// bad-connection probes (`badconn`), and a hand-written probe that connects its last box as box 8 of 8
/// (Pd drops both connections: "connection failed"). Neither holds a record the readings number differently.
const EXPECT_INVALID: &str = "badconn:pdpipe/probes/p1_bang_2slot.pd";

/// One corpus's counts for [`boxindex_corpus`].
#[derive(Default)]
struct Counts {
    files: usize,
    unreadable: usize,
    connections: usize,
    /// `#X connect` endpoints past their canvas's box count.
    past_end: usize,
    /// Endpoints on a box with no inlet or outlet (a comment, a scalar).
    on_inert: usize,
    /// Files with an `#X` record Pd's reading does not know (their connects are not checked).
    unknown: Vec<String>,
    /// (file, what) for each invalid endpoint.
    bad: Vec<(String, String)>,
}

fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(d) else {
        return;
    };
    let mut v: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "pd") {
            out.push(p);
        }
    }
}

/// The corpus check of the box-index rule (`docs/DESIGN-parser.md` "Box indices", Validation): for every `.pd` file
/// under each directory of `PDLANG_BOXINDEX_DIRS` (`:`-separated, each `NAME=DIR` or `DIR`), read as Pd reads it
/// ([`PdFile::parse`]), every `#X connect` endpoint must name a box of its canvas that has inlets / outlets: one past
/// the canvas's box count or on a comment / scalar is invalid. A file whose path holds a part of
/// `PDLANG_BOXINDEX_EXPECT` (`:`-separated; default [`EXPECT_INVALID`]) may hold invalid ones (listed apart); any
/// other fails the test. The report goes to stdout and to
/// `PDLANG_BOXINDEX_REPORT` when set.
/// `ci/container.sh run env PDLANG_BOXINDEX_DIRS=... cargo test -p pdlang-front --lib -- --ignored boxindex_corpus --nocapture`
#[test]
#[ignore]
fn boxindex_corpus() {
    let dirs = std::env::var("PDLANG_BOXINDEX_DIRS").expect("PDLANG_BOXINDEX_DIRS");
    let expect: Vec<String> = std::env::var("PDLANG_BOXINDEX_EXPECT")
        .unwrap_or_else(|_| EXPECT_INVALID.to_string())
        .split(':')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let mut lines: Vec<String> = Vec::new();
    let mut unexpected: Vec<String> = Vec::new();
    let mut expected: Vec<String> = Vec::new();
    for spec in dirs.split(':').filter(|s| !s.is_empty()) {
        let (name, d) = spec.split_once('=').unwrap_or((spec, spec));
        let mut paths = Vec::new();
        walk(std::path::Path::new(d), &mut paths);
        let mut c = Counts::default();
        for p in &paths {
            let label = p.display().to_string();
            let Ok(bytes) = std::fs::read(p) else {
                c.unreadable += 1;
                continue;
            };
            c.files += 1;
            let text = String::from_utf8_lossy(&bytes);
            let f = PdFile::parse(&label, &text);
            if f.diags.iter().any(|d| d.id == Some("unknown-record")) {
                c.unknown.push(label.clone());
                continue;
            }
            for cv in &f.canvases {
                let n = cv.items.len();
                for k in &cv.connects {
                    c.connections += 1;
                    for (what, v) in [("source", k.src), ("destination", k.dst)] {
                        let why = match cv.items.get(v).map(|it| &it.kind) {
                            None => {
                                c.past_end += 1;
                                format!("{} {} past the canvas's {} box(es)", what, v, n)
                            }
                            Some(ItemKind::Text { .. }) | Some(ItemKind::Scalar { .. }) => {
                                c.on_inert += 1;
                                format!("{} {} is a {}", what, v, item_text(&f, &cv.items[v]))
                            }
                            Some(_) => continue,
                        };
                        let at = format!("{}:{}: {}", label, k.pos.line, why);
                        if expect.iter().any(|x| label.contains(x.as_str())) {
                            expected.push(at.clone());
                        } else {
                            unexpected.push(at.clone());
                        }
                        c.bad.push((label.clone(), why));
                    }
                }
            }
        }
        lines.push(format!(
            "{}: dir={} files={} unreadable={} connections={} invalid-endpoints={} (past-end={} on-comment-or-scalar={}) \
             files-with-invalid={} files-with-unknown-records={}",
            name,
            d,
            c.files,
            c.unreadable,
            c.connections,
            c.past_end + c.on_inert,
            c.past_end,
            c.on_inert,
            {
                let mut v: Vec<&String> = c.bad.iter().map(|(f, _)| f).collect();
                v.dedup();
                v.len()
            },
            c.unknown.len()
        ));
        for u in &c.unknown {
            lines.push(format!("  unknown-record file: {}", u));
        }
    }
    lines.push(format!(
        "expected invalid endpoints (deliberate probes, PDLANG_BOXINDEX_EXPECT={:?}): {}",
        expect,
        expected.len()
    ));
    lines.extend(expected.iter().map(|s| format!("  expected: {}", s)));
    lines.push(format!(
        "unexpected invalid endpoints: {}",
        unexpected.len()
    ));
    lines.extend(unexpected.iter().map(|s| format!("  UNEXPECTED: {}", s)));
    let report = lines.join("\n") + "\n";
    print!("{}", report);
    if let Ok(out) = std::env::var("PDLANG_BOXINDEX_REPORT") {
        std::fs::write(out, &report).expect("write the report");
    }
    assert!(
        unexpected.is_empty(),
        "{} unexpected invalid endpoint(s)",
        unexpected.len()
    );
}
