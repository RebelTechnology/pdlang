//! The pd modes' load-time loadbang order (`hvinit::pd_init_order`, Pd's `canvas_loadbang` walk, src/g_canvas.c
//! 1137-1180 at f009fd8d): on hand-built canvas trees, on patches the front end loads from abstraction files, on
//! the static schedule and on the run-time queue; hvcc mode keeps hvcc's depth rule.
use super::{
    init_priority, is_hv_init_recv, order_init, pd_canvas_ranks, pd_init_order, recv_bound, InitRx,
};
use crate::control::*;
use crate::pdparse::{CompatMode, PdCanvas, SUB_BASE};
use pdlang_front::ids::NodeId;
use std::collections::BTreeMap;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn tree(c: &[(usize, usize, usize, bool)]) -> BTreeMap<usize, PdCanvas> {
    c.iter()
        .map(|&(id, parent, ordinal, abstraction)| {
            (
                id,
                PdCanvas {
                    parent,
                    ordinal,
                    abstraction,
                },
            )
        })
        .collect()
}

/// The canvas ids in walk order.
fn walk(t: &BTreeMap<usize, PdCanvas>) -> Vec<usize> {
    let r = pd_canvas_ranks(t);
    let mut v: Vec<usize> = r.keys().copied().collect();
    v.sort_by_key(|c| r[c]);
    v
}

/// The jp348 shape: root [print], [jp_outer 7] (canvas 1, two jp_inner: 2, 3), [osc~], [jp_outer 8] (4; 5, 6),
/// [pd sub] (7). Pd: inner, inner, outer7, inner, inner, outer8, sub, root.
fn jp348() -> BTreeMap<usize, PdCanvas> {
    tree(&[
        (1, 0, 4, true),
        (2, 1, 4, true),
        (3, 1, 6, true),
        (4, 0, 6, true),
        (5, 4, 4, true),
        (6, 4, 6, true),
        (7, 0, 7, false),
    ])
}

#[test]
fn jp348_walk_is_pds() {
    assert_eq!(walk(&jp348()), vec![2, 3, 1, 5, 6, 4, 7, 0]);
    // one loadbang per canvas, at its box 0; given in node-index order
    let lbs: Vec<NodeId> = (0..8).map(|c| NodeId::in_canvas(c, 0)).collect();
    let want: Vec<NodeId> = [2, 3, 1, 5, 6, 4, 7, 0]
        .iter()
        .map(|c| NodeId::in_canvas(*c, 0))
        .collect();
    assert_eq!(pd_init_order(&jp348(), &lbs, |_| None), want);
}

/// An abstraction inside a sub-patch fires before a deeper sub-patch's loadbangs; a sub-patch inside an abstraction
/// fires with its instance; the canvas's own boxes last, in box order.
#[test]
fn nesting_both_ways() {
    // root: [pd outer] (1) holding [pd deep] (2) then an abstraction (3)
    let t = tree(&[(1, 0, 2, false), (2, 1, 2, false), (3, 1, 3, true)]);
    assert_eq!(walk(&t), vec![3, 2, 1, 0]);
    // root: [pd rs] (1) then an abstraction (2) holding [pd binner] (3)
    let t = tree(&[(1, 0, 2, false), (2, 0, 3, true), (3, 2, 2, false)]);
    assert_eq!(walk(&t), vec![3, 2, 1, 0]);
    // an abstraction holding a sub-patch holding an abstraction: the inner instance, the sub-patch, the instance
    let t = tree(&[(1, 0, 0, true), (2, 1, 5, false), (3, 2, 0, true)]);
    assert_eq!(walk(&t), vec![3, 2, 1, 0]);
    // the boxes of one canvas in box order, whatever order `idx` gives them in; a canvas the tree lacks is the root
    let t = tree(&[(1, 0, 9, false)]);
    let order = pd_init_order(
        &t,
        &[
            NodeId::new(7),
            NodeId::new(3),
            NodeId::in_canvas(1, 1),
            NodeId::in_canvas(5, 2),
        ],
        |_| None,
    );
    assert_eq!(
        order,
        vec![
            NodeId::in_canvas(1, 1),
            NodeId::new(3),
            NodeId::new(7),
            NodeId::in_canvas(5, 2)
        ]
    );
    // a loadbang a library expansion made inside an object fires before every loadbang of the patch, in its
    // object's place
    let origin = |i: NodeId| match i.index() {
        90 => Some(NodeId::new(4)),
        91 => Some(NodeId::new(2)),
        _ => None,
    };
    let order = pd_init_order(
        &t,
        &[
            NodeId::in_canvas(1, 1),
            NodeId::new(90),
            NodeId::new(3),
            NodeId::new(91),
        ],
        origin,
    );
    assert_eq!(
        order,
        vec![
            NodeId::new(91),
            NodeId::new(90),
            NodeId::in_canvas(1, 1),
            NodeId::new(3)
        ]
    );
}

/// hvcc's rule (descending `depth * 1000 - instance`) is untouched: the jp348 receivers in parse order, the inner
/// ones deepest, fire depth first.
#[test]
fn hvcc_rule_kept() {
    // (idx, rdepth) in parse order: root 0 (depth 2), outer7 1 (3), inner 2, 3 (4), outer8 4 (3), inner 5, 6 (4),
    // sub 7 (3)
    let d = [2u32, 3, 4, 4, 3, 4, 4, 3];
    let rx: Vec<InitRx<usize>> = d
        .iter()
        .enumerate()
        .map(|(i, &rdepth)| InitRx {
            idx: NodeId::new(i),
            explicit: None,
            rdepth,
            serial: i,
        })
        .collect();
    assert_eq!(
        order_init(&rx, 10),
        Ok(vec![
            NodeId::new(2),
            NodeId::new(3),
            NodeId::new(5),
            NodeId::new(6),
            NodeId::new(1),
            NodeId::new(4),
            NodeId::new(7),
            NodeId::new(0)
        ])
    );
}

fn absdir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("lborder_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

fn load(dir: &std::path::Path, root: &str, mode: CompatMode) -> Patch {
    let path = dir.join(root);
    let text = std::fs::read_to_string(&path).unwrap();
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(path.to_str().unwrap(), &text, mode).expect("loads");
    p.compat = mode;
    p
}

const INNER: &str =
    "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 print inner;\n\
                     #X connect 0 0 1 0;\n";
const OUTER: &str =
    "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 print outer\\$1;\n\
                     #X obj 200 20 print;\n#X obj 200 50 lbt_inner;\n#X obj 200 110 lbt_inner;\n\
                     #X connect 0 0 1 0;\n";
const ROOT: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 print root;\n\
                    #X obj 200 20 print;\n#X obj 200 50 lbt_outer 7;\n#X obj 200 80 osc~ 440;\n\
                    #X obj 200 110 lbt_outer 8;\n#N canvas 0 0 450 300 sub 0;\n#X obj 20 20 loadbang;\n\
                    #X obj 20 50 print sub;\n#X connect 0 0 1 0;\n#X restore 400 20 pd sub;\n\
                    #X connect 0 0 1 0;\n";

fn files() -> [(&'static str, &'static str); 3] {
    [
        ("lbt_inner.pd", INNER),
        ("lbt_outer.pd", OUTER),
        ("lbt_root.pd", ROOT),
    ]
}

/// The labels of the static schedule's loadbang-instant prints, in order.
fn static_prints(p: &Patch) -> Vec<String> {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

/// The labels the run-time queue prints in its first `ms` (48 kHz, 64 samples), in order.
fn queue_prints(p: &Patch) -> Vec<String> {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
        .run(48000.0, 64)
        .into_iter()
        .map(|(_, label, _)| label)
        .collect()
}

/// The front end's canvas tree tells instances from sub-patches, and the static schedule fires the jp348 shape in
/// Pd's order in both pd modes; hvcc mode has the same tree and keeps hvcc's order.
#[test]
fn jp348_loaded_static_schedule() {
    let dir = absdir("static", &files());
    for mode in PD_MODES {
        let p = load(&dir, "lbt_root.pd", mode);
        let abs: Vec<bool> = p.pd_canvases.values().map(|c| c.abstraction).collect();
        assert_eq!(
            abs,
            vec![true, true, true, true, true, true, false],
            "{:?}",
            mode
        );
        assert_eq!(walk(&p.pd_canvases), vec![2, 3, 1, 5, 6, 4, 7, 0]);
        assert_eq!(
            static_prints(&p),
            vec!["inner", "inner", "outer7", "inner", "inner", "outer8", "sub", "root"],
            "{:?}",
            mode
        );
    }
    let p = load(&dir, "lbt_root.pd", CompatMode::Hvcc);
    assert_eq!(walk(&p.pd_canvases), vec![2, 3, 1, 5, 6, 4, 7, 0]);
    assert_eq!(
        static_prints(&p),
        vec!["inner", "inner", "inner", "inner", "outer7", "outer8", "sub", "root"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The run-time queue takes the same order: a `metro` the root's loadbang starts puts the jp348 shape on the queue.
#[test]
fn jp348_loaded_queue() {
    let root = ROOT.replace("#X obj 200 80 osc~ 440;\n", "#X obj 200 80 metro 10000;\n")
        + "#X connect 0 0 4 0;\n";
    let mut f = files();
    f[2].1 = &root;
    let dir = absdir("queue", &f);
    for mode in PD_MODES {
        let p = load(&dir, "lbt_root.pd", mode);
        assert_eq!(
            queue_prints(&p),
            vec!["inner", "inner", "outer7", "inner", "inner", "outer8", "sub", "root"],
            "{:?}",
            mode
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A census, opt-in (`--ignored`; the gates skip it): for each `<mode> <patch.pd>` line of the file
/// `$PDLANG_LBORDER_ROWS`, the patch's init receivers (its loadbangs and GUI init loadbangs, after `desugar_gui`) in
/// the order hvcc's rule gives them (`order_init` on the nesting depth and file serial, as both schedules ordered
/// them in every mode before Pd's walk) and in Pd's walk (`pd_init_order`), one line each to `$PDLANG_LBORDER_OUT`:
/// `<mode> <patch> same|differs|...`, then the two orders. A loadbang is named by the label of the `print` it feeds
/// directly, else by its canvas and box. A library expansion's loadbang (made inside `ControlPlan::build`) is not
/// listed: it fires first under both rules.
#[test]
#[ignore]
fn lborder_census() {
    let rows = std::env::var("PDLANG_LBORDER_ROWS").expect("PDLANG_LBORDER_ROWS");
    let outp = std::env::var("PDLANG_LBORDER_OUT").expect("PDLANG_LBORDER_OUT");
    let mut out = String::new();
    for line in std::fs::read_to_string(rows).unwrap().lines() {
        let mut w = line.split_whitespace();
        let (Some(m), Some(path)) = (w.next(), w.next()) else {
            continue;
        };
        let mode = match m {
            "libpd" => CompatMode::Libpd,
            "pdlang" => CompatMode::Pdlang,
            _ => CompatMode::Hvcc,
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            out.push_str(&format!("{} {} unreadable\n", m, path));
            continue;
        };
        let Ok((mut p, _)) = crate::pdtree::load_patch_file_mode(path, &text, mode) else {
            out.push_str(&format!("{} {} load-error\n", m, path));
            continue;
        };
        p.compat = mode;
        let d = desugar_gui(&p);
        let lbs: Vec<&Node> = d
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Object && n.name == "loadbang")
            .collect();
        let name = |i: usize| {
            let to_print = d
                .edges
                .iter()
                .filter(|e| e.src_node == NodeId::new(i))
                .filter_map(|e| d.node(e.dst_node))
                .find(|n| n.name == "print");
            match to_print {
                Some(n) => format!("print:{}", n.body.first().cloned().unwrap_or_default()),
                None => format!("c{}#{}", i / SUB_BASE, i % SUB_BASE),
            }
        };
        let names = |v: &[NodeId]| {
            v.iter()
                .map(|i| name(i.index()))
                .collect::<Vec<_>>()
                .join(",")
        };
        let rx: Vec<InitRx<usize>> = lbs
            .iter()
            .map(|n| {
                let (dep, s) = d
                    .nesting
                    .get(&n.index)
                    .cloned()
                    .unwrap_or((1, n.index.index()));
                InitRx {
                    idx: n.index,
                    explicit: init_priority(n).ok().flatten(),
                    rdepth: if is_hv_init_recv(n) { dep } else { dep + 1 },
                    serial: s,
                }
            })
            .collect();
        let bound = recv_bound(&d).max(lbs.len());
        let idx: Vec<NodeId> = lbs.iter().map(|n| n.index).collect();
        let pd = pd_init_order(&d.pd_canvases, &idx, |_| None);
        match order_init(&rx, bound) {
            Ok(hv) => out.push_str(&format!(
                "{} {} {} hvcc-rule=[{}] pd-walk=[{}]\n",
                m,
                path,
                if hv == pd { "same" } else { "differs" },
                names(&hv),
                names(&pd)
            )),
            Err((_, why)) => out.push_str(&format!(
                "{} {} hvcc-rule-refused ({}) pd-walk=[{}]\n",
                m,
                path,
                why.split(':').next().unwrap_or(""),
                names(&pd)
            )),
        }
    }
    std::fs::write(outp, out).unwrap();
}
