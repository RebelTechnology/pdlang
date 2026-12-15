//! The libpd / pdlang-mode control rules from an audit of the pd-mode library objects: a delay / metro / timer
//! creation tempo and unit
//! other than 1 ms and a `tempo` message are refused (plan.rs `check_pd_clock_units`), a fed tgl sends Pd's nonzero,
//! stripnote stores a list's velocity 0, and clip is Pd's `clip_float` / `clip_bang` (lo > hi, NaN, -0, default
//! args, bang, list). Each expected value is libpd 0.56-5's.
//! The tests use only the plan / queue entry points and literal texts, so they also build on the parent commit,
//! where each one fails ("Tests on the parent").
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const TGL: &str = "tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0";

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn atoms_text(atoms: &[MAtom]) -> String {
    atoms
        .iter()
        .map(|a| match a {
            MAtom::F(v) => format!("{}", v),
            a => format!("{:?}", a),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The static plan's prints `label: value`, in order.
fn static_prints(p: &Patch) -> Vec<String> {
    ControlPlan::build(p)
        .unwrap()
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!("{}: {}", label, atoms_text(atoms))),
            _ => None,
        })
        .collect()
}

/// The run-time queue's reference-machine prints `label: value` over `ms` milliseconds at 48 kHz.
fn queue_prints(p: &Patch, ms: u64) -> Vec<String> {
    build_queue(p)
        .unwrap()
        .run(48000.0, 48 * ms)
        .into_iter()
        .map(|(_, l, v)| {
            let t = v
                .iter()
                .map(|x| match x {
                    TVal::F(f) => format!("{}", f),
                    x => format!("{:?}", x),
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!("{}: {}", l, t)
        })
        .collect()
}

/// `[loadbang] -> [t b ... b]` -> each message box in order -> X inlet k; X outlet j -> `[print Oj]`. A message
/// `!nan` is `[1e+39( -> [t f f] -> [-]` (inf - inf). With `queue`, the messages are sent by `[delay 10k]`s instead
/// (the run-time queue path).
fn driver(x: &str, nout: usize, msgs: &[(usize, &str)], queue: bool) -> String {
    let mut objs = vec![
        "obj 10 10 loadbang".to_string(),
        format!("obj 10 300 {}", x),
    ];
    let mut conns: Vec<(usize, usize, usize, usize)> = Vec::new();
    for j in 0..nout {
        objs.push(format!("obj {} 400 print O{}", 10 + 100 * j, j));
        conns.push((1, j, objs.len() - 1, 0));
    }
    let t = if queue {
        None
    } else {
        objs.push(format!("obj 10 40 t {}", vec!["b"; msgs.len()].join(" ")));
        conns.push((0, 0, objs.len() - 1, 0));
        Some(objs.len() - 1)
    };
    for (i, (inlet, m)) in msgs.iter().enumerate() {
        let src = match t {
            Some(t) => (t, msgs.len() - 1 - i),
            None => {
                objs.push(format!("obj {} 60 delay {}", 10 + 60 * i, 10 * (i + 1)));
                conns.push((0, 0, objs.len() - 1, 0));
                (objs.len() - 1, 0)
            }
        };
        if *m == "!nan" {
            objs.push(format!("msg {} 120 1e+39", 10 + 60 * i));
            let mm = objs.len() - 1;
            objs.push(format!("obj {} 150 t f f", 10 + 60 * i));
            let tf = objs.len() - 1;
            objs.push(format!("obj {} 180 -", 10 + 60 * i));
            let d = objs.len() - 1;
            conns.extend([
                (src.0, src.1, mm, 0),
                (mm, 0, tf, 0),
                (tf, 1, d, 1),
                (tf, 0, d, 0),
                (d, 0, 1, *inlet),
            ]);
        } else {
            objs.push(format!("msg {} 120 {}", 10 + 60 * i, m));
            let mm = objs.len() - 1;
            conns.extend([(src.0, src.1, mm, 0), (mm, 0, 1, *inlet)]);
        }
    }
    let mut s: String = objs.iter().map(|o| format!("#X {};\n", o)).collect();
    for (a, ao, b, bi) in conns {
        s.push_str(&format!("#X connect {} {} {} {};\n", a, ao, b, bi));
    }
    s
}

/// Both paths' prints (static and run-time queue) in both pd modes, each equal to `want`. The static schedule
/// refuses a NaN-valued constant binop (inf - inf), so a NaN driver is checked on the queue path only.
fn check_both(x: &str, nout: usize, msgs: &[(usize, &str)], want: &[&str]) {
    for mode in PD_MODES {
        if !msgs.iter().any(|(_, m)| *m == "!nan") {
            let st = static_prints(&pt(&driver(x, nout, msgs, false), mode));
            assert_eq!(st, want, "static, {:?}, {}", mode, x);
        }
        let q = queue_prints(
            &pt(&driver(x, nout, msgs, true), mode),
            10 * msgs.len() as u64 + 20,
        );
        assert_eq!(q, want, "queue, {:?}, {}", mode, x);
    }
}

fn refusal(body: &str, mode: CompatMode) -> String {
    match ControlPlan::build(&pt(body, mode)) {
        Err(e) => e.into_text(),
        Ok(_) => "accepted".to_string(),
    }
}

// ---- (A) creation units --------------------------------------------------------------------------------------

#[test]
fn a_sample_creation_unit_is_refused_in_the_pd_modes() {
    // A sample unit (`sam*`, `persam*`) depends on the run-time sample rate.
    for x in [
        "delay 10 1 samp",
        "delay 10 2 persamp",
        "del 10 3 samples",
        "metro 100 2 samp",
        "metro 100 2 persample",
        "timer 1 samp",
        "timer 0.5 persamp",
    ] {
        let body = driver(x, 1, &[(0, "bang")], true);
        for mode in PD_MODES {
            let e = refusal(&body, mode);
            assert!(
                e.contains("time unit other than 1 millisecond"),
                "{} {:?}: {}",
                x,
                mode,
                e
            );
        }
    }
    let e = refusal(
        &driver("delay 10 x msec", 1, &[(0, "bang")], true),
        CompatMode::Libpd,
    );
    assert!(e.contains("(the tempo) is not a number"), "{}", e);
    let e = refusal(
        &driver("delay 10 2 5", 1, &[(0, "bang")], true),
        CompatMode::Libpd,
    );
    assert!(e.contains("(the time unit) is not a symbol"), "{}", e);
}

#[test]
fn a_unit_1ms_creation_args_keep_their_timing() {
    // Pd: unit 1 ms for tempo 0, `1 msec`, `1 millisecond`, an amount <= 0 and the unknown unit `ms`.
    for x in [
        "delay 100 1 msec",
        "delay 100 0 sec",
        "delay 100 1 millisecond",
        "delay 100 -3 msec",
        "delay 100 5 ms",
    ] {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 timer;\n#X obj 10 100 print O0;\n\
             #X obj 200 10 r pin;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
             #X connect 2 0 3 0;\n",
            x
        );
        for mode in PD_MODES {
            assert_eq!(
                queue_prints(&pt(&body, mode), 300),
                ["O0: 100"],
                "{} {:?}",
                x,
                mode
            );
        }
    }
}

#[test]
fn a_float_0_unit_is_pds_empty_unit_1ms() {
    // `pd_typedmess` passes a float 0 in the unit's `A_DEFSYM` slot as the empty symbol: Pd posts a missing unit
    // and keeps 1 ms. Timed by a plain `timer` (delay, metro) or timing a plain `delay 100` (timer).
    for (x, timed) in [
        ("delay 100 1 0", true),
        ("metro 100 1 0", true),
        ("timer 1 0", false),
    ] {
        let body = if timed {
            format!(
                "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 timer;\n#X obj 10 100 print O0;\n\
                 #X obj 200 10 r pin;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
                 #X connect 2 0 3 0;\n",
                x
            )
        } else {
            format!(
                "#X obj 10 10 loadbang;\n#X obj 10 40 delay 100;\n#X obj 10 70 {};\n#X obj 10 100 print O0;\n\
                 #X obj 200 10 r pin;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n\
                 #X connect 2 0 3 0;\n",
                x
            )
        };
        for mode in PD_MODES {
            let want: &[&str] = if x.starts_with("metro") {
                &["O0: 0", "O0: 100", "O0: 200"]
            } else {
                &["O0: 100"]
            };
            assert_eq!(
                queue_prints(&pt(&body, mode), 250),
                want,
                "{} {:?}",
                x,
                mode
            );
        }
    }
    // The static schedule builds the delay too (its timing: the suite row `bqsn_d1_delay0_st`).
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 delay 100 1 0;\n#X obj 10 70 print D;\n\
                #X obj 200 10 r pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    for mode in PD_MODES {
        assert_eq!(refusal(body, mode), "accepted", "{:?}", mode);
    }
    // hvcc mode reads no unit: the three-arg delay keeps its refusal.
    let e = refusal(
        &driver("delay 10 1 0", 1, &[(0, "bang")], true),
        CompatMode::Hvcc,
    );
    assert!(
        e.contains("del with more than one arg (time units)"),
        "{}",
        e
    );
}

#[test]
fn a_hvcc_mode_keeps_its_creation_arg_handling() {
    // hvcc mode reads no unit: every one of these keeps its refusal text.
    let body = driver("delay 1 1 sec", 1, &[(0, "bang")], true);
    let e = refusal(&body, CompatMode::Hvcc);
    assert!(!e.contains("other than 1 millisecond"), "{}", e);
    assert!(
        e.contains("del with more than one arg (time units)"),
        "{}",
        e
    );
    let e = refusal(
        &driver("timer 1 sec", 1, &[(0, "bang")], true),
        CompatMode::Hvcc,
    );
    assert!(
        e.contains("a `timer` creation arg is dropped by hvcc"),
        "{}",
        e
    );
    for x in ["metro 50 1 sec", "metro 50 2 ms"] {
        let m = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 print M;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            x
        );
        let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, m)).unwrap();
        p.compat = CompatMode::Hvcc;
        let e = build_queue(&p).expect_err("refused");
        assert!(
            e.text().contains("takes at most 1 creation arg(s)"),
            "{}: {}",
            x,
            e
        );
    }
    // The unit `ms` keeps hvcc's text too.
    let e = refusal(
        &driver("delay 10 2 ms", 1, &[(0, "bang")], true),
        CompatMode::Hvcc,
    );
    assert!(
        e.contains("del with more than one arg (time units)"),
        "{}",
        e
    );
}

/// Delays whose creation unit is a fixed multiple of a millisecond, each with the firing time in ms Pd computes
/// (`parsetimeunits`, `x_time.c:17-56`).
const MS_UNITS: [(&str, f64); 12] = [
    ("delay 0.01 1 sec", 10.0),
    ("delay 0.005 1 min", 300.0),
    ("delay 1 4 persec", 250.0),
    ("delay 1 120 permin", 500.0),
    ("delay 2 100 msec", 200.0),
    ("delay 100 0 sec", 100.0),
    ("delay 0.1 -3 sec", 100.0),
    ("delay 5 1 msec", 5.0),
    ("delay 1 0.5 permsec", 2.0),
    ("del 0.01 1 seconds", 10.0),
    ("delay 1 2 millisecond", 2.0),
    ("delay 1 3 minutes", 180000.0),
];

fn one_clock(x: &str, rest: &str) -> String {
    format!(
        "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X obj 10 70 print O0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n{}",
        x, rest
    )
}

/// The reported sample of every print `O0`, over `ms` ms at 48 kHz.
fn queue_stamps(p: &Patch, ms: u64) -> Vec<u32> {
    build_queue(p)
        .unwrap()
        .run(48000.0, 48 * ms)
        .into_iter()
        .filter(|(_, l, _)| l == "O0")
        .map(|(t, _, _)| t)
        .collect()
}

#[test]
fn a_ms_multiple_unit_is_accepted_and_times_the_delay_on_the_queue() {
    for (x, want_ms) in &MS_UNITS[..10] {
        for mode in PD_MODES {
            let p = pt(&one_clock(x, ""), mode);
            let got = queue_stamps(&p, 600);
            // Pd's time of the print: `14112 * unit * value` units, at the sample that holds it.
            assert_eq!(
                got,
                [pd_print_ts(want_ms * PD_UNITS_PER_MS, 48000.0)],
                "{} {:?}",
                x,
                mode
            );
        }
    }
}

#[test]
fn a_ms_multiple_unit_is_accepted_by_the_static_schedule() {
    // `loadbang -> delay 0.25 1 sec -> [0.5( -> sig~`: the plan's one dispatch has the unit and Pd's time.
    for (x, want_ms) in &MS_UNITS {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X msg 10 70 0.5;\n#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            x
        );
        for mode in PD_MODES {
            let plan = ControlPlan::build(&pt(&body, mode))
                .unwrap_or_else(|e| panic!("{} {:?}: {}", x, mode, e))
                .expect("a control plan");
            assert_eq!(plan.dispatches.len(), 1, "{} {:?}", x, mode);
            let d = &plan.dispatches[0];
            let tk = plan.pd_ticks.as_ref().expect("pd ticks");
            assert_eq!(tk.s, [pd_time_u(0.0, d.ms, d.unit)], "{} {:?}", x, mode);
            let want = d.unit as f64 * PD_UNITS_PER_MS * d.ms as f64;
            assert!(
                (tk.s[0] - want_ms * PD_UNITS_PER_MS).abs() < 1e-6 * want,
                "{} {:?}: {} vs {}",
                x,
                mode,
                tk.s[0],
                want_ms
            );
        }
    }
}

#[test]
fn a_unit_does_not_change_a_clock_without_one() {
    assert_eq!(pd_time_u(5.0, 3.0, 1.0), pd_time(5.0, 3.0));
    assert_eq!(pd_time_u(0.0, -2.0, 1000.0), 0.0);
    assert_eq!(
        sclock_units_u(1.37, 1.0, sclock_rule()),
        sclock_units(1.37, sclock_rule())
    );
    assert_eq!(
        pd_timer_value_u(9.0e6, 1.0e6, 1.0),
        pd_timer_value(9.0e6, 1.0e6)
    );
    // Pd's order: `c_unit = (double) unit * 14112` first, then `* delaytime`.
    assert_eq!(
        pd_time_u(0.0, 0.3, 1000.0),
        (1000.0f64 * 14112.0) * 0.3f32 as f64
    );
    // the sample clock: the exact product, rounded to its 2^-16 unit grid
    assert_eq!(
        sclock_units_u(0.25, 1000.0, sclock_rule()),
        250 * sclock_ms_unit(sclock_rule())
    );
    // a product off the grid (0.3 is not exact in binary32) is Pd's time rounded to the nearest 2^-16 unit
    let exact = 0.3f32 as f64 * 1000.0 * sclock_ms_unit(sclock_rule()) as f64;
    let got = sclock_units_u(0.3, 1000.0, sclock_rule());
    assert!(
        (got as f64 - exact).abs() <= 0.5 + 1e-3,
        "{} vs {}",
        got,
        exact
    );
}

#[test]
fn a_metro_with_a_unit_beats_at_its_period_in_both_pd_modes() {
    // `metro 0.05 1 sec`: 50 ms; `metro 1 0.1 permsec`: 10 ms (unit 1 / 0.1 as an f32 is exactly 10)
    for (x, period_ms) in [("metro 0.05 1 sec", 50u64), ("metro 1 0.1 permsec", 10)] {
        for mode in PD_MODES {
            let got = queue_stamps(&pt(&one_clock(x, ""), mode), 175);
            let want: Vec<u32> = (0..=(175 / period_ms))
                .map(|k| (k * period_ms * 48) as u32)
                .collect();
            assert_eq!(got, want, "{} {:?}", x, mode);
        }
    }
}

#[test]
fn a_timer_with_a_unit_reads_the_elapsed_time_in_it() {
    // loadbang -> [t b b] -> timer (start) and -> delay 250 -> timer's right inlet: 250 ms in the timer's unit
    for (x, want) in [
        ("timer 100 msec", "2.5"),
        ("timer 1 sec", "0.25"),
        ("timer 0.5 permsec", "125"),
    ] {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X obj 10 70 {};\n#X obj 80 70 delay 250;\n\
             #X obj 10 100 print O0;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n",
            x
        );
        for mode in PD_MODES {
            assert_eq!(
                queue_prints(&pt(&body, mode), 400),
                [format!("O0: {}", want)],
                "{} {:?}",
                x,
                mode
            );
        }
    }
}

/// Delays with a tempo and a missing or unknown unit: `parsetimeunits`' fail branch posts and sets 1 ms, so each
/// fires at its time in plain milliseconds (`perpersec`: `per` then `persec`, unknown; `per`: `per` then nothing;
/// `ms`: Pd knows `msec`, not `ms`).
const ONE_MS_UNITS: [&str; 8] = [
    "delay 10 2",
    "del 10 0.5",
    "delay 10 2 ms2",
    "delay 10 2 foo",
    "delay 10 3 perpersec",
    "delay 10 2 per",
    "delay 10 2 ms",
    "del 10 2 ms",
];

#[test]
fn a_missing_or_unknown_unit_times_the_delay_in_ms_on_the_queue() {
    for x in ONE_MS_UNITS {
        for mode in PD_MODES {
            let got = queue_stamps(&pt(&one_clock(x, ""), mode), 100);
            assert_eq!(
                got,
                [pd_print_ts(10.0 * PD_UNITS_PER_MS, 48000.0)],
                "{} {:?}",
                x,
                mode
            );
        }
    }
}

#[test]
fn a_missing_or_unknown_unit_is_1ms_on_the_static_schedule() {
    for x in ONE_MS_UNITS {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 {};\n#X msg 10 70 0.5;\n#X obj 10 100 sig~;\n#X obj 10 130 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            x
        );
        for mode in PD_MODES {
            let plan = ControlPlan::build(&pt(&body, mode))
                .unwrap_or_else(|e| panic!("{} {:?}: {}", x, mode, e))
                .expect("a control plan");
            assert_eq!(plan.dispatches.len(), 1, "{} {:?}", x, mode);
            let d = &plan.dispatches[0];
            assert_eq!(d.unit, 1.0, "{} {:?}", x, mode);
            let tk = plan.pd_ticks.as_ref().expect("pd ticks");
            assert_eq!(tk.s, [pd_time(0.0, 10.0)], "{} {:?}", x, mode);
        }
    }
}

#[test]
fn a_metro_and_a_timer_with_a_missing_or_unknown_unit_run_in_ms() {
    for x in [
        "metro 10 3",
        "metro 10 2 perpersec",
        "metro 10 2 foo",
        "metro 10 2 ms",
    ] {
        for mode in PD_MODES {
            let got = queue_stamps(&pt(&one_clock(x, ""), mode), 45);
            let want: Vec<u32> = (0..=4u32).map(|k| k * 10 * 48).collect();
            assert_eq!(got, want, "{} {:?}", x, mode);
        }
    }
    // loadbang -> [t b b] -> timer (start) and -> delay 250 -> timer's right inlet: 250 ms.
    for x in ["timer 5", "timer 2 ms2", "timer 0.5 foo", "timer 2 ms"] {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X obj 10 70 {};\n#X obj 80 70 delay 250;\n\
             #X obj 10 100 print O0;\n#X connect 0 0 1 0;\n#X connect 1 1 2 0;\n#X connect 1 0 3 0;\n\
             #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n",
            x
        );
        for mode in PD_MODES {
            assert_eq!(
                queue_prints(&pt(&body, mode), 400),
                ["O0: 250"],
                "{} {:?}",
                x,
                mode
            );
        }
    }
}

// ---- (B) the tempo method -------------------------------------------------------------------------------------

#[test]
fn b_tempo_message_into_a_clock_is_refused_in_the_pd_modes() {
    for x in ["delay 100", "del 100", "metro 100", "timer", "pipe 100"] {
        let body = driver(x, 1, &[(0, "tempo 3 msec"), (0, "bang")], true);
        for mode in PD_MODES {
            let e = refusal(&body, mode);
            assert!(e.contains("a `tempo` message"), "{} {:?}: {}", x, mode, e);
            assert!(e.contains("sends it to"), "{} {:?}: {}", x, mode, e);
        }
        let e = refusal(&body, CompatMode::Hvcc);
        assert!(!e.contains("a `tempo` message"), "{} hvcc: {}", x, e);
    }
    // Through a send, and as a `;` remote message: not traced, refused in a patch holding a clock.
    for m in [
        "msg 100 120 tempo 2 msec",
        "msg 100 120 \\; dt tempo 2 msec",
    ] {
        let body = format!(
            "#X obj 10 10 loadbang;\n#X obj 10 300 delay 100;\n#X obj 10 400 print O0;\n#X {};\n#X obj 100 150 s dt;\n\
             #X obj 100 250 r dt;\n#X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 1 0;\n\
             #X connect 0 0 1 0;\n",
            m
        );
        for mode in PD_MODES {
            let e = refusal(&body, mode);
            assert!(
                e.contains("a `tempo` message") && e.contains("not traced"),
                "{} {:?}: {}",
                m,
                mode,
                e
            );
        }
    }
    // No clock in the patch: a `tempo` message box is not refused.
    let body = "#X obj 10 10 loadbang;\n#X msg 10 40 tempo 2 msec;\n#X obj 10 70 print O0;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let e = refusal(body, CompatMode::Libpd);
    assert!(!e.contains("a `tempo` message"), "{}", e);
}

// ---- (C) tgl nonzero ------------------------------------------------------------------------------------------

#[test]
fn c_fed_tgl_sends_pds_nonzero() {
    let t5 = format!("{} 5", TGL);
    check_both(
        &t5,
        1,
        &[
            (0, "bang"),
            (0, "bang"),
            (0, "0.5"),
            (0, "bang"),
            (0, "bang"),
        ],
        &["O0: 5", "O0: 0", "O0: 0.5", "O0: 0", "O0: 5"],
    );
    // toggle_new: a 0 nonzero is 1; 13 args: 1; a negative nonzero, and the +0 a bang sends after it.
    check_both(
        &format!("{} 0", TGL),
        1,
        &[(0, "bang"), (0, "bang"), (0, "bang")],
        &["O0: 1", "O0: 0", "O0: 1"],
    );
    check_both(
        TGL,
        1,
        &[(0, "bang"), (0, "2.5"), (0, "bang"), (0, "bang")],
        &["O0: 1", "O0: 2.5", "O0: 0", "O0: 1"],
    );
    check_both(
        &format!("{} -1", TGL),
        1,
        &[
            (0, "bang"),
            (0, "bang"),
            (0, "-0"),
            (0, "bang"),
            (0, "bang"),
        ],
        &["O0: -1", "O0: 0", "O0: -0", "O0: -1", "O0: 0"],
    );
    // toggle_bang: a NaN x_on counts as off (comiss unordered).
    check_both(
        &format!("{} 7", TGL),
        1,
        &[(0, "!nan"), (0, "bang"), (0, "bang")],
        &["O0: NaN", "O0: 7", "O0: 0"],
    );
}

#[test]
fn c_init_on_tgl_with_a_nonzero_is_refused_when_fed() {
    let x = "tgl 15 1 empty empty empty 17 7 0 10 -262144 -1 -1 1 5";
    for mode in PD_MODES {
        let e = refusal(&driver(x, 1, &[(0, "bang")], false), mode);
        assert!(
            e.contains("init flag, saved on, and a nonzero"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

// ---- (D) stripnote --------------------------------------------------------------------------------------------

#[test]
fn d_stripnote_stores_a_list_velocity_0() {
    // libpd probe p138_stripv0 / strip3: a list's velocity is stored (0 too), extra atoms are ignored.
    check_both(
        "stripnote",
        2,
        &[(0, "60 100"), (0, "62 0"), (0, "61"), (1, "50"), (0, "63")],
        &["O1: 100", "O0: 60", "O1: 50", "O0: 63"],
    );
    check_both(
        "stripnote",
        2,
        &[
            (0, "60 100 7"),
            (0, "62 0 9"),
            (0, "61"),
            (0, "64 -5 1"),
            (0, "65"),
        ],
        &["O1: 100", "O0: 60", "O1: -5", "O0: 64", "O1: -5", "O0: 65"],
    );
}

// ---- (E) clip -------------------------------------------------------------------------------------------------

#[test]
fn e_clip_is_pds_clip_float() {
    check_both(
        "clip 1 0",
        1,
        &[(0, "2"), (0, "0.5"), (0, "-1"), (0, "1")],
        &["O0: 0", "O0: 1", "O0: 1", "O0: 0"],
    );
    // Default args 0 0; one arg: hi 0.
    check_both(
        "clip",
        1,
        &[(0, "0.5"), (0, "-0.5"), (2, "3"), (0, "2")],
        &["O0: 0", "O0: 0", "O0: 2"],
    );
    check_both(
        "clip -1",
        1,
        &[(0, "0.5"), (0, "-2"), (0, "-0.5")],
        &["O0: 0", "O0: -1", "O0: -0.5"],
    );
    // A NaN input passes; a NaN lo / hi lets f through.
    check_both(
        "clip 0 1",
        1,
        &[
            (0, "!nan"),
            (0, "0.5"),
            (1, "!nan"),
            (0, "-3"),
            (2, "!nan"),
            (0, "5"),
        ],
        &["O0: NaN", "O0: 0.5", "O0: -3", "O0: 5"],
    );
    // The sign of zero: lo > f and hi < f are both false on equal zeros, so f itself is sent.
    check_both(
        "clip 0 1",
        1,
        &[
            (0, "-0"),
            (1, "-0"),
            (0, "0"),
            (2, "-0"),
            (0, "0"),
            (0, "-0"),
        ],
        &["O0: -0", "O0: 0", "O0: 0", "O0: -0"],
    );
    // bang: the stored f, clipped by the current lo / hi.
    check_both(
        "clip 0 1",
        1,
        &[(0, "5"), (2, "10"), (0, "bang"), (1, "7"), (0, "bang")],
        &["O0: 1", "O0: 5", "O0: 7"],
    );
    // A list is distributed over the inlets, right to left.
    check_both(
        "clip 0 1",
        1,
        &[(0, "2 0 5"), (0, "7"), (0, "3 4"), (0, "1")],
        &["O0: 2", "O0: 5", "O0: 4", "O0: 4"],
    );
}
