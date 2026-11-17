//! Owl mode's `owl-midi-in` (docs/DESIGN-owl-mode.md O8): the same patch in hvcc mode (hvcc 0.17.3's libs/pd MIDI
//! input bodies) and in owl mode (OwlProgram's hvcc fork, 548f94c, `libs.rs` `OWL_*`).
use super::*;
use crate::control::expand::TObj;
use crate::control::queue_libs::{expand_queue, lib_template_opts};
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 100 100 10;\n";

fn patch(body: &str, m: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).expect("parses");
    p.compat = m;
    p
}

/// The objects and message boxes of the template box `obj` is spliced from in mode `m` (the queue path's
/// `midi_lib_in` text through `lib_template_opts`, `\$k` resolved), as `class args` / `msg body`, sorted.
fn spliced(obj: &str, m: CompatMode) -> Vec<String> {
    let n = &patch(&format!("#X obj 0 0 {};\n", obj), m).nodes[0];
    let t = lib_template_opts(midi_lib_in(&n.name, m).expect("a MIDI class"), n, true)
        .expect("splices");
    let mut v: Vec<String> = t
        .objs
        .iter()
        .filter_map(|o| match o {
            TObj::Obj(name, args) => {
                let a: Vec<String> = args
                    .iter()
                    .map(|a| match a {
                        Arg::Num(f) => format!("{}", f),
                        Arg::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{} {}", name, a.join(" ")).trim().to_string())
            }
            TObj::Msg(body) => Some(format!("msg {}", body.join(" "))),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

/// Owl mode takes the fork's text for the six classes the fork changed, hvcc mode (and every pd mode) hvcc's; the
/// classes the fork lacks or did not change keep hvcc's text in owl mode too.
#[test]
fn owl_mode_takes_the_forks_text() {
    let fork = [
        ("notein", OWL_NOTEIN, LIB_NOTEIN),
        ("ctlin", OWL_CTLIN, LIB_CTLIN),
        ("bendin", OWL_BENDIN, LIB_BENDIN),
        ("pgmin", OWL_PGMIN, LIB_PGMIN),
        ("touchin", OWL_TOUCHIN, LIB_TOUCHIN),
        ("midiin", OWL_MIDIIN, LIB_MIDIIN),
    ];
    for (name, owl, hv) in fork {
        assert_eq!(midi_lib_in(name, CompatMode::Owl), Some(owl), "{name}");
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(midi_lib_in(name, m), Some(hv), "{name} {m:?}");
        }
        assert_eq!(midi_lib(name), Some(hv), "{name}");
        assert_ne!(owl, hv, "{name}");
    }
    for name in [
        "polytouchin",
        "midirealtimein",
        "noteout",
        "ctlout",
        "bendout",
        "pgmout",
        "touchout",
        "midiout",
    ] {
        assert_eq!(midi_lib_in(name, CompatMode::Owl), midi_lib(name), "{name}");
    }
    assert_eq!(midi_lib_in("osc~", CompatMode::Owl), None);
}

/// The same patch spliced in both modes: owl mode builds the fork's graph (`route` on the raw channel, the omni
/// `loadbang -> i -> == 0 -> spigot`, no `+ 1` / `max 1`), its `\$k` resolved from the creation args; hvcc mode
/// builds hvcc's (`+ 1`, `==`, `max 1`).
#[test]
fn the_same_patch_splices_each_modes_body() {
    let owl = spliced("notein 1", CompatMode::Owl);
    assert_eq!(
        owl,
        [
            "== 0",
            "i 1",
            "loadbang",
            "msg \\$3 \\$1",
            "r __hv_notein",
            "route 1",
            "spigot",
            "unpack f f f"
        ]
    );
    let hv = spliced("notein 1", CompatMode::Hvcc);
    for o in ["+ 1", "max 1", "i 1", "r __hv_notein"] {
        assert!(hv.iter().any(|s| s == o), "{o} {hv:?}");
    }
    assert!(!hv.iter().any(|s| s.starts_with("route")), "{hv:?}");
    let owl = spliced("ctlin 7 2", CompatMode::Owl);
    for o in [
        "route 7",
        "route 2",
        "i 7",
        "i 2",
        "msg \\$2 \\$3 \\$1",
        "msg \\$3",
        "msg \\$2",
    ] {
        assert!(owl.iter().any(|s| s == o), "{o} {owl:?}");
    }
    for c in ["bendin", "pgmin", "touchin"] {
        let owl = spliced(&format!("{c} 2"), CompatMode::Owl);
        let hv = spliced(&format!("{c} 2"), CompatMode::Hvcc);
        assert!(
            owl.iter().any(|s| s == "route 2") && owl.iter().any(|s| s == "msg \\$2 \\$1"),
            "{c} {owl:?}"
        );
        assert!(
            !owl.iter()
                .any(|s| s.starts_with("max") || s.starts_with('+')),
            "{c} {owl:?}"
        );
        assert!(
            hv.iter().any(|s| s == "max 1") && !hv.iter().any(|s| s.starts_with("route")),
            "{c} {hv:?}"
        );
    }
    assert_eq!(
        spliced("midiin", CompatMode::Owl),
        ["r __hv_midiin", "unpack f f"]
    );
    assert_eq!(
        spliced("midiin", CompatMode::Hvcc),
        ["+ 1", "r __hv_midiin", "unpack f f"]
    );
    // A message box's `\$k` is no creation arg: the fork's notein takes one (`\$1`), so a second is dropped as hvcc's
    // notein drops it, and ctlin's `\$2 \$3 \$1` box does not raise its count past two.
    assert_eq!(
        spliced("notein 1 2", CompatMode::Owl),
        spliced("notein 1", CompatMode::Owl)
    );
    assert_eq!(
        spliced("ctlin 7 2 9", CompatMode::Owl),
        spliced("ctlin 7 2", CompatMode::Owl)
    );
}

/// The fewest floats a host message must carry for a receiver whose receivers came from the fork's text: its message
/// boxes' highest `\$k`; 1 for hvcc's text, every other mode and a user's own `r __hv_notein`.
#[test]
fn host_targets_start_at_the_forks_message_width() {
    for (c, want) in [
        ("notein", 3),
        ("ctlin", 3),
        ("bendin", 2),
        ("pgmin", 2),
        ("touchin", 2),
        ("midiin", 1),
    ] {
        for (m, w) in [(CompatMode::Owl, want), (CompatMode::Hvcc, 1)] {
            let p = patch(&format!("#X obj 0 0 {c};\n"), m);
            let (x, _, origin) = expand_queue(&p).expect("expands");
            let rs: Vec<usize> = x
                .nodes
                .iter()
                .filter(|n| n.name == "r")
                .map(|n| n.index)
                .collect();
            assert_eq!(rs.len(), 1, "{c}");
            assert_eq!(midi_host_min_floats(&x, &origin, &rs), w, "{c} {m:?}");
        }
    }
    let p = patch("#X obj 0 0 r __hv_notein;\n", CompatMode::Owl);
    let (x, _, origin) = expand_queue(&p).expect("expands");
    assert_eq!(midi_host_min_floats(&x, &origin, &[0]), 1);
}

const PROBES: [&str; 12] = [
    "powlm_notein_omni",
    "powlm_notein_ch1",
    "powlm_ctlin_omni",
    "powlm_ctlin_cc7",
    "powlm_ctlin_cc7ch2",
    "powlm_bendin_omni",
    "powlm_bendin_ch2",
    "powlm_pgmin_omni",
    "powlm_pgmin_ch1",
    "powlm_touchin_omni",
    "powlm_touchin_ch2",
    "powlm_midiin",
];

/// The reference machine's trace of `pd` in mode `m` under a probe's event list (param_vectors format, receiver
/// names), as the plib runner prints it: hvcc's `%g` values in hvcc mode, OwlProgram's two-decimal `msg_ftoa` in owl
/// mode.
fn probe_trace(pd: &str, m: CompatMode, events: &str) -> Vec<String> {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = m;
    let q = ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan");
    let mut ev: Vec<crate::control::HostEvent> = Vec::new();
    for l in events.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        match t.first() {
            Some(&"send") => ev.push(Ok((
                hv_hash_str(t[1]),
                t[2].parse().unwrap(),
                t[3..].iter().map(|x| x.parse().unwrap()).collect(),
            ))),
            Some(&"process") => ev.push(Err(t[1].parse().unwrap())),
            _ => {}
        }
    }
    q.run_host(48000.0, &ev)
        .0
        .into_iter()
        .map(|(ts, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match (x, m) {
                    (crate::control::TVal::F(f), CompatMode::Owl) => format!("{:.2}", f),
                    (crate::control::TVal::F(f), _) => format!("{}", f),
                    (crate::control::TVal::Bang, _) => "bang".into(),
                    (crate::control::TVal::S(s), _) => s.clone(),
                })
                .collect();
            format!(
                "[@ {:.3}] {}: {}",
                ts as f64 * 1000.0 / 48000.0,
                l,
                s.join(" ")
            )
        })
        .collect()
}

/// Each `powlm` probe (`harness/testdata/owl-midi/`, every class with and without a channel argument, channels that
/// match and that do not, the channel outlet) in both modes: owl mode's trace is the owl oracle's
/// (`<probe>.owl.golden.txt`, the fork's build of the probe), hvcc mode's mainline hvcc's (`<probe>.hvcc.golden.txt`),
/// line for line; the two differ on every probe. Needs `build_queue::bq_host_targets` to start each host receiver's
/// targets at [`midi_host_min_floats`]: until it does, owl mode refuses the fork's bodies (a `\$3` past a 1-float
/// host message).
#[test]
#[ignore = "needs bq_host_targets to call midi_host_min_floats (a build_queue.rs hunk)"]
fn probes_match_the_owl_oracle_and_hvcc() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../harness/testdata/owl-midi"
    );
    for name in PROBES {
        let f = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}/{name}.{ext}")).unwrap();
        let (pd, ev) = (f("pd"), f("events.txt"));
        let owl = probe_trace(&pd, CompatMode::Owl, &ev);
        let hv = probe_trace(&pd, CompatMode::Hvcc, &ev);
        assert_eq!(
            owl,
            f("owl.golden.txt").lines().collect::<Vec<_>>(),
            "{name} owl"
        );
        assert_eq!(
            hv,
            f("hvcc.golden.txt").lines().collect::<Vec<_>>(),
            "{name} hvcc"
        );
        assert_ne!(owl, hv, "{name}");
    }
}
