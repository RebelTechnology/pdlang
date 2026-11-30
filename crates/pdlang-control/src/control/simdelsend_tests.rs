//! In libpd / pdlang mode the static loadbang schedule delivers a control send (`[s NAME]`, and a message box's `;`
//! part to a literal name) that a scheduled dispatch reaches (a `del` bang, a control `line`'s grain tick) to the
//! receives of that name at the dispatch, on the build that models the lifted classes, as it does at the loadbang
//! instant. hvcc mode keeps the refusal. The renders against libpd: `tests/patches/delsend/` (rows of
//! `tests/cases/delsend.mk`).
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

/// `loadbang -> [t b b]`, its right outlet into `line 0 20` through `[200, 400 100(` ... (a control line into a send).
const LINE: &str = "#X obj 20 20 loadbang;\n#X msg 20 50 200 \\, 400 100;\n#X obj 20 80 line 0 20;\n\
     #X obj 20 110 s pdlbus;\n#X obj 20 140 r pdlbus;\n#X obj 20 170 print L;\n#X obj 20 200 sig~;\n\
     #X obj 20 230 osc~;\n#X obj 20 260 *~ 0.1;\n#X obj 20 290 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
     #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
     #X connect 8 0 9 0;\n#X connect 8 0 9 1;\n";

#[test]
fn debug_line() {
    let p = pt(LINE, CompatMode::Libpd);
    let e = ControlPlan::build_mode_lift(&p, false, true);
    let b = ControlPlan::build(&p);
    let l = ControlPlan::build_mode_lift(&p, true, false);
    panic!(
        "{:?}\n{:?}\n{:?}",
        e.map(|_| ()),
        b.map(|_| ()),
        l.map(|_| ())
    );
}
