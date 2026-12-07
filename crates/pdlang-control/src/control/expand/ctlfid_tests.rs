//! Three control boxes as Pd 0.56-5 runs them in libpd / pdlang mode (src/x_connective.c at f009fd8d), on the static
//! loadbang schedule and on the run-time queue: a bang into `unpack` is the empty list and outputs nothing
//! (`unpack_list`); a float into a one-case float `route`'s right inlet sets its case (`route_new`'s
//! `floatinlet_new`); `[f]` outputs a host list's first float alone, so a host list through it reaches a one-case
//! `sel` whose right inlet is connected (`pd_defaultlist`, `obj_list`). hvcc mode keeps hvcc's expansions. Each row's
//! trace is the one vanilla Pd printed for the patch (both pd modes); the patches are the compliance test suite's p332
//! rows (`tests/patches/vanobj/p332*`, `tests/cases/vanobj.mk`), their host events `tests/patches/vanobj/<row>.events`.
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PROBES: &str = concat!(
    concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
    "/tests/patches/vanobj"
);
/// The suite's render length in host blocks of 512 frames (tests/host.c `FRAMES`, 48128).
const HOST_BLOCKS: u32 = 94;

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

/// A patch's host events (`tests/patches/vanobj/<row>.events`: `<frame> float NAME v` / `<frame> bang NAME` lines, the
/// frames at host block starts here), as the queue's host events: each block's sends, then its 512 frames. No file:
/// the blocks alone.
fn events(row: &str) -> Vec<HostEvent> {
    let path = format!("{}/{}.events", PROBES, row);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut sends: Vec<(u32, HostEvent)> = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        if t.len() < 3 {
            continue;
        }
        let frame: u32 = t[0].parse().unwrap();
        assert_eq!(
            frame % 512,
            0,
            "{}: an event inside a host block: {}",
            path,
            l
        );
        let vals = match t[1] {
            "float" => vec![t[3].parse().unwrap()],
            "bang" => vec![],
            k => panic!("{}: event kind {}", path, k),
        };
        sends.push((frame / 512, Ok((hv_hash_str(t[2]), 0.0, vals))));
    }
    let mut v = Vec::new();
    for blk in 0..HOST_BLOCKS {
        v.extend(
            sends
                .iter()
                .filter(|(b, _)| *b == blk)
                .map(|(_, e)| e.clone()),
        );
        v.push(Err(512));
    }
    v
}

fn build(p: &Patch) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&desugar_gui(&else_knob_as_knob(p)))
}

fn matom(x: &MAtom) -> String {
    match x {
        MAtom::F(v) => format!("{}", v),
        MAtom::Bang => "bang".into(),
        MAtom::Stop => "stop".into(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static plan's prints at the loadbang instant, as Pd's trace writes them (`@0.000 label: atoms`).
fn static_trace(p: &Patch) -> Vec<String> {
    let plan = build(p).expect("lowers").expect("a control plan");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "the static schedule"
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "@0.000 {}: {}",
                label,
                atoms.iter().map(matom).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// The queue plan's prints on its reference machine (48 kHz) for `ev`, as Pd's trace writes them (`@ms label:
/// atoms`).
fn queue_trace(p: &Patch, ev: &[HostEvent]) -> Vec<String> {
    let plan = build(p).expect("lowers").expect("a control plan");
    let q = plan.queue.expect("a run-time queue plan");
    q.run_host(48000.0, ev)
        .0
        .into_iter()
        .map(|(t, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("@{:.3} {}: {}", t as f64 / 48.0, label, v.join(" "))
        })
        .collect()
}

#[test]
fn a_bang_into_unpack_outputs_nothing_in_the_pd_modes() {
    for mode in PD_MODES {
        // static: `0` into `route 0` sends a bang from its case into a printed `unpack`, then `0 3 4` sends `3 4`
        assert_eq!(
            static_trace(&probe("p332b_unpack_bang_route", mode)),
            ["@0.000 b: 4", "@0.000 a: 3"],
            "{:?}",
            mode
        );
        // static, lifted (the outlets drive the carrier): a bang, then `1 2`; `sel 0`'s case bang, then `5 9`
        assert_eq!(
            static_trace(&probe("p332a_unpack_bang", mode)),
            ["@0.000 b: 2", "@0.000 a: 1"],
            "{:?}",
            mode
        );
        assert_eq!(
            static_trace(&probe("p332c_unpack_bang_sel", mode)),
            ["@0.000 b: 9", "@0.000 a: 5"],
            "{:?}",
            mode
        );
        // queue: a bang, then `1 2`; the host floats are only printed
        let row = "p332d_unpack_bang_q";
        assert_eq!(
            queue_trace(&probe(row, mode), &events(row)),
            [
                "@0.000 b: 2",
                "@0.000 a: 1",
                "@128.000 p: 0",
                "@266.667 p: 3",
                "@426.667 p: 5",
                "@746.667 p: 0"
            ],
            "{:?}",
            mode
        );
        // queue: a metro count into `route 0`; its case's bang reaches `unpack`, the reject's `1 7` is unpacked
        let row = "p332e_metro_unpack_bang";
        let got = queue_trace(&probe(row, mode), &events(row));
        assert_eq!(
            got[..5],
            [
                "@30.000 b: 7",
                "@30.000 a: 1",
                "@90.000 b: 7",
                "@90.000 a: 1",
                "@128.000 p: 0"
            ],
            "{:?}",
            mode
        );
        assert!(
            !got.iter().any(|l| l.ends_with("bang")),
            "{:?}: {:?}",
            mode,
            got
        );
    }
}

#[test]
fn a_float_into_a_one_case_routes_right_inlet_sets_its_case_in_the_pd_modes() {
    for mode in PD_MODES {
        // static, printed only and driving the carrier: 1 sets the case, `0 5` is rejected, `1 5` sends 5
        for row in ["p332f_route_right", "p332g_route_right_lift"] {
            assert_eq!(
                static_trace(&probe(row, mode)),
                ["@0.000 b: 0 5", "@0.000 a: 5"],
                "{:?} {}",
                mode,
                row
            );
        }
        // queue: the case set at load, host floats through `$1 5` are rejected
        let row = "p332h_route_right_q";
        assert_eq!(
            queue_trace(&probe(row, mode), &events(row)),
            [
                "@0.000 b: 0 5",
                "@0.000 a: 5",
                "@128.000 b: 0 5",
                "@266.667 b: 3 5",
                "@426.667 b: 5 5",
                "@746.667 b: 0 5"
            ],
            "{:?}",
            mode
        );
        // queue: host floats set the case through `[f]`
        let row = "p332i_route_right_host";
        assert_eq!(
            queue_trace(&probe(row, mode), &events(row)),
            [
                "@0.000 a: 5",
                "@106.667 a: 5",
                "@320.000 b: 0 5",
                "@426.667 a: 5",
                "@640.000 a: 5",
                "@746.667 b: 3 5"
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_host_float_through_f_reaches_a_one_case_sel_with_its_right_inlet_connected() {
    for mode in PD_MODES {
        let row = "p332j_sel_right_before";
        assert_eq!(
            queue_trace(&probe(row, mode), &events(row)),
            [
                "@0.000 b: 0",
                "@0.000 a: bang",
                "@128.000 b: 0",
                "@266.667 a: bang",
                "@426.667 b: 5",
                "@746.667 b: 0"
            ],
            "{:?}",
            mode
        );
        let row = "p332k_sel_right_after";
        assert_eq!(
            queue_trace(&probe(row, mode), &events(row)),
            [
                "@0.000 a: bang",
                "@0.000 b: 3",
                "@128.000 b: 3",
                "@266.667 a: bang",
                "@426.667 b: 5",
                "@746.667 a: bang",
                "@853.333 b: 3"
            ],
            "{:?}",
            mode
        );
    }
}

/// `[r pin] -> [f] -> [print f]`: a host list of two floats.
const F_LIST: &str = "#X obj 0 0 r pin;\n#X obj 0 0 f;\n#X obj 0 0 print f;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

#[test]
fn f_outputs_a_host_lists_first_float_in_the_pd_modes_and_the_whole_list_in_hvcc_mode() {
    let ev = vec![
        Err(512),
        Ok((hv_hash_str("pin"), 0.0, vec![3.0, 4.0])),
        Err(512),
    ];
    for (mode, want) in [
        (CompatMode::Libpd, "@10.667 f: 3"),
        (CompatMode::Pdlang, "@10.667 f: 3"),
        (CompatMode::Hvcc, "@10.667 f: 3 4"),
    ] {
        assert_eq!(queue_trace(&pt(F_LIST, mode), &ev), [want], "{:?}", mode);
    }
}

#[test]
fn a_list_into_f_or_a_value_gui_outputs_its_first_float_in_the_pd_modes() {
    for mode in PD_MODES {
        for row in [
            "p332l_list_f",
            "p332m_list_hsl",
            "p332n_list_vsl",
            "p332o_list_nbx",
            "p332p_list_tgl",
            "p332q_list_hradio",
            "p332r_list_atom",
        ] {
            assert_eq!(
                static_trace(&probe(row, mode)),
                ["@0.000 o: 3"],
                "{:?} {}",
                mode,
                row
            );
        }
    }
    // hvcc mode: `__var` sends the whole list on
    assert_eq!(
        static_trace(&probe("p332l_list_f", CompatMode::Hvcc)),
        ["@0.000 o: 3 4"]
    );
}

#[test]
fn a_host_message_into_a_one_case_routes_or_sels_right_inlet_is_stored_or_posted_as_pd_does() {
    // `[r pin]` into the right inlet of `[route 0]` / `[sel 0]`, `[r go] -> [* 1]` (floats only) into the left:
    // Pd's float inlet stores a float and posts `inlet_wrong` (src/m_obj.c) for a list, storing nothing.
    let nan = f32::NAN;
    for bx in ["route 0", "sel 0"] {
        let body = format!(
            "#X obj 0 0 r go;\n#X obj 0 0 {};\n#X obj 0 0 r pin;\n#X obj 0 0 print a;\n#X obj 0 0 print b;\n\
             #X obj 0 0 * 1;\n#X connect 0 0 5 0;\n#X connect 5 0 1 0;\n#X connect 2 0 1 1;\n\
             #X connect 1 0 3 0;\n#X connect 1 1 4 0;\n",
            bx
        );
        let ev: Vec<HostEvent> = vec![
            Err(512),
            Ok((hv_hash_str("pin"), 0.0, vec![1.0, 2.0])),
            Ok((hv_hash_str("go"), 0.0, vec![1.0])),
            Ok((hv_hash_str("pin"), 0.0, vec![5.0])),
            Ok((hv_hash_str("go"), 0.0, vec![5.0])),
            Ok((hv_hash_str("pin"), 0.0, vec![nan])),
            Ok((hv_hash_str("go"), 0.0, vec![7.0])),
            Err(512),
        ];
        for mode in PD_MODES {
            let q = build_queue(&desugar_gui(&pt(&body, mode))).expect("lowers");
            let got: Vec<String> = q
                .run_host(48000.0, &ev)
                .0
                .into_iter()
                .map(|(_, label, atoms)| {
                    let v: Vec<String> = atoms
                        .iter()
                        .map(|a| match a {
                            TVal::F(f) => format!("{}", f),
                            TVal::S(s) => s.clone(),
                            TVal::Bang => "bang".to_string(),
                        })
                        .collect();
                    format!("{}: {}", label, v.join(" "))
                })
                .collect();
            // the list posts and leaves the case 0, so 1 is rejected; 5 then matches the stored 5, and 7 the
            // stored NaN (libpd's `-ffast-math` compare)
            assert_eq!(
                got,
                [
                    "error: inlet: expected 'float' but got 'list'",
                    "b: 1",
                    "a: bang",
                    "a: bang"
                ],
                "{} {:?}",
                bx,
                mode
            );
        }
    }
}

/// The objects of an expansion, as `name args` / `in k` / `out k`.
fn objs(t: &Tmpl) -> Vec<String> {
    t.objs
        .iter()
        .map(|o| match o {
            TObj::Inlet(k) => format!("in {}", k),
            TObj::Outlet(k) => format!("out {}", k),
            TObj::Obj(n, a) => {
                let a: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        Arg::Num(v) => format!("{}", v),
                        Arg::Sym(s) => s.clone(),
                    })
                    .collect();
                format!("{} {}", n, a.join(" ")).trim_end().to_string()
            }
            other => format!("{:?}", other),
        })
        .collect()
}

#[test]
fn hvcc_mode_keeps_hvccs_expansions_and_traces() {
    let node = |body: &str| {
        let p = pt(body, CompatMode::Hvcc);
        p.nodes[0].clone()
    };
    let t = expansion(&node("#X obj 0 0 unpack 0 0;\n"), true)
        .unwrap()
        .unwrap();
    assert_eq!(
        objs(&t),
        [
            "in 0",
            &format!("{} 1 1", HV_SLICE),
            "out 1",
            &format!("{} 0 1", HV_SLICE),
            "out 0"
        ]
    );
    let t = expansion(&node("#X obj 0 0 route 0;\n"), true)
        .unwrap()
        .unwrap();
    assert_eq!(
        objs(&t),
        [
            "in 0",
            "in 1",
            &format!("{} route 0", HV_SWITCH),
            "out 1",
            HV_UNUSED_INLET,
            &format!("{} 1 -1", HV_SLICE),
            "out 0"
        ]
    );
    // the static schedule: hvcc's `__slice` passes the bang on, its route ignores the right inlet
    assert_eq!(
        static_trace(&probe("p332b_unpack_bang_route", CompatMode::Hvcc)),
        ["@0.000 a: bang", "@0.000 b: 4", "@0.000 a: 3"]
    );
    assert_eq!(
        static_trace(&probe("p332f_route_right", CompatMode::Hvcc)),
        ["@0.000 a: 5", "@0.000 b: 1 5"]
    );
    // the queue: the same, and the right inlet's host floats change nothing
    let row = "p332h_route_right_q";
    let got = queue_trace(&probe(row, CompatMode::Hvcc), &events(row));
    assert_eq!(got[..2], ["@0.000 a: 5", "@0.000 b: 1 5"]);
    let row = "p332d_unpack_bang_q";
    let got = queue_trace(&probe(row, CompatMode::Hvcc), &events(row));
    assert_eq!(got[..3], ["@0.000 a: bang", "@0.000 b: 2", "@0.000 a: 1"]);
}
