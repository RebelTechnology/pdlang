use super::*;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

/// The patch `root` loads in libpd mode, with the abstraction `pssu_ab.pd` = `abs` beside it.
fn load(tag: &str, root: &str, abs: &str) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("ctl_savestate_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pssu_ab.pd"), abs).unwrap();
    let p = dir.join("root.pd");
    std::fs::write(&p, root).unwrap();
    let r =
        pdlang_front::pdtree::load_patch_file_mode(p.to_str().unwrap(), root, CompatMode::Libpd);
    let _ = std::fs::remove_dir_all(&dir);
    r.expect("loads").0
}

/// The body of the message box the replay node `r` feeds.
fn replayed(p: &Patch, r: usize) -> String {
    let e = p
        .edges
        .iter()
        .find(|e| e.src_node == NodeId::from_untyped(r))
        .expect("replay edge");
    p.node(e.dst_node).expect("msg").body.join(" ")
}

/// Each record goes to every `savestate` of the instance (the one in its sub-patch at the sub-patch's place) before
/// the next record; the bang outlet's connection goes, and a fed inlet becomes the posts' route.
#[test]
fn savestate_replays_each_record_to_every_box_in_canvas_order() {
    let abs = "#N canvas 0 0 450 300 10;\n#X obj 20 20 savestate;\n#X obj 20 50 print S0;\n\
               #N canvas 0 0 300 200 inner 0;\n#X obj 20 20 savestate;\n#X obj 20 50 print S1;\n\
               #X connect 0 0 1 0;\n#X restore 120 20 pd inner;\n#X obj 220 20 savestate;\n\
               #X obj 220 50 print S2;\n#X obj 220 80 print B;\n#X msg 300 20 1;\n#X connect 0 0 1 0;\n\
               #X connect 3 0 4 0;\n#X connect 3 1 5 0;\n#X connect 6 0 3 0;\n";
    let root = "#N canvas 0 0 450 300 10;\n#X obj 10 10 pssu_ab;\n#A saved 1;\n#A saved foo 2;\n";
    let p = load("walk", root, abs);
    let ((out, replays), w) = crate::control::warn::collect(|| lower_pd_savestate(&p));
    assert!(!out.nodes.iter().any(is_savestate));
    let got: Vec<String> = replays.iter().map(|r| replayed(&out, *r)).collect();
    assert_eq!(
        got,
        [
            "list 1",
            "list 1",
            "list 1",
            "list foo 2",
            "list foo 2",
            "list foo 2"
        ]
    );
    // the replays are numbered in the instance's canvas, in Pd's order
    let c = replays[0] / SUB_BASE;
    assert!(replays
        .windows(2)
        .all(|r| r[0] < r[1] && r[1] / SUB_BASE == c));
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].name, NEVER_FIRES);
    let route = out
        .nodes
        .iter()
        .find(|n| n.name == "route")
        .expect("the inlet's route");
    assert!(out
        .edges
        .iter()
        .any(|e| e.dst_node == route.index && e.dst_inlet == InletIdx::new(0)));
    assert!(out
        .nodes
        .iter()
        .any(|n| n.name == "msg" && n.body.join(" ") == SAVESTATE_IGNORED));
}

#[test]
fn savestate_records_split_at_each_record_end() {
    let n = Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: "savestate".to_string(),
        args: Vec::new(),
        body: ["1", "2", ";", ";", "foo", "4", ";"]
            .map(String::from)
            .to_vec(),
    };
    assert_eq!(
        records(&n),
        vec![
            vec!["1".to_string(), "2".to_string()],
            Vec::new(),
            vec!["foo".to_string(), "4".to_string()],
        ]
    );
}
