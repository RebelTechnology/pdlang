//! A C external unit at a value of its `letshapes` row (docs/DESIGN-externals.md 2.11): the fixture `pfxshape~`
//! (`crates/pdlang-control/testdata/extpath/fixtures/pfxshape~.desc`, shaped as ELSE's `xfade~`) has the box's signal lets in
//! [`unit_class_at`] while [`unit_class`] keeps its lines', and an edge out of an outlet past the lines' is resolved.
use super::super::*;
use super::{unit_class, unit_class_at, UnitBody};
use pdlang_control::control::ExtClass;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::CompatMode;

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

/// `osc~ 220` into inlet 0 and inlet `last_in` of `pfxshape~ <arg>`, whose outlets 0 and `last_out` feed `dac~`.
fn shape_patch(arg: &str, last_in: usize, last_out: usize) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 0 0 osc~ 220;\n#X obj 0 30 pfxshape~ {};\n#X obj 0 60 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 0 0 1 {};\n#X connect 1 0 2 0;\n#X connect 1 {} 2 1;\n",
        arg, last_in, last_out
    )
}

/// `src` parsed in `mode`, the fixture loaded.
fn parsed(src: &str, mode: CompatMode) -> Patch {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxshape~"]).expect("the fixture loads");
    let mut p = pdparse::parse_patch(src).expect("parses");
    p.compat = mode;
    p
}

/// The ctx module of `src` in `mode`.
fn module(src: &str, mode: CompatMode) -> Result<String, Diag> {
    let p = parsed(src, mode);
    let ctx = Context::create();
    build_ctx_module_from_graph_opts(&ctx, "t", &p, None, DEFAULT_MAX_SR)
        .map(|m| m.print_to_string().to_string())
}

#[test]
fn unit_class_at_has_a_rows_lets_and_unit_class_the_lines() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (arg, lets) in [
            ("1", (3, 1)),
            ("2", (5, 2)),
            ("2.5", (5, 2)),
            ("3", (7, 3)),
            ("4", (9, 4)),
        ] {
            let p = parsed(&shape_patch(arg, 1, 0), mode);
            let n = p.node(NodeId::new(1)).expect("the box");
            let c = unit_class_at(&p, n).expect("a unit");
            assert!(matches!(c.body, UnitBody::External));
            assert_eq!((c.n_in, c.n_out), lets, "pfxshape~ {}", arg);
            let l = unit_class(&p, "pfxshape~").expect("a unit");
            assert_eq!((l.n_in, l.n_out), (3, 1), "pfxshape~ {}", arg);
        }
    }
}

#[test]
fn an_outlet_past_the_lines_is_resolved_at_a_rows_value() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for (arg, last_in, last_out) in [("2", 3, 1), ("3", 5, 2), ("4", 7, 3)] {
            let ir = module(&shape_patch(arg, last_in, last_out), mode)
                .unwrap_or_else(|e| panic!("pfxshape~ {}: {}", arg, e.into_text()));
            assert!(ir.contains("@pdlang_ext_perform("), "pfxshape~ {}", arg);
        }
    }
}
