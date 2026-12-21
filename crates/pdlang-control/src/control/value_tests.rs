//! Vanilla Pd's `value` / `v` in libpd / pdlang mode (pure-data f009fd8d
//! src/x_connective.c:1572-1708): one float per NAME shared by every box of that name (sub-patches and abstractions
//! too; a `$0-` name per instance), 0 at creation; a float sets it, a bang outputs it, a list goes through Pd's default
//! list method; a float sent to the name (`[s]`, a `;` part, a host message to a receive of the name) sets it, in Pd's
//! bind order among the name's receivers. Built by `lower_pd_values` (desugar.rs) and, for a chain every input of which
//! is a loadbang's, the static loadbang schedule (`Sim::pd_value_send`, its prints read from the plan), else the
//! run-time queue (qsim.rs, run on its reference machine), here through `desugar_gui` and `ControlPlan::build`. Every
//! shape pdlang does not build is refused with its own text naming `value`; hvcc mode keeps its refusal.
use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
/// The compliance suite's patches: the p154 rows (`tests/cases/vanobj.mk`) are the probes named here.
const PROBES: &str = concat!(
    concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
    "/tests/patches/vanobj"
);

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}.pd", PROBES, row);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, Diag> {
    ControlPlan::build(&desugar_gui(p))
}

fn queue(p: &Patch) -> QueuePlan {
    build(p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

fn fmt(prints: Vec<(u32, String, Vec<TVal>)>) -> Vec<String> {
    prints
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

/// The queue plan's prints `@sample label: value` on its reference machine (48 kHz, `samples`).
fn qprints(p: &Patch, samples: u64) -> Vec<String> {
    fmt(queue(p).run(48000.0, samples))
}

/// The prints `@0 label: value` of a patch the static loadbang schedule builds (a loadbang-only `value` chain): its
/// load-time ops, every one at sample 0.
fn sprints(p: &Patch) -> Vec<String> {
    let plan = build(p).expect("lowers").expect("engaged");
    assert!(plan.queue.is_none(), "a static-schedule plan");
    assert!(plan.dispatches.is_empty(), "no scheduled dispatch");
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "@0 {}: {}",
                label,
                atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        a => format!("{:?}", a),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            _ => None,
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match build(p) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

#[test]
fn a_float_sets_and_a_bang_outputs_the_value_shared_by_name() {
    // Two loadbangs: the first sets `p154a` to 220 through one box, the second bangs ANOTHER box of the same name.
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 220;\n#X obj 0 0 value x;\n#X obj 0 0 loadbang;\n\
                #X obj 0 0 value x;\n#X obj 0 0 print va;\n#X obj 0 0 value y;\n#X obj 0 0 print vy;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                #X connect 3 0 6 0;\n#X connect 6 0 7 0;\n";
    for m in PD_MODES {
        // `y` is another name: still 0. Every input is a loadbang's: the static schedule builds it.
        assert_eq!(
            sprints(&pt(body, m)),
            vec!["@0 va: 220", "@0 vy: 0"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_longer_list_sets_its_first_float_and_a_non_float_to_the_name_changes_nothing() {
    // `1 2` into a named box: Pd's obj_list (no extra inlet) -> value_float(1). A bang and `list 4 5` sent to the
    // name: vcommon has a float method only (an error post in Pd, nothing changes); `list 6` is its float method.
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b b b b;\n#X msg 0 0 1 2;\n#X obj 0 0 v a;\n\
                #X obj 0 0 s a;\n#X msg 0 0 list 4 5;\n#X obj 0 0 v a;\n#X obj 0 0 print p;\n#X msg 0 0 list 6;\n\
                #X connect 0 0 1 0;\n#X connect 1 4 2 0;\n#X connect 2 0 3 0;\n#X connect 1 3 4 0;\n\
                #X connect 1 2 5 0;\n#X connect 5 0 4 0;\n#X connect 1 1 6 0;\n#X connect 6 0 7 0;\n\
                #X connect 1 0 8 0;\n#X connect 8 0 4 0;\n#X connect 1 0 6 0;\n";
    for m in PD_MODES {
        assert_eq!(
            qprints(&pt(body, m), 64),
            vec!["@0 p: 1", "@0 p: 6"],
            "{:?}",
            m
        );
    }
}

#[test]
fn the_probes_print_what_libpd_prints() {
    // Each expected line is libpd's own print. Each probe runs from its loadbangs only: the static schedule builds it.
    let cases: [(&str, &[&str]); 5] = [
        ("p154a_load", &["@0 va: 220"]),
        ("p154d_subs", &["@0 vd: 330"]),
        ("p154e_abs", &["@0 a: 300", "@0 b: 500"]),
        ("p154f_zero", &["@0 before: 0", "@0 after: 440"]),
        ("p154i_absglobal", &["@0 a: 600", "@0 b: 600"]),
    ];
    for m in PD_MODES {
        for (row, want) in cases {
            assert_eq!(sprints(&probe(row, m)), want.to_vec(), "{} {:?}", row, m);
        }
    }
}

#[test]
fn a_float_sent_to_the_name_sets_it_in_pds_bind_order() {
    // p154g: `[r p154g]` created BEFORE the first value box, `[r p154g]` created AFTER it; Pd calls the newest binding
    // first, so `late` reads the old value, the vcommon is set, then `early` reads the new one.
    for m in PD_MODES {
        let got = qprints(&probe("p154g_send", m), 4800 + 1);
        assert_eq!(
            got,
            vec![
                "@0 late: 0",
                "@0 early: 550",
                "@0 vg: 550",
                "@4800 late: 550",
                "@4800 early: 560",
                "@4800 vg: 560"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_semicolon_part_and_lists_set_and_read_the_value() {
    // p154h: `list 123` sets (one float), `bang` reads it; then each metro tick: a `; p154h $1` part sets, `list`
    // (no atom) reads, `bang` reads.
    for m in PD_MODES {
        let got = qprints(&probe("p154h_semi", m), 3360 + 1);
        assert_eq!(
            got,
            vec![
                "@0 init: 123",
                "@0 lb: 300",
                "@0 vh: 300",
                "@3360 lb: 320",
                "@3360 vh: 320"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_host_message_to_a_receive_sets_the_value() {
    // `[r hostv]` (a plain host receiver) -> `value hv`; a metro bangs another box of the name every 1 ms.
    let body =
        "#X obj 0 0 r hostv;\n#X obj 0 0 value hv;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n\
                #X obj 0 0 v hv;\n#X obj 0 0 print h;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        let q = queue(&pt(body, m));
        let h = hv_hash_str("hostv");
        // A two-float host list into the named box: Pd's obj_list sets its first float.
        let ev: Vec<HostEvent> = vec![
            Err(24),
            Ok((h, 0.0, vec![7.5])),
            Err(60),
            Ok((h, 0.0, vec![3.0, 9.0])),
            Err(60),
        ];
        let (prints, rcs) = q.run_host(48000.0, &ev);
        assert!(rcs.iter().all(|r| *r != 0), "{:?}", rcs);
        // The pd modes apply a host message at the start of the next 64-sample tick (samples 64 and 128 here, the
        // host timing of docs/DESIGN-pd-ticks.md, not `value`'s), so the metro reads 7.5 from sample 96 and 3 from 144.
        assert_eq!(
            fmt(prints),
            vec!["@0 h: 0", "@48 h: 0", "@96 h: 7.5", "@144 h: 3"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_name_with_a_sender_gets_one_vcommon_receiver_bound_at_its_first_box() {
    let body = "#X obj 0 0 r n;\n#X obj 0 0 value n;\n#X obj 0 0 v n;\n#X obj 0 0 s n;\n#X obj 0 0 value m;\n";
    let d = desugar_gui(&pt(body, CompatMode::Libpd));
    let vc: Vec<&Node> = d.nodes.iter().filter(|n| n.name == PD_VCOMMON).collect();
    // `m` has no sender: no vcommon (no host receiver is added).
    assert_eq!(vc.len(), 1);
    assert_eq!(vc[0].args, vec![Arg::Sym("n".into())]);
    let r = d
        .edges
        .iter()
        .find(|e| e.dst_node == vc[0].index)
        .map(|e| e.src_node)
        .expect("a receive into the vcommon");
    assert_eq!(
        pd_bind_serial(&d, r.untyped()),
        1,
        "bound where the first `value n` (node 1) is created"
    );
    // hvcc mode: no rewrite.
    let h = pt(body, CompatMode::Hvcc);
    assert_eq!(desugar_gui(&h).nodes.len(), h.nodes.len());
}

#[test]
fn each_unbuilt_shape_is_refused_with_its_own_text() {
    let sink = "#X obj 0 0 loadbang;\n";
    let cases: [(&str, &str); 8] = [
        // No name: Pd's renaming right inlet.
        (
            "#X obj 0 0 value;\n#X connect 0 0 1 0;\n",
            PD_VALUE_RENAME_REFUSAL,
        ),
        (
            "#X obj 0 0 value 5;\n#X connect 0 0 1 0;\n",
            PD_VALUE_ARGS_REFUSAL,
        ),
        (
            "#X obj 0 0 value a b;\n#X connect 0 0 1 0;\n",
            PD_VALUE_ARGS_REFUSAL,
        ),
        // A named box has one inlet.
        (
            "#X obj 0 0 v a;\n#X connect 0 0 1 1;\n",
            PD_VALUE_INLET_REFUSAL,
        ),
        (
            "#X msg 0 0 send r1;\n#X obj 0 0 v a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            PD_VALUE_SEND_REFUSAL,
        ),
        (
            "#X msg 0 0 symbol foo;\n#X obj 0 0 v a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            PD_VALUE_SYMBOL_REFUSAL,
        ),
        // Pd's rename method by message.
        (
            "#X msg 0 0 symbol2 b;\n#X obj 0 0 v a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            PD_VALUE_SYMBOL_REFUSAL,
        ),
        (
            "#X obj 0 0 value a;\n#X obj 0 0 noise~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            PD_VALUE_COUPLING_REFUSAL,
        ),
    ];
    for m in PD_MODES {
        for (b, why) in cases {
            let e = match build(&pt(&format!("{}{}", sink, b), m)) {
                Err(e) => e,
                Ok(_) => panic!("{:?} {}: expected a refusal", m, b),
            };
            assert!(e.text().contains(why), "{:?} {}: {}", m, b, e);
            assert!(
                e.text().contains("`value`") || e.text().contains("`v`"),
                "{}",
                e
            );
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal() {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 220;\n#X obj 0 0 value x;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n";
    let e = refusal(&pt(body, CompatMode::Hvcc));
    assert!(
        e.contains(
            "`value` (node 2): value computation is not modelled by the static loadbang schedule"
        ),
        "{}",
        e
    );
}
