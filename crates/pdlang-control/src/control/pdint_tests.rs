//! Pd's `int` / `i` in the libpd / pdlang modes outputs `(t_float)(int64_t)f` (src/x_connective.c:45 at f009fd8d), so a
//! value in (-1, 0) gives +0, and a NaN or a value outside int64's range -2^63 (the x86-64 `cvttss2si` libpd as the
//! image builds it computes): the pd modes' template (`expand::pd_int_tmpl`) clamps and truncates with no `__if`, on
//! the run-time queue and on the static loadbang schedule. hvcc mode keeps libs/pd/int.pd as hvcc has it (its
//! `ceil(-0.5)` is -0). The expected values
//! are libpd 0.56-5's for the rows of `tests/cases/pdint.mk` (each value's sign bit compared, as a `[print]` writes
//! -0 as `-0`).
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
fn hvcc_mode_keeps_libs_pd_int_and_the_pd_modes_clamp_and_truncate() {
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
    // the pd modes: the clamp to c in [-2^63, 2^63], then floor(c) + (c < 0) * (c != floor(c)) plus the offset
    // (c < 2^63) * 2^64 - 2^64, with no `__if`; each bound exact (an f64 prints its shortest form)
    assert_eq!(
        objs_text(&pd.objs),
        [
            "in0",
            "f 3",
            "in1",
            "out0",
            "max -9223372036854776000",
            "min 9223372036854776000",
            "t a a a a",
            "< 9223372036854776000",
            "* 18446744073709552000",
            "- 18446744073709552000",
            "+ 0",
            "< 0",
            "* 0",
            "@hv __floor",
            "t a a",
            "!= 0",
            "+ 0"
        ]
    );
    let lim = 2f64.powi(63);
    for (i, v) in [
        (4, -lim),
        (5, lim),
        (7, lim),
        (8, 2.0 * lim),
        (9, 2.0 * lim),
    ] {
        match &pd.objs[i] {
            TObj::Obj(_, args) => assert_eq!(args[..], [Arg::Num(v)], "object {}", i),
            other => panic!("{:?}", other),
        }
    }
    assert_eq!(
        pd.conns,
        [
            (0, 0, 1, 0),
            (2, 0, 1, 1),
            (1, 0, 4, 0),
            (4, 0, 5, 0),
            (5, 0, 6, 0),
            (6, 3, 7, 0),
            (7, 0, 8, 0),
            (8, 0, 9, 0),
            (9, 0, 10, 1),
            (6, 2, 11, 0),
            (11, 0, 12, 1),
            (6, 1, 13, 0),
            (13, 0, 14, 0),
            (14, 1, 15, 1),
            (14, 0, 10, 0),
            (10, 0, 16, 1),
            (6, 0, 15, 0),
            (15, 0, 12, 0),
            (12, 0, 16, 0),
            (16, 0, 3, 0),
        ]
    );
}

#[test]
fn hvcc_mode_keeps_ceil_s_minus_zero() {
    let p = pt(
        "#X obj 0 0 r x;\n#X obj 0 0 int;\n#X obj 0 0 print OUT;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        CompatMode::Hvcc,
    );
    assert_eq!(bits(&queue_floats(&p, &[-0.5, 2.5])), bits(&[-0.0, 2.0]));
}

/// -2^63, libpd's `int` of a NaN or of a value outside int64's range (x86-64 `cvttss2si`).
const INDEF: f32 = -9_223_372_036_854_775_808.0;

/// Values at and past the int64 range and NaN, with libpd's `int` of each (2^63 - 2^39 is the largest f32 below
/// 2^63, -2^63 itself is in range and its own cast).
const BIG: [f32; 9] = [
    1e30,
    -1e30,
    9.3e18,
    -9.3e18,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
    9_223_371_487_098_961_920.0,
    -123.7,
];
const BIG_INT: [f32; 9] = [
    INDEF,
    INDEF,
    INDEF,
    INDEF,
    INDEF,
    INDEF,
    INDEF,
    9_223_371_487_098_961_920.0,
    -123.0,
];

#[test]
fn the_queue_gives_the_integer_indefinite_out_of_range_and_for_nan() {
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
                bits(&queue_floats(&p, &BIG)),
                bits(&BIG_INT),
                "{:?} {}",
                mode,
                class
            );
        }
    }
}

#[test]
fn the_static_schedule_gives_the_integer_indefinite_out_of_range() {
    for mode in PD_MODES {
        for (msg, want) in [
            ("1e+30", INDEF),
            ("-1e+30", INDEF),
            ("9.3e+18", INDEF),
            ("-9.3e+18", INDEF),
            ("-123.7", -123.0),
        ] {
            let p = pt(
                &format!(
                    "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 i;\n#X obj 0 0 print OUT;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                    msg
                ),
                mode,
            );
            assert_eq!(
                bits(&static_floats(&p)),
                bits(&[want]),
                "{:?} {}",
                mode,
                msg
            );
        }
    }
}

/// `[symbol nan(` -> `[f]` (Pd's `pdfloat_symbol` reads "nan" as NaN) -> `[i]`, then `[send pqx(` into the same
/// `[i]`, whose `pdint_send` sends the stored NaN's cast to `[r pqx]`: both print -2^63.
fn nan_patch(head: &str) -> String {
    format!(
        "{}\n#X obj 0 0 t b b;\n#X msg 0 0 symbol nan;\n#X obj 0 0 f;\n#X obj 0 0 i;\n#X obj 0 0 print OUT;\n\
         #X msg 0 0 send pqx;\n#X obj 0 0 r pqx;\n#X obj 0 0 print OUT;\n\
         #X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 1 0 6 0;\n#X connect 6 0 4 0;\n#X connect 7 0 8 0;\n",
        head
    )
}

#[test]
fn a_nan_through_the_float_and_send_methods_gives_the_integer_indefinite() {
    for mode in PD_MODES {
        let p = pt(&nan_patch("#X obj 0 0 loadbang;"), mode);
        // No receive exposed to the host (the driver's `--host-receive` rule), so `[r pqx]` stays on the static
        // schedule, which carries the `send`.
        assert_eq!(
            bits(&with_host_receives(Some(Vec::new()), || static_floats(&p))),
            bits(&[INDEF, INDEF]),
            "{:?} static",
            mode
        );
        let p = pt(&nan_patch("#X obj 0 0 r x;"), mode);
        assert_eq!(
            bits(&queue_floats(&p, &[0.0])),
            bits(&[INDEF, INDEF]),
            "{:?} queue",
            mode
        );
    }
}
