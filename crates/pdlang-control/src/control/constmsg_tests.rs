//! Pd's `garray` method messages sent to a table's name in libpd / pdlang mode (prims.rs, "Pd's `garray` method
//! messages"): `const` fills a run-time table's queue cells (`QStmt::Fill`), the other selectors are refused by name,
//! and a `[$0] -> [; $1-NAME ...(` box realises its receiver (desugar.rs `lower_pd_dollar0_msgs`).
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 100 100 10;\n";

fn patch(body: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

#[test]
fn dbg_dollar0_unfed() {
    let body = "#X msg 0 0 bang;\n#X obj 0 0 1004;\n#X msg 0 0 \\; \\$1-ts const 0;\n#X obj 0 0 table 1004-ts 8;\n\
                #X obj 0 0 tabread 1004-ts;\n#X obj 0 0 osc~ 3;\n#X obj 0 0 tabsend~ 1004-ts;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 5 0 6 0;\n";
    let p = patch(body, CompatMode::Libpd);
    let d = desugar_gui(&p);
    for n in &d.nodes {
        eprintln!("{} {:?} {} {:?} {:?}", n.index, n.kind, n.name, n.args, n.body);
    }
    panic!();
}
