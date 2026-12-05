//! Pd's `int` / `i` in the libpd / pdlang modes outputs `(t_float)(int64_t)f` (src/x_connective.c:45 at f009fd8d), so a
//! value in (-1, 0) gives +0: the pd modes' template (`expand::int_tmpl` with `pd`) adds `[+ 0]` after libs/pd/int.pd's
//! `[__ceil]`, whose -0 it turns into +0, on the run-time queue and on the static loadbang schedule. hvcc mode keeps
//! libs/pd/int.pd as hvcc has it (its `ceil(-0.5)` is -0). The expected values are libpd 0.56-5's for the rows of
//! `tests/cases/pdint.mk` (each value's sign bit compared, as a `[print]` writes -0 as `-0`).
use super::{expansion_mode, Arg, TObj};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

/// The queue's printed floats for the host floats `vals` into `[r x]`, each followed by a 512-sample block, the init
/// target having run first.
fn queue_floats(p: &Patch, vals: &[f32]) -> Vec<f32> {
    let mut events: Vec<HostEvent> = vec![Err(512)];
    for v in vals {
        events.push(Ok((hv_hash_str("x"), 0.0, vec![*v])));
        events.push(Err(512));
    }
    build_queue(p)
        .unwrap()
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .filter(|(_, l, _)| l == "OUT")
        .map(|(_, _, v)| match v.as_slice() {
            [TVal::F(f)] => *f,
            other => panic!("not one float: {:?}", other),
        })
        .collect()
}

/// The static plan's printed floats.
fn static_floats(p: &Patch) -> Vec<f32> {
    let plan = ControlPlan::build(p).unwrap().expect("a control plan");
    assert!(plan.queue.is_none(), "the static schedule's plan");
    plan.all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { atoms, .. } => match atoms.as_slice() {
                [MAtom::F(f)] => Some(*f),
                other => panic!("not one float: {:?}", other),
            },
            _ => None,
        })
        .collect()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.to_bits()).collect()
}

/// The host values of `tests/patches/pdint/pdint_q.events` and libpd's `int` of each.
const VALS: [f32; 10] = [-0.5, -0.7, 0.5, -1.5, -0.25, 0.0, -0.0, 1e9, -1e9, 2.5];
const PD_INT: [f32; 10] = [0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 1e9, -1e9, 2.0];

#[test]
fn the_queue_gives_plus_zero_in_the_pd_modes() {
    for mode in PD_MODES {
        for class in ["i", "int"] {
            let p = pt(
                &format!(
                    "#X obj 0 0 r x;\n#X obj 0 0 {};\n#X obj 0 0 print OUT;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                    class
                ),
                mode,
            );
            assert_eq!(
                bits(&queue_floats(&p, &VALS)),
                bits(&PD_INT),
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn the_static_schedule_gives_plus_zero_in_the_pd_modes() {
    for mode in PD_MODES {
        for class in ["i", "int"] {
            for (msg, want) in [("-0.5", 0.0f32), ("-0", 0.0), ("-1.5", -1.0), ("2.5", 2.0)] {
                let p = pt(
                    &format!(
                        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print OUT;\n\
                         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                        msg, class
                    ),
                    mode,
                );
                assert_eq!(
                    bits(&static_floats(&p)),
                    bits(&[want]),
                    "{:?} {} {}",
                    mode,
                    class,
                    msg
                );
            }
        }
    }
}

/// The objects of a template, each `name args` (an inlet / outlet `in<k>` / `out<k>`, a comment `-`).
fn objs_text(objs: &[TObj]) -> Vec<String> {
    objs.iter()
        .map(|o| match o {
            TObj::Skip => "-".to_string(),
            TObj::Inlet(k) => format!("in{}", k),
            TObj::Outlet(k) => format!("out{}", k),
            TObj::Obj(name, args) => {
                let mut s = name.clone();
                for a in args {
                    match a {
                        Arg::Num(v) => s += &format!(" {}", v),
                        Arg::Sym(t) => s += &format!(" {}", t),
                    }
                }
                s
            }
            other => panic!("not in int.pd: {:?}", other),
        })
        .collect()
}

#[test]
fn hvcc_mode_keeps_libs_pd_int_and_the_pd_modes_add_one_plus_zero() {
    let p = pt("#X obj 0 0 int 3;\n", CompatMode::Hvcc);
    let hv = expansion_mode(&p.nodes[0], true, false).unwrap().unwrap();
    let pd = expansion_mode(&p.nodes[0], true, true).unwrap().unwrap();
    // libs/pd/int.pd, object for object and connection for connection
    let hv_objs = objs_text(&hv.objs);
    assert_eq!(
        hv_objs,
        [
            "in0",
            "f 3",
            "in1",
            "out0",
            "@hv __if 3",
            "> 0",
            "@hv __floor",
            "@hv __ceil",
            "-",
            "t a a"
        ]
    );
    let int_pd = [
        (0, 0, 1, 0),
        (1, 0, 9, 0),
        (2, 0, 1, 1),
        (4, 0, 7, 0),
        (4, 1, 6, 0),
        (5, 0, 4, 1),
        (6, 0, 3, 0),
        (7, 0, 3, 0),
        (9, 0, 4, 0),
        (9, 1, 5, 0),
    ];
    assert_eq!(hv.conns, int_pd);
    // the pd modes: the same objects plus `[+ 0]` (object 10) between `[__ceil]` and the outlet
    let pd_objs = objs_text(&pd.objs);
    assert_eq!(pd_objs[..10], hv_objs[..]);
    assert_eq!(pd_objs[10..], ["+ 0"]);
    let mut want = int_pd.to_vec();
    want[7] = (7, 0, 10, 0);
    want.push((10, 0, 3, 0));
    assert_eq!(pd.conns, want);
}

#[test]
fn hvcc_mode_keeps_ceil_s_minus_zero() {
    let p = pt(
        "#X obj 0 0 r x;\n#X obj 0 0 int;\n#X obj 0 0 print OUT;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        CompatMode::Hvcc,
    );
    assert_eq!(bits(&queue_floats(&p, &[-0.5, 2.5])), bits(&[-0.0, 2.0]));
}
