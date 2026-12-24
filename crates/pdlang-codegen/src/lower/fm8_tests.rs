use super::*;
use pdlang_front::ids::NodeId;

fn load(rel: &str) -> Patch {
    load_in("crates/pdlang-codegen/testdata/fm8", rel)
}

/// The probe `rel` in `dir` (relative to the repository root), loaded in hvcc mode.
fn load_in(dir: &str, rel: &str) -> Patch {
    let path = format!(
        "{}/{}/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        dir,
        rel
    );
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads"),
    )
}

#[test]
fn delread_signal_edge_dropped() {
    for (rel, n) in [
        ("probes/p72a_line_into_delread.pd", 1usize),
        ("probes/p72b_line_ramp_two_delreads.pd", 2),
        ("probes/p72c_sub_line_into_delread.pd", 1),
    ] {
        let p = load(rel);
        let plan = DelayPlan::build(&p).unwrap_or_else(|e| panic!("{}: {}", rel, e));
        assert_eq!(plan.readers.len(), n, "{}", rel);
        let e = p
            .edges
            .iter()
            .find(|e| {
                p.node(e.dst_node)
                    .map(|d| d.name == "delread~")
                    .unwrap_or(false)
            })
            .expect("an edge into delread~");
        assert!(delread_dropped_signal_edge(&p, e), "{}", rel);
    }
    // p72b's delays are the creation arguments, whatever the line~ carries
    let p = load("probes/p72b_line_ramp_two_delreads.pd");
    let plan = DelayPlan::build(&p).expect("plans");
    let mut ms: Vec<f32> = plan.readers.iter().map(|r| r.rms).collect();
    ms.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    assert_eq!(ms, vec![2.0, 3.0]);
}

#[test]
fn delread_other_edges_keep_refusal() {
    // a control message into delread~ (the re-seek path): the run-time queue drives the reader
    // (the compliance suite's hvcc-mode row cases/hvdelt.mk)
    let p = load_in(
        "tests/patches/hvdelt",
        "hvdt_e72a_ctl_float_into_delread.pd",
    );
    let plan = DelayPlan::build(&p).expect("e72a: a queue-driven reader");
    assert!(plan.readers.iter().all(|r| r.hv_queued));
    // a signal -> control object's outlet (snapshot~: a control outlet) into delread~: not dropped
    let pd = "#N canvas 0 0 400 300 10;\n#X obj 10 10 sig~ 1;\n#X obj 10 40 delwrite~ q 100;\n\
                  #X obj 100 10 snapshot~;\n#X obj 100 70 delread~ q 10;\n#X obj 100 100 dac~;\n\
                  #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let p = pdparse::parse_patch_hvcc(pd).expect("parses");
    let e = p
        .edges
        .iter()
        .find(|e| e.dst_node == NodeId::new(3))
        .expect("edge into delread~");
    assert!(!delread_dropped_signal_edge(&p, e));
    // a control message into the reader: the run-time queue drives it
    assert!(DelayPlan::build(&p).expect("plans").readers[0].hv_queued);
    assert!(pdlang_control::control::is_signal_only_outlet_class(
        "line~"
    ));
    assert!(!pdlang_control::control::is_signal_only_outlet_class(
        "env~"
    ));
    assert!(!pdlang_control::control::is_signal_only_outlet_class(
        "threshold~"
    ));
}
