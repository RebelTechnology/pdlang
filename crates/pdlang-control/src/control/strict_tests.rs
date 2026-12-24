use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use crate::pdparse::CompatMode;
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

const CHAIN: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 5;\n\
                         #X obj 10 50 print out;\n";
const CHAIN_CONN: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
const SIG: &str = "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 50 dac~;\n";
const SIG_CONN: &str = "#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

fn chk(head: &str, extra: &str, conn: &str) -> Result<(), Diag> {
    check_lowered_classes(&parse_patch(&format!("{}{}\n{}", head, extra, conn)).expect("parses"))
}

#[test]
fn b50_hvcc_known_but_not_lowered_names_hvcc_class() {
    for (extra, src) in [
        ("#X obj 100 100 tabread tt;", "libs/pd/tabread"),
        // `snapshot~` is lowered (timed path). `bang~` is lowered in hvcc mode on the run-time queue.
        // Control `expr` is lowered, hvcc-mode `expr~` too;
        // `adc~` outside the ctx ABI is still hvcc-known only.
        ("#X obj 100 100 adc~;", "PdParser.__PD_CLASSES"),
        ("#X obj 100 100 lorenz~;", "libs/heavy/lorenz~"),
    ] {
        let e = chk(SIG, extra, SIG_CONN).unwrap_err();
        assert!(
            e.text().contains("hvcc knows the class (") && e.text().contains(src),
            "{} -> {}",
            extra,
            e
        );
        assert!(!e.text().contains(HVCC_REJECTS), "{}", e);
    }
    // A GUI atom record and an unknown record.
    let e = chk(SIG, "#X floatatom 100 100 5 0 0 0 - - -;", SIG_CONN).unwrap_err();
    assert!(
        e.text().contains("the `#X floatatom` record") && e.text().contains("libs/pd/floatatom.pd"),
        "{}",
        e
    );
    let e = chk(SIG, "#X scalar 100 100;", SIG_CONN).unwrap_err();
    assert!(
        e.text().contains("the `#X scalar` record") && e.text().contains(HVCC_REJECTS),
        "{}",
        e
    );
    // Named GUI objects: pdlang lowers bng / tgl only without names.
    let e = chk(
        SIG,
        "#X obj 50 70 bng 15 250 50 0 snd empty empty 17 7 0 10 -262144 -1 -1;",
        SIG_CONN,
    )
    .unwrap_err();
    assert!(
        e.text().contains("a `bng` with a send / receive name"),
        "{}",
        e
    );
    let e = chk(
        SIG,
        "#X obj 50 70 tgl 15 0 empty rcv empty 17 7 0 10 -262144 -1 -1 0 1;",
        SIG_CONN,
    )
    .unwrap_err();
    assert!(
        e.text().contains("a `tgl` with a send / receive name"),
        "{}",
        e
    );
}

/// hvcc mode lowers cyclone's `bitsafe~` in both spellings, connected or not; libpd and pdlang mode keep it refused with
/// the hvcc-known text (vanilla Pd has no `bitsafe~`).
#[test]
fn bitsafe_lowered_in_hvcc_mode_only() {
    for name in ["bitsafe~", "cyclone/bitsafe~"] {
        let box_ = format!("#X obj 100 100 {};", name);
        assert_eq!(chk(SIG, &box_, SIG_CONN), Ok(()), "{}", name);
        // Connected between the oscillator and the dac (nodes 0 -> 2 -> 1).
        let conn = "#X connect 0 0 2 0;\n#X connect 2 0 1 0;\n#X connect 2 0 1 1;\n";
        assert_eq!(chk(SIG, &box_, conn), Ok(()), "{}", name);
        for mode in [
            crate::pdparse::CompatMode::Libpd,
            crate::pdparse::CompatMode::Pdlang,
        ] {
            let mut p =
                crate::pdparse::parse_patch(&format!("{}{}\n{}", SIG, box_, conn)).expect("parses");
            p.compat = mode;
            let e = check_lowered_classes(&p).unwrap_err();
            assert!(
                e.text().contains(&format!(
                    "class `{}` is not lowered by pdlang: it is not a vanilla Pd class",
                    name
                )),
                "{:?} {} -> {}",
                mode,
                name,
                e
            );
        }
    }
    assert!(
        super::classes::is_hv_bitsafe_class("bitsafe~")
            && super::classes::is_hv_bitsafe_class("cyclone/bitsafe~")
    );
    for other in [
        "bitsafe",
        "else/bitsafe~",
        "cyclone/cyclone/bitsafe~",
        "Bitsafe~",
        "sinx~",
    ] {
        assert!(!super::classes::is_hv_bitsafe_class(other), "{}", other);
    }
}

#[test]
fn b50_neutral_and_lowered_boxes_stay_accepted() {
    for extra in [
        "#X obj 50 70 declare -path abs;",
        "#X obj 50 70 cnv 15 100 60 empty empty empty 20 12 0 14 -233017 -66577 0;",
        "#X obj 50 70 block~ 64;",
        "#X obj 50 70 table tt 10;",
        "#X obj 50 70;",
        "#X text 50 70 a comment;",
        "#X obj 50 70 metro 100;",
        "#X obj 50 70 osc~ 3;",
        "#X obj 50 70 s foo;",
        "#X obj 50 70 3.5;",
        "#X obj 50 70 bng 15 250 50 0 empty empty empty 17 7 0 10 -262144 -1 -1;",
    ] {
        assert_eq!(chk(CHAIN, extra, CHAIN_CONN), Ok(()), "{}", extra);
        assert_eq!(chk(SIG, extra, SIG_CONN), Ok(()), "{}", extra);
    }
    // Neutral only while unconnected; a `table` needs its name (PdTableObject errors).
    let e = chk(
        CHAIN,
        "#X obj 50 70 declare;",
        &format!("{}#X connect 1 0 3 0;\n", CHAIN_CONN),
    )
    .unwrap_err();
    assert!(e.text().contains("except as an unconnected box"), "{}", e);
    let e = chk(SIG, "#X obj 50 70 table;", SIG_CONN).unwrap_err();
    assert!(
        e.text()
            .contains("except as an unconnected box with a name"),
        "{}",
        e
    );
    // An empty box WITH a connection is not hvcc's null-object comment.
    let e = chk(
        CHAIN,
        "#X obj 50 70;",
        &format!("{}#X connect 1 0 3 0;\n", CHAIN_CONN),
    )
    .unwrap_err();
    assert!(e.text().contains("an empty box with a connection"), "{}", e);
}

#[test]
fn b50_lowered_names_are_hvcc_classes() {
    for c in LOWERED_SIGNAL.iter().chain(LOWERED_CONTROL) {
        if c.starts_with("@hv_obj ") {
            continue;
        }
        assert!(hvcc_class_source(c).is_some(), "{} is not an hvcc class", c);
    }
    assert_eq!(hvcc_class_source("foobarxyz"), None);
    assert_eq!(hvcc_class_source("else/sinh~"), None);
    assert!(hvcc_class_source("else/knob").is_some());
}

/// The directory `$PDLANG_HVCC_SRC/<sub>` of the hvcc checkout, `None` when the variable is unset or names no such
/// directory.
fn hvcc_dir(sub: &str) -> Option<String> {
    let p = format!("{}/{sub}", std::env::var("PDLANG_HVCC_SRC").ok()?);
    std::path::Path::new(&p).is_dir().then_some(p)
}

/// The embedded hvcc lists equal the pinned checkout's library directories.
#[test]
fn hvcc_class_list_matches_checkout() {
    let Some(root) = hvcc_dir("hvcc/interpreters/pd2hv/libs") else {
        return; // no checkout mounted: nothing to compare (the list is quoted in the evidence)
    };
    for (dir, names) in HVCC_CLASSES_LIBS {
        let ext = if *dir == "heavy_converted" {
            ".hv.json"
        } else {
            ".pd"
        };
        let mut got: Vec<String> = std::fs::read_dir(format!("{}/{}", root, dir))
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|f| f.strip_suffix(ext).map(str::to_string))
            .collect();
        got.sort();
        let mut want: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(got, want, "libs/{}", dir);
    }
}

const EV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn metro_pipe(period: &str, pipe: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro {};\n\
             #X obj 10 70 pipe {};\n#X obj 10 100 print p;\n#X connect 0 0 1 0;\n\
             #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        period, pipe
    )
}

/// A plan the bound rules prove without hvcc mode's capped pool, else the 8-slot refusal of its first capped delay
/// (the refusal hvcc mode gives where no capped pool is allowed, `QDelay::silent_cap`): these tests pin the rules.
fn proven(q: QueuePlan) -> Result<QueuePlan, Diag> {
    match q.delays.iter().find(|d| d.silent_cap.is_some()) {
        Some(d) => Err(diag!(
            "control: `{}` (node {}): {}",
            d.silent_cap.as_deref().unwrap_or_default(),
            d.origin,
            QUEUE_SLOTS_REFUSAL
        )),
        None => Ok(q),
    }
}

/// The proven pending bound of the `__delay` that belongs to user node `origin`.
fn pipe_bound(pd: &str, origin: usize) -> Result<u32, String> {
    let q = proven(
        ControlPlan::build(&parse_patch(pd).expect("parses"))?
            .expect("plan")
            .queue
            .expect("queue plan"),
    )?;
    Ok(q.delays
        .iter()
        .find(|d| d.origin == NodeId::from_untyped(origin))
        .expect("pipe delay")
        .bound)
}

/// A pipe fed by a constant-period metro gets the timing bound
/// c0 + c * (max(0, ceil(2 x / p) - 1) + 1) (x pipe ms, p metro ms).
#[test]
fn b48_timing_bound_metro_fed_pipe() {
    // q46_r02: metro 5 -> pipe 2: c0 = 1 (the start's immediate tick), window 1.
    assert_eq!(pipe_bound(&metro_pipe("5", "2"), 2), Ok(2));
    // pipe 8 behind metro 4 (probe p48d's shape): ceil(4.00005) = 5 -> 1 + 5.
    assert_eq!(pipe_bound(&metro_pipe("4", "8"), 2), Ok(6));
    // pipe 0: window 1.
    assert_eq!(pipe_bound(&metro_pipe("5", "0"), 2), Ok(2));
    // pipe 9 behind metro 2 (row s48_r10): 1 + 9 > 8 -> the counting refusal.
    let e = pipe_bound(&metro_pipe("2", "9"), 2).unwrap_err();
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    // A metro period written at run time (row s48_r11): not a constant period.
    let r11 = std::fs::read_to_string(format!(
        "{}/testdata/ctlstrict/herr/s48_r11_pipe_metro_period_changed.pd",
        env!("CARGO_MANIFEST_DIR")
    ));
    // It is not the timing bound's, but Rule R bounds it: pipe 2 ms vs the periods 5 ms
    // (loadbang) and 3 ms (the del's message), ratio 2/3 >= 1/2 -> c0 + 2c = 3.
    if let Ok(pd) = r11 {
        assert_eq!(pipe_bound(&pd, 2), Ok(3));
    }
    // A pipe fed by TWO metros is not fed by one constant-period delay.
    let two = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 5;\n\
                   #X obj 10 70 pipe 2;\n#X obj 10 100 print p;\n#X obj 60 40 metro 3;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                   #X connect 0 0 4 0;\n#X connect 4 0 2 0;\n";
    assert!(pipe_bound(two, 2)
        .unwrap_err()
        .contains(QUEUE_SLOTS_REFUSAL));
}

fn fm11_probe(stem: &str) -> Option<String> {
    std::fs::read_to_string(format!(
        "{}/testdata/fm11/probes/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        stem
    ))
    .ok()
}

/// Rule R and Rule P on their probes (DESIGN-control-runtime section 40).
#[test]
fn b77_rule_r_and_p_probe_bounds() {
    // p75a: pipe 4 ms behind a metro whose period goes 10 -> 12 ms at run time: ratio 0.4 < 1/2 (strict),
    // c0 = c = 3 -> 6.
    if let Some(pd) = fm11_probe("p75a_metro_pipe_burst3_period_changed") {
        assert_eq!(pipe_bound(&pd, 7), Ok(6));
    }
    // p75b: an exclusive spigot pair in front of the pipe: 4 messages per tick on one path (8 path-insensitive),
    // the timing bound's window 1 -> c0 + c = 8.
    if let Some(pd) = fm11_probe("p75b_pair_gated_pipe") {
        assert_eq!(pipe_bound(&pd, 18), Ok(8));
    }
    // p75c: pipe = t / 4 and metro period = t from one run-time value: strict, 1 + 1.
    if let Some(pd) = fm11_probe("p75c_runtime_tempo_pipe_metro") {
        assert_eq!(pipe_bound(&pd, 5), Ok(2));
    }
    // n75: pipe = 10 t: hvcc's 9th message aborts; still refused.
    if let Some(pd) = fm11_probe("n75_tempo_pipe_ten_periods") {
        let e = pipe_bound(&pd, 5).unwrap_err();
        assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    }
}

/// Rule R's arithmetic (docs/DESIGN-control-runtime.md section 40, R3): with hvcc's exact conversions Dx = ms2samples(f32(t * s))
/// and Dm = (u32) fmaxf(0, fmaxf(f32(t * f32(f32(sr) / 1000)), 1)), Dx <= Dm for s <= 1 - 1e-5 and Dx < Dm for
/// s <= (1 - 1e-5) / 2, for every t and sr with t * sr / 1000 < 2^32 (the C conversions' defined range).
#[test]
fn b77_rule_r_relation_brute_force() {
    let srs = [
        1.0f64, 7.0, 37.0, 1000.0, 8000.0, 11025.0, 22050.0, 32000.0, 44100.0, 48000.0, 88200.0,
        96000.0, 176400.0, 192000.0, 47999.0, 44099.5,
    ];
    let scales = [
        1.0f64 / 8.0,
        0.25,
        (1.0 - REL_MARGIN) / 2.0,
        0.75,
        1.0 - REL_MARGIN,
    ];
    let mut ts: Vec<f32> = vec![
        -1.0e9,
        -1.0,
        -0.0,
        0.0,
        f32::NAN,
        1.0e-30,
        1.0e-3,
        0.02,
        0.5,
        1.0,
        3.0,
    ];
    let mut t = 0.001f32;
    while t < 4.0e7 {
        ts.push(t);
        ts.push(f32::from_bits(t.to_bits() + 1));
        t *= 1.37;
    }
    for t in 1..2000 {
        ts.push(t as f32 * 0.25);
    }
    for sr in srs {
        let s = (sr as f32) / 1000.0f32; // f32(f32(sr) / 1000), metro.pd's [samplerate~] [/ 1000]
        for &t in &ts {
            let p = t * s;
            let dm_f = p.max(1.0).max(0.0); // [max 1] then hv_max_f(0, .) (fmaxf: NaN -> the other)
            if dm_f.is_nan() || dm_f >= 4294967296.0 {
                continue; // outside the defined conversion range (C UB in hvcc)
            }
            let dm = dm_f as u32;
            for &sc in &scales {
                let ms = if sc == 0.25 {
                    t / 4.0
                } else if sc == 1.0 / 8.0 {
                    t / 8.0
                } else {
                    t * sc as f32
                };
                let dx = ms2samples(ms, sr);
                assert!(
                    dx <= dm,
                    "sr {} t {} scale {}: Dx {} > Dm {}",
                    sr,
                    t,
                    sc,
                    dx,
                    dm
                );
                if sc <= (1.0 - REL_MARGIN) / 2.0 {
                    assert!(
                        dx < dm,
                        "sr {} t {} scale {}: Dx {} >= Dm {} (strict)",
                        sr,
                        t,
                        sc,
                        dx,
                        dm
                    );
                }
            }
        }
    }
}

/// Rule R refuses a run-time pipe delay the metro period does not follow, and a metro period written in ms.
#[test]
fn b77_rule_r_needs_both_delays_from_one_value() {
    // A `del 1` sets the PIPE's delay from a counter (t / 4) while the metro keeps its constant 8 ms: the pipe can
    // grow past any period (refused).
    let only_x = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n\
                      #X obj 10 80 metro 8;\n#X obj 10 150 pipe 2;\n#X obj 10 180 print P;\n\
                      #X obj 300 40 del 1;\n#X obj 300 70 metro 30;\n#X obj 300 100 f;\n#X obj 340 100 + 1;\n\
                      #X obj 300 130 * 200;\n#X obj 360 220 / 4;\n\
                      #X connect 0 0 1 0;\n#X connect 1 1 5 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                      #X connect 3 0 4 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n\
                      #X connect 8 0 7 1;\n#X connect 7 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 3 1;\n";
    let e = pipe_bound(only_x, 3).unwrap_err();
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    // The same value into the pipe (t / 4) and the metro period (t) is bounded (p75c's shape, here with `* 2`).
    let both = only_x.replace(
        "#X connect 10 0 3 1;\n",
        "#X connect 10 0 3 1;\n#X connect 9 0 2 1;\n",
    );
    assert_eq!(pipe_bound(&both, 3), Ok(2));
}

/// Rule P's pair proof: exclusive only for adjacent couples of never-both-nonzero values, nothing reading
/// either cell between the two halves, init values not both nonzero.
#[test]
fn b77_rule_p_exclusive_pairs_unit() {
    let gates: HashSet<CellId> = [0, 1, 2].into_iter().map(CellId::new).collect();
    let t = |body: Vec<QStmt>| QTarget {
        body,
        ..Default::default()
    };
    // (x == 0) != 0 into c0 and x != 0 into c1 from one local x = L0, a Let between: exclusive.
    let good = vec![
        QStmt::Let(0, QE::Load(CellId::new(2))),
        QStmt::Let(1, QE::Bin(BinOp::Eq, QV::L(0), QV::K(0.0))),
        QStmt::Let(2, QE::Bin(BinOp::Neq, QV::L(1), QV::K(0.0))),
        QStmt::Store(CellId::new(0), QV::L(2)),
        QStmt::Let(3, QE::Bin(BinOp::Neq, QV::L(0), QV::K(0.0))),
        QStmt::Store(CellId::new(1), QV::L(3)),
    ];
    let p = exclusive_pairs(&[t(good.clone())], &[1.0, 0.0, 0.0], &gates);
    assert_eq!(p.get(&CellId::new(0)), Some(&vec![CellId::new(1)]));
    // Both initially nonzero: not exclusive.
    assert!(exclusive_pairs(&[t(good.clone())], &[1.0, 1.0, 0.0], &gates).is_empty());
    // The constants 1 / 1: not exclusive; 0 / 1: exclusive.
    let k = |a: f32, b: f32| {
        vec![
            QStmt::Store(CellId::new(0), QV::K(a)),
            QStmt::Store(CellId::new(1), QV::K(b)),
        ]
    };
    assert!(exclusive_pairs(&[t(k(1.0, 1.0))], &[1.0, 0.0, 0.0], &gates).is_empty());
    assert!(!exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &gates).is_empty());
    // A load of a pair cell between the halves: not exclusive.
    let mut rd = k(0.0, 1.0);
    rd.insert(1, QStmt::Let(9, QE::Load(CellId::new(1))));
    assert!(exclusive_pairs(&[t(rd)], &[1.0, 0.0, 0.0], &gates).is_empty());
    // A lone store of one cell anywhere (another body): not exclusive.
    assert!(exclusive_pairs(
        &[
            t(k(0.0, 1.0)),
            t(vec![QStmt::Store(CellId::new(0), QV::K(1.0))])
        ],
        &[1.0, 0.0, 0.0],
        &gates
    )
    .is_empty());
    // A cell that is not an `__if` gate: never paired.
    let only01: HashSet<CellId> = [CellId::new(0)].into_iter().collect();
    assert!(exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &only01).is_empty());
    // The count: sibling Ifs on an exclusive pair, each with 3 Scheds -> 3 on one path (6 path-insensitive).
    let arm = || {
        vec![
            QStmt::Sched {
                delay: 0,
                target: 1,
                pay: vec![],
            };
            3
        ]
    };
    let body = vec![
        QStmt::Let(10, QE::Load(CellId::new(0))),
        QStmt::If(QCond::NonZero(QV::L(10)), arm(), vec![]),
        QStmt::Let(11, QE::Load(CellId::new(1))),
        QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
    ];
    let pairs = exclusive_pairs(&[t(k(0.0, 1.0))], &[1.0, 0.0, 0.0], &gates);
    assert_eq!(sched_count(&body, 0), 6);
    assert_eq!(sched_count_ps(&body, 0, &pairs), 3);
    // A store into the partner between the two Ifs: both may run.
    let mut b2 = body.clone();
    b2.insert(2, QStmt::Store(CellId::new(1), QV::K(1.0)));
    assert_eq!(sched_count_ps(&b2, 0, &pairs), 6);
    // Both locals loaded first; the else arm then stores the partner (l11 keeps the OLD value): on the then path
    // l11 = old c1 = 0 (skipped), on the else path the store's fact is not l11's (it may run): 3 either way.
    let b3 = vec![
        QStmt::Let(10, QE::Load(CellId::new(0))),
        QStmt::Let(11, QE::Load(CellId::new(1))),
        QStmt::If(
            QCond::NonZero(QV::L(10)),
            arm(),
            vec![QStmt::Store(CellId::new(1), QV::K(1.0))],
        ),
        QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
    ];
    assert_eq!(sched_count_ps(&b3, 0, &pairs), 3);
    // ... and with the then arm storing 1 into the partner after its Scheds, the second If may run: 6.
    let b4 = vec![
        QStmt::Let(10, QE::Load(CellId::new(0))),
        QStmt::If(
            QCond::NonZero(QV::L(10)),
            [arm(), vec![QStmt::Store(CellId::new(1), QV::K(1.0))]].concat(),
            vec![],
        ),
        QStmt::Let(11, QE::Load(CellId::new(1))),
        QStmt::If(QCond::NonZero(QV::L(11)), arm(), vec![]),
    ];
    assert_eq!(sched_count_ps(&b4, 0, &pairs), 6);
}

fn fm12_probe(stem: &str) -> Option<String> {
    std::fs::read_to_string(format!(
        "{}/crates/pdlang-control/testdata/fm12/probes/{}.pd",
        EV, stem
    ))
    .ok()
}

/// `pipe_bound` with Rule I's internal switch set for this test thread only.
fn pipe_bound_sw(pd: &str, origin: usize, on: bool) -> Result<u32, String> {
    RANGE_SWITCH_TEST.with(|c| c.set(Some(on)));
    let r = pipe_bound(pd, origin);
    RANGE_SWITCH_TEST.with(|c| c.set(None));
    r
}

/// The range contract is the DEFAULT; only `PDLANG_ASSUME_PARAM_RANGE=0` opts out.
#[test]
fn e1_range_contract_is_default() {
    assert!(range_switch_from(None), "unset = ON");
    assert!(range_switch_from(Some("1")));
    assert!(range_switch_from(Some("")));
    assert!(range_switch_from(Some("yes")));
    assert!(!range_switch_from(Some("0")), "0 = the internal opt-out");
    // with no per-thread override, a test thread sees the process default (the gates never set the variable)
    if std::env::var(ASSUME_PARAM_RANGE_ENV).is_err() {
        RANGE_SWITCH_TEST.with(|c| c.set(None));
        assert!(assume_param_range());
    }
}

/// The default (no per-thread override, variable unset) bounds the probes exactly as the switch ON did.
#[test]
fn e1_default_bounds_rule_i_probes() {
    if std::env::var(ASSUME_PARAM_RANGE_ENV).is_ok() {
        return;
    }
    for stem in [
        "p76a_param_pipe_delay",
        "p76b_param_metro_period",
        "p76c_two_params_pipe_metro",
    ] {
        if let Some(pd) = fm12_probe(stem) {
            RANGE_SWITCH_TEST.with(|c| c.set(None));
            assert_eq!(pipe_bound(&pd, 5), Ok(3), "{}", stem);
        }
    }
}

/// Rule I on its probes -- refused with the switch OFF, bounded ON
/// (section 41's window: x' / alpha 9 / 10, 8 / 10, 6 / 10 ms -> window 2 -> c0 + 2c = 3); the negative stays refused ON.
#[test]
fn b77_rule_i_probe_bounds() {
    for stem in [
        "p76a_param_pipe_delay",
        "p76b_param_metro_period",
        "p76c_two_params_pipe_metro",
    ] {
        if let Some(pd) = fm12_probe(stem) {
            let e = pipe_bound_sw(&pd, 5, false).unwrap_err();
            assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
            assert_eq!(pipe_bound_sw(&pd, 5, true), Ok(3), "{}", stem);
        }
    }
    if let Some(pd) = fm12_probe("n76_param_pipe_twenty_periods") {
        for on in [false, true] {
            let e = pipe_bound_sw(&pd, 5, on).unwrap_err();
            assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        }
    }
}

/// Rule I's seeds are ONLY declared parameter ranges: a pipe delay from an `@hv_event` receive (no range), or from
/// an in-patch counter (unbounded), stays refused with the switch ON; a pipe delay from a parameter whose range is
/// larger than the metro period allows (A * 100 ms behind metro 10: window 20) is refused too.
#[test]
fn b77_rule_i_needs_a_declared_range() {
    let shape = |recv: &str, scale: &str| {
        format!(
                "#N canvas 0 0 500 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X obj 10 70 f;\n\
                 #X obj 60 100 + 1;\n#X obj 10 100 t f f;\n#X obj 10 160 pipe 3;\n#X obj 10 190 print P;\n\
                 #X obj 150 10 {};\n#X obj 150 40 * {};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                 #X connect 2 0 4 0;\n#X connect 4 1 3 0;\n#X connect 3 0 2 1;\n#X connect 4 0 5 0;\n\
                 #X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 8 0 5 1;\n",
                recv, scale
            )
    };
    // In range: A * 4 ms (0..4 ms) behind metro 10: x' 4 / alpha 10 -> window 1 -> c0 + c = 2.
    assert_eq!(
        pipe_bound_sw(&shape("r A @hv_param 0 1 0", "4"), 5, true),
        Ok(2)
    );
    assert!(pipe_bound_sw(&shape("r A @hv_param 0 1 0", "4"), 5, false).is_err());
    // An @hv_event receive carries no range: TOP.
    let e = pipe_bound_sw(&shape("r A @hv_event", "4"), 5, true).unwrap_err();
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    // The range is used as declared: [0, 100] * 4 ms = 400 ms behind metro 10 -> window 80 -> refused.
    let e = pipe_bound_sw(&shape("r A @hv_param 0 100 0", "4"), 5, true).unwrap_err();
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
    // A pipe delay from the metro's own counter (no host value): unbounded -> refused ON.
    let counter = "#N canvas 0 0 500 400 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 metro 10;\n#X obj 10 70 f;\n\
                       #X obj 60 100 + 1;\n#X obj 10 100 t f f f;\n#X obj 10 160 pipe 3;\n#X obj 10 190 print P;\n\
                       #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n#X connect 4 2 3 0;\n\
                       #X connect 3 0 2 1;\n#X connect 4 1 5 1;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n";
    let e = pipe_bound_sw(counter, 5, true).unwrap_err();
    assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}", e);
}

/// Rule I's interval transfer functions are SOUND for rt_binop (hvcc's f32 semantics): for every op and every
/// pair of f32 values drawn from two intervals (corners, interior points, zeros, infinities), rt_binop's result
/// lies in the computed interval, or is NaN with the interval's `nan` set. Counts every checked pair.
#[test]
fn b77_rule_i_interval_soundness_brute_force() {
    let ivs: Vec<(f32, f32)> = vec![
        (0.0, 1.0),
        (-1.0, 1.0),
        (-3.5, -0.25),
        (0.5, 20.0),
        (250.0, 550.0),
        (1e-30, 1e-20),
        (-1e30, 1e30),
        (3.0e38, f32::MAX),
        (f32::NEG_INFINITY, 0.0),
        (0.0, f32::INFINITY),
        (f32::NEG_INFINITY, f32::INFINITY),
        (7.0, 7.0),
        (-0.0, 0.0),
    ];
    let pts = |lo: f32, hi: f32| -> Vec<f32> {
        let mut v = vec![lo, hi];
        for k in 1..8 {
            let t = k as f64 / 8.0;
            let m = (lo as f64) * (1.0 - t) + (hi as f64) * t;
            if m.is_finite() {
                v.push(m as f32);
            }
        }
        for z in [0.0f32, -0.0, 1.0, -1.0, 1e-38, 3.4e38] {
            if lo <= z && z <= hi {
                v.push(z);
            }
        }
        v.retain(|x| *x >= lo && *x <= hi);
        v
    };
    let ops = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Max,
        BinOp::Min,
        BinOp::Lt,
        BinOp::Gte,
        BinOp::Eq,
        BinOp::Neq,
    ];
    let mut n = 0u64;
    for op in ops {
        for &(alo, ahi) in &ivs {
            for &(blo, bhi) in &ivs {
                for nan_a in [false, true] {
                    let ia = Iv {
                        lo: alo as f64,
                        hi: ahi as f64,
                        nan: nan_a,
                    };
                    let ib = Iv {
                        lo: blo as f64,
                        hi: bhi as f64,
                        nan: false,
                    };
                    let r = Iv::bin(op, &ia, &ib);
                    let mut xs = pts(alo, ahi);
                    if nan_a {
                        xs.push(f32::NAN);
                    }
                    for &x in &xs {
                        for &y in &pts(blo, bhi) {
                            let z = rt_binop(op, x, y);
                            n += 1;
                            if z.is_nan() {
                                assert!(
                                    r.nan,
                                    "{:?} {} {} -> NaN not covered by {:?}",
                                    op, x, y, r
                                );
                            } else {
                                assert!(
                                    r.lo <= z as f64 && z as f64 <= r.hi,
                                    "{:?} {} {} -> {} not in {:?}",
                                    op,
                                    x,
                                    y,
                                    z,
                                    r
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(n > 100_000, "checked {} pairs", n);
}

fn fm13_probe(stem: &str) -> Option<String> {
    std::fs::read_to_string(format!(
        "{}/testdata/fm13/probes/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        stem
    ))
    .ok()
}

/// The queue plan with Rule I / T's internal switch set for this test thread only.
fn qplan_sw(pd: &str, on: bool) -> Result<QueuePlan, Diag> {
    RANGE_SWITCH_TEST.with(|c| c.set(Some(on)));
    let r = ControlPlan::build(&parse_patch(pd).expect("parses"))
        .and_then(|p| proven(p.expect("plan").queue.expect("queue plan")));
    RANGE_SWITCH_TEST.with(|c| c.set(None));
    r
}

/// Rule T on its probes (docs/DESIGN-control-runtime.md section 42): refused OFF; ON p77a (T1: a
/// restartable del, 30 ms vs pipe 50) bound 2, p77b (T2: a timer quotient / 4 sets the del, vs pipe 100) bound 3, both
/// plans record the sample-rate floor; the negative n77 (a pipe feeder that never clears) refused ON and OFF. A plan Rule I
/// admits (p76a) records no floor.
#[test]
fn b77_rule_t_probe_bounds() {
    for (stem, origin, b) in [
        ("p77a_restart_del_pipe", 11, 2),
        ("p77b_timer_del_pipe", 13, 3),
    ] {
        if let Some(pd) = fm13_probe(stem) {
            let e = pipe_bound_sw(&pd, origin, false).unwrap_err();
            assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
            assert_eq!(pipe_bound_sw(&pd, origin, true), Ok(b), "{}", stem);
            assert_eq!(
                qplan_sw(&pd, true).unwrap().sr_floor,
                Some(TIMED_SR_FLOOR_HZ),
                "{}",
                stem
            );
        }
    }
    if let Some(pd) = fm13_probe("n77_pipe_feeder_no_clear") {
        for on in [false, true] {
            let e = qplan_sw(&pd, on).unwrap_err();
            assert!(e.text().contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        }
    }
    if let Some(pd) = fm12_probe("p76a_param_pipe_delay") {
        assert_eq!(qplan_sw(&pd, true).unwrap().sr_floor, None);
    }
}

/// T1's walk: every Sched(d) needs a Clear(d) before it on its path (own bodies / target 0 start clear).
#[test]
fn b77_rule_t_restart_walk() {
    let sched = || QStmt::Sched {
        delay: 3,
        target: 1,
        pay: vec![],
    };
    let cond = || QCond::NonZero(QV::L(0));
    // clear then schedule, twice
    let ok = vec![QStmt::Clear(3), sched(), QStmt::Clear(3), sched()];
    assert_eq!(restart_walk(&ok, 3, false), Some(false));
    // a second Sched without a Clear between
    assert_eq!(
        restart_walk(&[QStmt::Clear(3), sched(), sched()], 3, false),
        None
    );
    // an unknown start (another body) needs the Clear; an own body starts clear
    assert_eq!(restart_walk(&[sched()], 3, false), None);
    assert_eq!(restart_walk(&[sched()], 3, true), Some(false));
    // a Clear in ONE arm only does not cover a Sched after the If
    let one_arm = vec![QStmt::If(cond(), vec![QStmt::Clear(3)], vec![]), sched()];
    assert_eq!(restart_walk(&one_arm, 3, false), None);
    let both = vec![
        QStmt::If(cond(), vec![QStmt::Clear(3)], vec![QStmt::Clear(3)]),
        sched(),
    ];
    assert_eq!(restart_walk(&both, 3, false), Some(false));
    // II's phoreo shape: If(spigot) { Clear; Sched } then Clear; Sched
    let phoreo = vec![
        QStmt::If(cond(), vec![QStmt::Clear(3), sched()], vec![]),
        QStmt::Clear(3),
        sched(),
    ];
    assert_eq!(restart_walk(&phoreo, 3, false), Some(false));
    // a flush of d, another delay's statements, a Call: refused / ignored as documented
    assert_eq!(restart_walk(&[QStmt::Flush(3)], 3, true), None);
    assert_eq!(
        restart_walk(
            &[QStmt::Sched {
                delay: 4,
                target: 1,
                pay: vec![]
            }],
            3,
            false
        ),
        Some(false)
    );
    assert_eq!(
        restart_walk(
            &[QStmt::Call {
                proc: 0,
                args: vec![]
            }],
            3,
            true
        ),
        None
    );
}

/// The pass-2 walk's constant decisions and point folds are exact for every covered value.
#[test]
fn b77_rule_t_decide_and_fold() {
    let mut loc: HashMap<u32, Iv> = HashMap::new();
    loc.insert(0, Iv::k(1.0));
    loc.insert(1, Iv::k(0.0));
    loc.insert(2, Iv::range(0.0, 1.0));
    loc.insert(3, Iv::TOP);
    loc.insert(4, Iv::range(2.0, 5.0));
    let one = 1.0f32.to_bits();
    let sym = 114691694u32;
    assert_eq!(decide_cond(&QCond::BitsEq(QV::L(0), one), &loc), Some(true));
    assert_eq!(
        decide_cond(&QCond::BitsEq(QV::L(0), sym), &loc),
        Some(false)
    );
    // a zero point may be +0 or -0: equal to the bits of 0 is NOT decided, other hashes are false
    assert_eq!(decide_cond(&QCond::BitsEq(QV::L(1), 0), &loc), None);
    assert_eq!(
        decide_cond(&QCond::BitsEq(QV::L(1), 0x8000_0000), &loc),
        None
    );
    assert_eq!(
        decide_cond(&QCond::BitsEq(QV::L(1), one), &loc),
        Some(false)
    );
    // an interval: decided false only when the hash's float lies outside it
    assert_eq!(decide_cond(&QCond::BitsEq(QV::L(2), one), &loc), None);
    assert_eq!(
        decide_cond(&QCond::BitsEq(QV::L(4), one), &loc),
        Some(false)
    );
    assert_eq!(decide_cond(&QCond::BitsEq(QV::L(3), one), &loc), None);
    assert_eq!(decide_cond(&QCond::NonZero(QV::L(1)), &loc), Some(false));
    assert_eq!(decide_cond(&QCond::NonZero(QV::L(4)), &loc), Some(true));
    assert_eq!(decide_cond(&QCond::NonZero(QV::L(2)), &loc), None);
    assert_eq!(decide_cond(&QCond::NonZero(QV::L(3)), &loc), None);
    // point folds: exact (phoreo's (0 + 1) % 2), both zero signs tried; libm ops are not folded
    let f = fold_points(BinOp::ModBi, &QV::L(0), &QV::K(2.0), &loc).unwrap();
    assert_eq!((f.lo, f.hi, f.nan), (1.0, 1.0, false));
    let z = fold_points(BinOp::Div, &QV::K(1.0), &QV::L(1), &loc).unwrap();
    assert_eq!((z.lo, z.hi, z.nan), (0.0, 0.0, false));
    assert!(fold_points(BinOp::Add, &QV::L(2), &QV::K(1.0), &loc).is_none());
    assert!(fold_points(BinOp::Pow, &QV::L(0), &QV::K(2.0), &loc).is_none());
    let lt = fold_points(BinOp::Lt, &QV::L(1), &QV::L(0), &loc).unwrap();
    assert_eq!((lt.lo, lt.hi), (1.0, 1.0));
}

/// T2 + T3's arithmetic against hvcc's exact conversions, brute force over sr in [8 kHz,
/// 192 kHz]: (a) a metro period written as max(fl(B * S), 1) samples is >= floor(lo_B r (1 - 1e-5)); (b) for two
/// timestamps N >= T + Pmin below 2^32, hvcc's `timer` quotient ((float) N - (float) T) / ((float) sr / 1000) is >=
/// q_lo; (c) for M writes v >= v_lo and X delays x <= hi_x, floor(Dx / Dm) + 1 <= floor(rho) + 1 (the ratio at the
/// floor bounds every higher rate). Counts the checked cases.
#[test]
fn b77_rule_t_elapsed_and_window_brute_force() {
    let ms2s = |ms: f32, sr: f64| -> u64 { (ms.max(0.0) as f64 * sr / 1000.0) as u64 };
    let r_f = TIMED_SR_FLOOR_HZ / 1000.0;
    let mut n = 0u64;
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (lo_b, k) in [(250.0f64, 4.0f32), (200.0, 4.0), (100.0, 1.0), (40.0, 2.0)] {
        let q_lo = (lo_b * (1.0 - 1e-5) - 257.0 / r_f) * (1.0 - 1e-6);
        for i in 0..4000 {
            let sr = if i % 4 == 0 {
                [8000.0, 44100.0, 48000.0, 96000.0, 192000.0][i % 5]
            } else {
                8000.0 + (rnd() % 184_001) as f64
            };
            let srf = sr as f32;
            let s = srf / 1000.0;
            // (a) metro period samples
            let b = (lo_b as f32) * (1.0 + (rnd() % 1000) as f32 / 1000.0);
            let dp = (b * s).max(1.0).max(0.0) as u64;
            let pmin = (lo_b * (sr / 1000.0) * (1.0 - 1e-5)).floor() as u64;
            assert!(dp >= pmin.max(1), "sr {} B {}: {} < {}", sr, b, dp, pmin);
            n += 1;
            // (b) the timer quotient for timestamps Pmin apart, near 0 and near 2^32
            for base in [
                0u64,
                rnd() % (1 << 24),
                (1u64 << 32) - pmin - 1 - (rnd() % 1000),
            ] {
                let t = base;
                let nn = t + pmin;
                if nn >= 1 << 32 {
                    continue;
                }
                let e = (nn as u32) as f32 - (t as u32) as f32;
                let q = e / s;
                assert!(
                    q as f64 >= q_lo,
                    "sr {} T {} N {}: q {} < {}",
                    sr,
                    t,
                    nn,
                    q,
                    q_lo
                );
                // (c) the window: M's delay from that quotient / k, X up to hi_x
                let v = q / k;
                let v_lo = q_lo / k as f64;
                let hi_x = 137.5f64;
                let dm = ms2s(v, sr);
                let dx = ms2s(hi_x as f32, sr);
                let den = v_lo * r_f * (1.0 - 1e-9) - 1.0;
                if den >= 1.0 {
                    let rho = hi_x * r_f * (1.0 + 1e-9) / den;
                    assert!(dm >= 1, "sr {} v {}", sr, v);
                    assert!(
                        dx / dm <= rho.floor() as u64,
                        "sr {} dx {} dm {} rho {}",
                        sr,
                        dx,
                        dm,
                        rho
                    );
                }
                n += 1;
            }
        }
    }
    assert!(n > 40_000, "checked {}", n);
}

fn fm14_probe(stem: &str) -> Option<String> {
    std::fs::read_to_string(format!(
        "{}/testdata/fm14/probes/{}.pd",
        env!("CARGO_MANIFEST_DIR"),
        stem
    ))
    .ok()
}

/// T4 on its probes (docs/DESIGN-control-runtime.md section 43): refused OFF; ON p78a (the direct
/// `sel` gate: 5 dispatches per reset, 1 reset per 50 ms window -> ceil(10 / 4)) bound 3, p78b (swinger4's spigot
/// gate, R <= 8 from a host range -> ceil(16 / 4)) bound 4, both record the sample-rate floor (a metro spaces the resets);
/// the negative n78 (40 per burst, 10 pass the gate at one ts; hvcc aborts) and nj77 refused ON and OFF.
#[test]
fn b78_t4_probe_bounds() {
    for (stem, origin, b) in [
        ("p78a_burst_sel_pipe", 17, 3),
        ("p78b_burst_spigot_pipe", 22, 4),
    ] {
        if let Some(pd) = fm14_probe(stem) {
            let e = pipe_bound_sw(&pd, origin, false).unwrap_err();
            assert!(e.contains(QUEUE_SLOTS_REFUSAL), "{}: {}", stem, e);
            assert_eq!(pipe_bound_sw(&pd, origin, true), Ok(b), "{}", stem);
            assert_eq!(
                qplan_sw(&pd, true).unwrap().sr_floor,
                Some(TIMED_SR_FLOOR_HZ),
                "{}",
                stem
            );
        }
    }
    let nj77 = std::fs::read_to_string(format!(
        "{}/testdata/timer-pipe-probes/probes/nj77_ts0_timer_zero_del_burst.pd",
        env!("CARGO_MANIFEST_DIR")
    ))
    .ok();
    for pd in [fm14_probe("n78_burst_gate_overflow"), nj77]
        .into_iter()
        .flatten()
    {
        for on in [false, true] {
            let e = qplan_sw(&pd, on).unwrap_err();
            assert!(e.text().contains(QUEUE_SLOTS_REFUSAL), "{}", e);
        }
    }
}

/// T4.1's walk of one body (M = d1, X = d2): (error, re-arm witnesses, gate witnesses, most X scheds on a path).
#[allow(clippy::type_complexity)]
fn t4run(
    body: &[QStmt],
    tracked: &[u32],
    pairs: &HashMap<CellId, Vec<CellId>>,
) -> (
    Option<String>,
    Vec<Option<(CellId, f64)>>,
    Vec<Option<(CellId, i32, i32)>>,
    u32,
) {
    let iv = HashMap::new();
    let mut w = T4Walk {
        x: 2,
        m: 1,
        tracked: tracked.iter().map(|c| CellId::new(*c)).collect(),
        iv: &iv,
        pairs,
        loc: HashMap::new(),
        rearm: Vec::new(),
        xw: Vec::new(),
        err: None,
    };
    let sts = w.walk(body, vec![T4St::new()]);
    let sx = sts.iter().map(|s| s.sx).max().unwrap_or(0);
    (w.err, w.rearm, w.xw, sx)
}

/// T4.1: the re-arm guard and the gate are recognised in phoreo's / swinger4's IR shapes (the direct `sel` form and
/// the spigot-cell form), an unwitnessed Sched(X) is reported as such, a phase compared with a value it cannot hold
/// is an unreachable arm, the enforcing pass refuses a second increment on one path, and Rule P's exclusive pairs
/// keep two sibling gated copies off one path.
#[test]
fn b78_t4_walk_gate_and_rearm() {
    let l = QV::L;
    let k = QV::K;
    let sched = |d: u32| QStmt::Sched {
        delay: d,
        target: 1,
        pay: vec![],
    };
    let h3 = 3.0f32.to_bits();
    // phoreo: C = c10, R = 5; swinger: G = c11, m = 4
    let head = vec![
        QStmt::Let(0, QE::Load(CellId::new(10))),
        QStmt::Let(1, QE::Bin(BinOp::Add, l(0), k(1.0))),
        QStmt::Store(CellId::new(10), l(1)),
        QStmt::Let(2, QE::Bin(BinOp::Lte, l(1), k(5.0))),
        QStmt::Let(3, QE::Bin(BinOp::Neq, l(2), k(0.0))),
        QStmt::Store(CellId::new(12), l(3)),
        QStmt::Let(4, QE::Load(CellId::new(12))),
        QStmt::If(
            QCond::NonZero(l(4)),
            vec![QStmt::Clear(1), sched(1)],
            vec![],
        ),
        QStmt::Let(5, QE::Load(CellId::new(11))),
        QStmt::Let(6, QE::Bin(BinOp::Add, l(5), k(1.0))),
        QStmt::Store(CellId::new(11), l(6)),
        QStmt::Let(7, QE::Bin(BinOp::ModBi, l(6), k(4.0))),
    ];
    let np = HashMap::new();
    // the direct form: If BitsEq(phase, 3.0f) { Sched(X) }
    let mut direct = head.clone();
    direct.push(QStmt::If(QCond::BitsEq(l(7), h3), vec![sched(2)], vec![]));
    // (a witness is recorded per path-state that reaches the Sched: the re-arm If leaves two states here)
    let all = |v: &[Option<(CellId, i32, i32)>], w: Option<(CellId, i32, i32)>| {
        !v.is_empty() && v.iter().all(|x| *x == w)
    };
    let (e, re, xw, sx) = t4run(&direct, &[10, 11], &np);
    assert_eq!(e, None);
    assert_eq!(re, vec![Some((CellId::new(10), 5.0))]);
    assert!(all(&xw, Some((CellId::new(11), 4, 3))), "{:?}", xw);
    assert_eq!(sx, 1);
    // swinger4's spigot form: sel 3 stores the two spigot cells, a later If on one of them sends
    let mut spig = head.clone();
    spig.push(QStmt::If(
        QCond::BitsEq(l(7), 114691694),
        vec![],
        vec![QStmt::If(
            QCond::BitsEq(l(7), h3),
            vec![
                QStmt::Store(CellId::new(13), k(0.0)),
                QStmt::Store(CellId::new(14), k(1.0)),
            ],
            vec![
                QStmt::Store(CellId::new(13), k(1.0)),
                QStmt::Store(CellId::new(14), k(0.0)),
            ],
        )],
    ));
    spig.push(QStmt::Let(8, QE::Load(CellId::new(14))));
    spig.push(QStmt::If(QCond::NonZero(l(8)), vec![sched(2)], vec![]));
    let (e, re, xw, sx) = t4run(&spig, &[10, 11], &np);
    assert_eq!(e, None);
    assert_eq!(re, vec![Some((CellId::new(10), 5.0))]);
    assert!(all(&xw, Some((CellId::new(11), 4, 3))), "{:?}", xw);
    assert_eq!(sx, 1);
    // a Sched(X) on the MISS arm has no witness
    let mut miss = head.clone();
    miss.push(QStmt::If(QCond::BitsEq(l(7), h3), vec![], vec![sched(2)]));
    assert!(all(&t4run(&miss, &[], &np).2, None));
    // a phase never equals 5.0f (|5| >= 4): that arm is unreachable, its Sched never counted
    let mut never = head.clone();
    never.push(QStmt::If(
        QCond::BitsEq(l(7), 5.0f32.to_bits()),
        vec![sched(2)],
        vec![],
    ));
    let (_, _, xw, sx) = t4run(&never, &[], &np);
    assert!(xw.is_empty());
    assert_eq!(sx, 0);
    // a re-arm without the guard
    let bare = vec![QStmt::Clear(1), sched(1)];
    assert_eq!(t4run(&bare, &[], &np).1, vec![None]);
    // the enforcing pass: a second increment of G on one path
    let mut twice = direct.clone();
    twice.push(QStmt::Let(9, QE::Load(CellId::new(11))));
    twice.push(QStmt::Let(15, QE::Bin(BinOp::Add, l(9), k(1.0))));
    twice.push(QStmt::Store(CellId::new(11), l(15)));
    assert!(t4run(&twice, &[10, 11], &np).0.is_some());
    // a store of the counter that is not its increment
    let mut other = direct.clone();
    other.push(QStmt::Store(CellId::new(10), k(0.0)));
    assert!(t4run(&other, &[10, 11], &np).0.is_some());
    // two sibling copies of the gated swinger behind an EXCLUSIVE pair (c20, c21): one per path with Rule P's pairs
    let copy = |base: u32| -> Vec<QStmt> {
        vec![
            QStmt::Let(base, QE::Load(CellId::new(11))),
            QStmt::Let(base + 1, QE::Bin(BinOp::Add, l(base), k(1.0))),
            QStmt::Store(CellId::new(11), l(base + 1)),
            QStmt::Let(base + 2, QE::Bin(BinOp::ModBi, l(base + 1), k(4.0))),
            QStmt::If(QCond::BitsEq(l(base + 2), h3), vec![sched(2)], vec![]),
        ]
    };
    let sib = vec![
        QStmt::Let(30, QE::Load(CellId::new(20))),
        QStmt::If(QCond::NonZero(l(30)), copy(40), vec![]),
        QStmt::Let(31, QE::Load(CellId::new(21))),
        QStmt::If(QCond::NonZero(l(31)), copy(50), vec![]),
    ];
    let pairs: HashMap<CellId, Vec<CellId>> = [(20, 21), (21, 20)]
        .map(|(a, b)| (CellId::new(a), vec![CellId::new(b)]))
        .into();
    let (e, _, xw, sx) = t4run(&sib, &[11], &pairs);
    assert_eq!(e, None);
    assert!(all(&xw, Some((CellId::new(11), 4, 3))), "{:?}", xw);
    assert_eq!(sx, 1);
    // without the pair facts both copies may run on one path: a second increment, refused
    assert!(t4run(&sib, &[11], &np).0.is_some());
}

/// T4.2: a reset body stores integral constants into the counter before every Sched(M) on its path.
#[test]
fn b78_t4_reset_walk() {
    let sched = || QStmt::Sched {
        delay: 1,
        target: 1,
        pay: vec![],
    };
    let c = || QCond::NonZero(QV::L(0));
    let phoreo = vec![
        QStmt::Store(CellId::new(10), QV::K(0.0)),
        QStmt::Store(CellId::new(10), QV::K(1.0)),
        QStmt::If(c(), vec![QStmt::Clear(1), sched()], vec![]),
        QStmt::Clear(1),
        sched(),
    ];
    assert_eq!(
        t4_reset_walk(&phoreo, CellId::new(10), 1, None),
        Ok(Some((1.0, 1.0, true)))
    );
    assert!(t4_reset_walk(&[sched()], CellId::new(10), 1, None).is_err());
    assert!(t4_reset_walk(
        &[QStmt::Store(CellId::new(10), QV::L(3))],
        CellId::new(10),
        1,
        None
    )
    .is_err());
    assert!(t4_reset_walk(
        &[QStmt::Store(CellId::new(10), QV::K(0.5))],
        CellId::new(10),
        1,
        None
    )
    .is_err());
    let one_arm = vec![
        QStmt::If(c(), vec![QStmt::Store(CellId::new(10), QV::K(3.0))], vec![]),
        sched(),
    ];
    assert!(t4_reset_walk(&one_arm, CellId::new(10), 1, None).is_err());
    let both = vec![
        QStmt::If(
            c(),
            vec![QStmt::Store(CellId::new(10), QV::K(2.0))],
            vec![QStmt::Store(CellId::new(10), QV::K(5.0))],
        ),
        sched(),
    ];
    assert_eq!(
        t4_reset_walk(&both, CellId::new(10), 1, None),
        Ok(Some((2.0, 5.0, true)))
    );
    // a path that stores without scheduling is still a reset (its value counts), a body without either is none
    let store_only = vec![QStmt::If(
        c(),
        vec![QStmt::Store(CellId::new(10), QV::K(4.0))],
        vec![],
    )];
    assert_eq!(
        t4_reset_walk(&store_only, CellId::new(10), 1, None),
        Ok(Some((4.0, 4.0, false)))
    );
    assert_eq!(
        t4_reset_walk(&[QStmt::Clear(1)], CellId::new(10), 1, None),
        Ok(None)
    );
}

/// T4.5 / T4.4 by brute force: (a) among k consecutive f32 increments of a counter (hvcc's `+ 1`, saturating at
/// 2^24) at most ceil(k / |m|) give ModBi(g, m) with v's bits, for every m, v and start T4 accepts (it refuses a
/// (m, v) a saturated counter would hit); (b) a random schedule of resets (at ts 0, then >= Pmin apart) and of at
/// most J dispatches between two resets never puts more than (floor(W / Pmin) + 2) J dispatches in a closed window
/// of W samples. Counts the checked cases.
#[test]
fn b78_t4_counting_brute_force() {
    let mut n = 0u64;
    for m in [2i32, 3, 4, 5, 7, 8, -4] {
        for v in -(m.abs() - 1)..m.abs() {
            if rt_binop(BinOp::ModBi, 16777216.0, m as f32).to_bits() == (v as f32).to_bits() {
                continue; // T4 refuses this gate
            }
            let starts: Vec<f32> = (-40..40)
                .map(|x| x as f32)
                .chain((0..40).map(|x| 16777216.0 - x as f32))
                .collect();
            for g0 in starts {
                for kk in 1..=40u32 {
                    let mut g = g0;
                    let mut hits = 0u32;
                    for _ in 0..kk {
                        g += 1.0;
                        if rt_binop(BinOp::ModBi, g, m as f32).to_bits() == (v as f32).to_bits() {
                            hits += 1;
                        }
                    }
                    let cap = kk.div_ceil(m.unsigned_abs());
                    assert!(
                        hits <= cap,
                        "m {} v {} g0 {} k {}: {} hits > {}",
                        m,
                        v,
                        g0,
                        kk,
                        hits,
                        cap
                    );
                    n += 1;
                }
            }
        }
    }
    // (b) xorshift schedules
    let mut s: u64 = 0x9e3779b97f4a7c15;
    let mut rnd = |lim: u64| -> u64 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % lim.max(1)
    };
    for _ in 0..4000 {
        let pmin = 1 + rnd(3000);
        let w = rnd(3 * pmin);
        let j = 1 + rnd(20);
        let mut resets = vec![0u64];
        while resets.len() < 12 {
            let last = *resets.last().unwrap();
            resets.push(last + pmin + rnd(2 * pmin));
        }
        let mut disp: Vec<u64> = Vec::new();
        for (i, r) in resets.iter().enumerate() {
            let end = resets.get(i + 1).cloned().unwrap_or(r + 4 * pmin);
            let cnt = rnd(j + 1);
            let mut t = *r;
            for _ in 0..cnt {
                t += rnd(1 + (end - t) / 3);
                disp.push(t);
            }
        }
        disp.sort_unstable();
        let n_e = w / pmin + 1;
        let cap = (n_e + 1) * j;
        let mut lo = 0usize;
        for hi in 0..disp.len() {
            while disp[hi] - disp[lo] > w {
                lo += 1;
            }
            assert!((hi - lo + 1) as u64 <= cap, "W {} Pmin {} J {}", w, pmin, j);
        }
        n += 1;
    }
    assert!(n > 100_000, "checked {}", n);
}

/// The timing argument's window bound holds for every sr (brute force over the
/// exact hvcc sample arithmetic for the shapes above, sr 1 Hz .. 192 kHz).
#[test]
fn b48_window_holds_for_every_sample_rate() {
    for (p, x) in [
        (5.0f32, 2.0f32),
        (4.0, 8.0),
        (2.0, 7.0),
        (0.3, 1.0),
        (1000.0, 1500.0),
    ] {
        let alpha = p as f64 / 1000.0 * (1.0 - 1e-5);
        let xp = x as f64 / 1000.0 * (1.0 + 1e-6);
        let window = ((2.0 * xp / alpha).ceil() - 1.0).max(0.0) as u64 + 1;
        for sr in (1..=192_000u32).step_by(7) {
            let srf = sr as f32;
            // metro.pd: max(1, period * (sr / 1000)) -> (hv_uint32_t) fmaxf(0, v)
            let dm = (p * (srf / 1000.0)).max(1.0) as u64;
            let dx = ((x.max(0.0) as f64) * sr as f64 / 1000.0) as u64;
            assert!(
                dx / dm < window,
                "p {} x {} sr {}: {} / {} vs {}",
                p,
                x,
                sr,
                dx,
                dm,
                window
            );
        }
    }
}

/// The print label hvcc prints (its C string literal reading of the token).
#[test]
fn b51_print_labels() {
    for (tok, want) in [
        ("a b", Some("a b")),
        ("a  b", Some("a  b")),
        (" ab", Some(" ab")),
        ("a\\\\b", Some("a\\b")),
        ("a\"b", None),
        ("a\\,b", None),
        ("a\\;b", None),
        ("a\\$1", None),
        ("ab\\", None),
        ("ab\\\\", None),
        ("a$b", None),
    ] {
        assert_eq!(c_literal_label(tok).as_deref(), want, "{:?}", tok);
    }
    let n = |b: &str| Node {
        index: NodeId::new(2),
        kind: NodeKind::Object,
        name: "print".into(),
        args: vec![],
        body: vec![b.to_string()],
    };
    assert_eq!(print_label(&n("a b")), Ok("a b".to_string()));
    assert!(print_label(&n("a\\$1"))
        .unwrap_err()
        .text()
        .contains("print label `a\\$1`"));
}

/// hvcc mode lowers `samplerate~` (libs/pd/samplerate~.pd) on the run-time queue: a bang into it prints the run-time
/// `(float) sr` of `system`, at every sample rate (nothing is folded), and an unconnected one passes the class check.
/// The pd modes keep the class refused.
#[test]
fn samplerate_lowered_in_hvcc_mode() {
    let body = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 samplerate~;\n\
                #X obj 10 70 / 1000;\n#X obj 10 100 print K;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let p = parse_patch(body).expect("parses");
    let q = ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    for (sr, want) in [(44100.0, 44.1f32), (48000.0, 48.0), (96000.0, 96.0)] {
        let got = q.run(sr, 64);
        assert_eq!(got.len(), 1, "{:?}", got);
        let (t, label, atoms) = &got[0];
        assert_eq!((*t, label.as_str()), (0, "K"), "{:?}", got);
        assert!(
            matches!(atoms.as_slice(), [TVal::F(f)] if f.to_bits() == (sr as f32 / 1000.0f32).to_bits()),
            "sr {}: {:?} (want {})",
            sr,
            atoms,
            want
        );
    }
    assert!(chk(SIG, "#X obj 100 100 samplerate~;", SIG_CONN).is_ok());
    // The pd modes lower Pd's own `samplerate~` (samplerate.rs) once the front end's first rewrite has renamed the
    // box: the class check passes it and the plan is a queue plan printing the host's rate at each rate. A box that
    // was not renamed is not the lowered class there.
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = parse_patch(body).expect("parses");
        p.compat = mode;
        assert!(check_lowered_classes(&p).is_err(), "{:?}: raw box", mode);
        let d = desugar_gui(&p);
        assert!(check_lowered_classes(&d).is_ok(), "{:?}", mode);
        let q = ControlPlan::build(&d)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        for sr in [44100.0, 48000.0, 96000.0] {
            let got = q.run(sr, 64);
            assert!(
                matches!(got.as_slice(), [(0, l, a)] if l == "K"
                    && matches!(a.as_slice(), [TVal::F(f)] if f.to_bits() == (sr as f32 / 1000.0f32).to_bits())),
                "{:?} sr {}: {:?}",
                mode,
                sr,
                got
            );
        }
    }
}

/// hvcc mode lowers `bang~` (libs/pd/bang~.pd: `[loadbang]` and `[r __hv_bang~]` into its outlet) on the run-time
/// queue: the class check passes it, the plan is a queue plan whose `__hv_bang~` is a host target (a bang), which
/// the module posts after every process() call (the per-call trace is pinned by the codegen JIT test
/// `lower/build/hvbang_tests.rs` and the paramvec probes under crates/pdlang-codegen/testdata/bang/), and the load bang
/// fires at the loadbang instant, before a user loadbang (deeper first). A `bang~` beside a `samplerate~` lowers too.
/// The pd modes lower it as Pd's per-tick clock instead (a queue kernel, no bang at load); `env~` / `snapshot~` /
/// `threshold~` / `sig2float~` keep their hvcc-mode refusals where no route takes them, with the same texts.
#[test]
fn bang_tilde_lowered_in_every_mode_its_own_way() {
    assert!(chk(SIG, "#X obj 100 100 bang~;", SIG_CONN).is_ok());
    let bang = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 bang~;\n\
                #X obj 10 70 print B;\n#X obj 100 10 samplerate~;\n#X obj 100 40 print S;\n\
                #X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n";
    let q = ControlPlan::build(&parse_patch(bang).expect("parses"))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let h = hv_hash_str("__hv_bang~");
    assert_eq!(
        h, 0xDD21_C0EB,
        "hvcc's process() posts to this hash (Heavy_NAME.cpp)"
    );
    assert!(
        q.targets
            .iter()
            .any(|t| t.host == Some(h) && t.host_takes(0)),
        "`__hv_bang~` is a host bang target"
    );
    let got: Vec<(u32, String)> = q
        .run(48000.0, 64)
        .into_iter()
        .map(|(t, l, a)| {
            assert!(
                matches!(a.as_slice(), [TVal::Bang] | [TVal::F(_)]),
                "{:?}",
                a
            );
            (t, l)
        })
        .collect();
    let want: Vec<(u32, String)> = [(0, "B"), (0, "S")]
        .iter()
        .map(|(t, l)| (*t, l.to_string()))
        .collect();
    assert_eq!(
        got, want,
        "bang~'s own loadbang (deeper first), then the user loadbang into samplerate~"
    );
    // libpd / pdlang mode lowers it as Pd's own per-tick clock (`QueuePlan::bangs`), not hvcc's abstraction: no
    // `__hv_bang~` host target, no bang at load, one clock target that bangs the outlet.
    let pd_bang = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 bang~;\n\
                   #X obj 10 70 print B;\n#X obj 100 10 print L;\n\
                   #X connect 1 0 2 0;\n#X connect 0 0 3 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = parse_patch(pd_bang).expect("parses");
        p.compat = mode;
        let q = ControlPlan::build(&p)
            .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        assert_eq!(q.bangs.len(), 1, "{:?}", mode);
        assert_eq!(q.bangs[0].node, NodeId::new(1), "{:?}", mode);
        assert!(
            q.targets.iter().all(|t| t.host != Some(h)),
            "{:?}: no `__hv_bang~` host target",
            mode
        );
        let got: Vec<String> = q.run(48000.0, 64).into_iter().map(|(_, l, _)| l).collect();
        assert_eq!(
            got,
            ["L"],
            "{:?}: only the user loadbang fires at load",
            mode
        );
    }
    // The other signal readers: `env~` / `sig2float~` unconnected beside a message-driven `line~`, `snapshot~` /
    // `threshold~` between a loadbang and a `sig~` (shapes no route takes).
    let line = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, 0 5;\n#X obj 0 0 line~;\n\
                #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    for c in ["env~", "sig2float~"] {
        let r = ControlPlan::build(
            &parse_patch(&format!("{}#X obj 0 0 {};\n", line, c)).expect("parses"),
        );
        let Err(e) = r else { panic!("{} lowers", c) };
        assert_eq!(
            e.text(),
            format!(
                "control: `{}` (node 4): control that reads a signal is outside the static loadbang schedule",
                c
            )
        );
    }
    for c in ["snapshot~", "threshold~"] {
        let snap = format!(
            "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 sig~;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            c
        );
        let why = if c == "threshold~" {
            "a `threshold~` output that reaches anything but `print` (directly or through a `bng`): its bangs are \
             run-time signal events"
        } else {
            "control that reads a signal is outside the static loadbang schedule"
        };
        assert_eq!(
            ControlPlan::build(&parse_patch(&snap).expect("parses"))
                .unwrap_err()
                .text(),
            format!("control: `{}` (node 1): {}", c, why)
        );
    }
}

/// hvcc mode: only the run-time queue builds `bang~` (the static schedule holds none), so a `bang~` patch the queue
/// refuses reports the queue's refusal, never a static plan without the `bang~`: here `[metro 5 7 9 11]`'s surplus
/// creation args (libs/pd/metro.pd reads `\$1` only).
#[test]
fn bang_tilde_patch_the_queue_refuses_reports_the_queue_text() {
    let pd = "#N canvas 0 0 900 700 10;\n#X obj 20 20 bang~;\n#X obj 20 60 metro 5 7 9 11;\n#X obj 150 20 print o0;\n\
              #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X obj 300 250 sig~ 0;\n#X obj 300 300 dac~;\n\
              #X connect 3 0 4 0;\n";
    let p = parse_patch(pd).expect("parses");
    let queue = build_queue(&p).expect_err("the queue refuses");
    assert!(
        queue.text().contains(QUEUE_ARGS_REFUSAL)
            && queue.text().contains("`metro` takes at most 1"),
        "{}",
        queue
    );
    assert_eq!(
        ControlPlan::build(&p).err().map(Diag::into_text),
        Some(queue.into_text())
    );
}

/// hvcc mode: a `bang~` patch builds on the run-time queue when the build exposes no plain receive to the host (the
/// CLI's default without `--host-receive-all`): the expansion's `[r __hv_bang~]` is the module's own receive, posted
/// after every process() call, so it stays a host target whatever the host may send.
#[test]
fn bang_tilde_builds_with_no_receive_exposed() {
    for arg in ["", " 5", " 5 7"] {
        let pd = format!(
            "#N canvas 0 0 900 700 10;\n#X obj 20 20 bang~{arg};\n#X obj 20 60 print o0;\n#X connect 0 0 1 0;\n\
             #X obj 300 250 sig~ 0;\n#X obj 300 300 dac~;\n#X connect 2 0 3 0;\n"
        );
        let p = parse_patch(&pd).expect("parses");
        let plan = with_host_receives(Some(Vec::new()), || ControlPlan::build(&p))
            .unwrap_or_else(|e| panic!("bang~{arg}: {e}"))
            .expect("engaged");
        let q = plan.queue.expect("a run-time queue plan");
        let h = hv_hash_str("__hv_bang~");
        assert!(
            q.targets
                .iter()
                .any(|t| t.host == Some(h) && t.host_takes(0)),
            "bang~{arg}: `__hv_bang~` is a host bang target"
        );
    }
}

/// A box's refusal for its class sets `asks_queue` exactly where its reason says the box is outside the static
/// loadbang schedule (a run-time input, a timed object, a table, a control output, control that reads a signal).
#[test]
fn a_class_refusal_asks_the_queue_where_its_box_is_outside_the_static_schedule() {
    let boxes = "#X obj 10 70 r a;\n#X obj 10 90 metro 100;\n#X obj 10 110 tabread t;\n\
                 #X obj 10 130 outlet;\n#X obj 10 150 env~;\n#X obj 10 170 f;\n#X obj 10 190 moses;\n\
                 #X floatatom 10 210 5 0 0 0 - - - 0;\n";
    let p = parse_patch(&format!("{CHAIN}{boxes}")).expect("parses");
    let mut asked = 0;
    for n in &p.nodes {
        let Some(why) = super::msg::refused_reason(n) else {
            continue;
        };
        let e = super::msg::class_reason_refusal(&p, n, why);
        let outside = why.contains("outside the static loadbang schedule");
        assert_eq!(e.asks_queue, outside, "`{}`: {}", n.name, e);
        asked += usize::from(outside);
    }
    assert_eq!(asked, 5);
}
