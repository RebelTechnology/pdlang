//! libpd / pdlang mode: a `snapshot~` on the run-time queue reading a `clip~` whose bound a message sets.

use super::*;
use crate::pdparse::CompatMode;

fn pp(text: &str, compat: CompatMode) -> Patch {
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("#N canvas 0 0 100 100 10;\n{}", text))
            .expect("parses");
    p.compat = compat;
    p
}

/// `loadbang -> metro 50 -> [t b b]`, its right outlet banging `snapshot~ -> print X`; `osc~ 330 -> clip~ 0 ->
/// snapshot~` and `-> *~ 0.1 -> dac~`; the metro also sends `[1(` to the `clip~`'s upper bound (inlet 2).
const V6: &str = "#X obj 20 20 loadbang;\n#X obj 20 50 metro 50;\n#X obj 20 80 t b b;\n#X obj 20 110 snapshot~;\n\
                  #X obj 20 140 print X;\n#X obj 20 170 osc~ 330;\n#X obj 20 200 clip~ 0;\n#X msg 20 230 1;\n\
                  #X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                  #X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 1 0 7 0;\n\
                  #X connect 7 0 6 2;\n#X connect 6 0 3 0;\n#X connect 6 0 8 0;\n#X connect 8 0 9 1;\n";

#[test]
fn explore_v6() {
    let p = expand_clip_controls(&pp(V6, CompatMode::Libpd));
    for n in &p.nodes {
        eprintln!("node {} {} {:?}", n.index, n.name, n.args);
    }
    let plan = ControlPlan::build(&p);
    match plan {
        Ok(Some(c)) => eprintln!(
            "sigs {:?} queue {} sig_cells {:?}",
            c.sigs,
            c.queue.is_some(),
            c.queue.as_ref().map(|q| q.sig_cells.clone())
        ),
        Ok(None) => eprintln!("none"),
        Err(e) => eprintln!("err {}", e),
    }
}
