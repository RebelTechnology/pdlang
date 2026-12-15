//! `array sum` / `max` / `min` and the control `tabread` / `tabread4` over a table whose length a host-loaded
//! `soundfiler read -resize` sets at load (`QSim::pd_array_range_host_q`, `QSim::pd_tab_host_q`): Pd's range
//! (pure-data f009fd8d src/x_array.c:553-590 `array_rangeop_getrange`: the onset clamped to `0 .. L`, a negative count
//! the rest of the table, any other cut at `L - onset`), `array_sum_bang` / `array_max_bang` / `array_min_bang`
//! (:607-617, :778-833: an empty range gives 0, and index -1 with -1e30 / 1e30) and `tabread_float` /
//! `tabread4_float` (src/d_array.c:804-821, :855-889: the index clamped to `0 .. L - 1`; fewer than 4 points give 0)
//! over the table's run-time length `L`. The host is played by the test, as in `sfhost_get_tests.rs`: it writes the
//! table's points and its length cell into the plan's cells before the queue's reference machine runs. Run in both pd
//! modes.
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// One reader box: its text and the messages sent into it after the read, in order (inlet, message box text).
type Reader<'a> = (&'a str, &'a [(usize, &'a str)]);

/// A root patch with tables `a` and `b` of 10 points (only `a` read), a `loadbang` into `[t b b]` whose right outlet sends `read -resize x.wav
/// a` into a `soundfiler` and whose left outlet starts each reader `i` of `readers`: a `[t b ...]` whose outlets,
/// right to left, bang the reader's message boxes, each wired to its inlet. Outlet 0 of reader `i` goes to `print
/// v<i>`, outlet 1 (the index of `array max` / `min`) to `print x<i>`.
fn patch(readers: &[Reader], mode: CompatMode) -> Patch {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    for t in ["a", "b"] {
        s.push_str(&format!(
            "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {} 10 float 0;\n\
             #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
            t
        ));
    }
    s.push_str(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 read -resize x.wav a;\n#X obj 0 0 soundfiler;\n",
    );
    let mut e = String::from("#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 4 0 5 0;\n");
    let mut next = 6;
    for (i, (text, msgs)) in readers.iter().enumerate() {
        let (t, r, pv, px) = (next, next + 1, next + 2, next + 3);
        next += 4;
        s.push_str(&format!(
            "#X obj 0 0 t {};\n#X obj 0 0 {};\n#X obj 0 0 print v{};\n#X obj 0 0 print x{};\n",
            vec!["b"; msgs.len()].join(" "),
            text,
            i,
            i
        ));
        e.push_str(&format!("#X connect 3 0 {} 0;\n", t));
        // A writer (`tabwrite`, `array set`) has no outlet.
        if !text.starts_with("tabwrite") && !text.starts_with("array set") {
            e.push_str(&format!("#X connect {} 0 {} 0;\n", r, pv));
        }
        if text.starts_with("array max") || text.starts_with("array min") {
            e.push_str(&format!("#X connect {} 1 {} 0;\n", r, px));
        }
        for (j, (inlet, m)) in msgs.iter().enumerate() {
            s.push_str(&format!("#X msg 0 0 {};\n", m));
            e.push_str(&format!(
                "#X connect {} {} {} 0;\n#X connect {} 0 {} {};\n",
                t,
                msgs.len() - 1 - j,
                next,
                next,
                r,
                inlet
            ));
            next += 1;
        }
    }
    s.push_str(&e);
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).expect("parses");
    p.compat = mode;
    soundfiler::host_reads(&mut p, &s).expect("host reads");
    p
}

/// The queue plan of `p`, with the points `pts` of table `a` written as the host's read leaves them: the points from
/// the table's first cell, the length cell the point count.
fn plan(p: &Patch, pts: &[f32]) -> QueuePlan {
    let mut q = ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    let (_, c, n) = q.mtabs.iter().find(|(m, _, _)| m == "a").unwrap().clone();
    assert!(
        pts.len() <= n as usize,
        "the test's host writes inside the block"
    );
    for (i, v) in pts.iter().enumerate() {
        q.cells[c as usize + i] = *v;
    }
    let key = pd_mtab_len_key("a");
    let (_, lc, _) = q.mtabs.iter().find(|(m, _, _)| *m == key).unwrap().clone();
    q.cells[lc as usize] = pts.len() as f32;
    q
}

/// The print lines of a run as `label: value`, each reader's in its order of output, readers by label.
fn run(q: &QueuePlan) -> Vec<String> {
    let mut g: Vec<(String, usize, String)> = q
        .run(48000.0, 64)
        .into_iter()
        .enumerate()
        .map(|(k, (_, label, atoms))| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            (label.clone(), k, format!("{}: {}", label, v.join(" ")))
        })
        .collect();
    // Sorted by the reader's number, then in output order (`x<i>` before `v<i>` for `array max` / `min`).
    g.sort_by_key(|(label, k, _)| (label[1..].parse::<usize>().unwrap_or(usize::MAX), *k));
    g.into_iter().map(|(_, _, l)| l).collect()
}

fn pts(n: usize, from: f32) -> Vec<f32> {
    (0..n).map(|i| from + i as f32).collect()
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// `array sum` over a 4-point file: count -1 (none) is the whole table; a range longer than the file is cut at its
/// end; the exact fit; an onset at or past the end sums nothing.
#[test]
fn array_sum_follows_the_host_length() {
    let bang: &[(usize, &str)] = &[(0, "bang")];
    for mode in PD_MODES {
        let p = patch(
            &[
                ("array sum a", bang),
                ("array sum a 2 100", bang),
                ("array sum a 0 4", bang),
                ("array sum a 4 2", bang),
                ("array sum a 7 2", bang),
                ("array sum a 1 -1", bang),
            ],
            mode,
        );
        let g = run(&plan(&p, &pts(4, 10.0)));
        assert_eq!(
            g,
            lines(&["v0: 46", "v1: 25", "v2: 46", "v3: 0", "v4: 0", "v5: 36"]),
            "{:?}",
            mode
        );
        // A 9-point file: the same boxes over a longer table (more than 6 points: libpd.a's vector order).
        let g9 = run(&plan(&p, &pts(9, 0.5)));
        assert_eq!(
            g9,
            lines(&["v0: 40.5", "v1: 38.5", "v2: 8", "v3: 10", "v4: 16", "v5: 40"]),
            "{:?}",
            mode
        );
    }
}

/// `array max` / `min`: the index (outlet 1) before the value; an empty range (an onset past the end) gives index -1
/// and Pd's start values -1e30 / 1e30; the first point wins a tie.
#[test]
fn array_max_min_follow_the_host_length() {
    let bang: &[(usize, &str)] = &[(0, "bang")];
    for mode in PD_MODES {
        let p = patch(
            &[
                ("array max a", bang),
                ("array min a 1 -1", bang),
                ("array max a 7 2", bang),
                ("array min a 4 3", bang),
                ("array max a 2 9", bang),
            ],
            mode,
        );
        let g = run(&plan(&p, &[3.0, -1.0, 5.0, 5.0]));
        let lo = format!("{}", -1e30f32);
        let hi = format!("{}", 1e30f32);
        assert_eq!(
            g,
            vec![
                "x0: 2".to_string(),
                "v0: 5".to_string(),
                "x1: 1".to_string(),
                "v1: -1".to_string(),
                "x2: -1".to_string(),
                format!("v2: {}", lo),
                "x3: -1".to_string(),
                format!("v3: {}", hi),
                "x4: 2".to_string(),
                "v4: 5".to_string(),
            ],
            "{:?}",
            mode
        );
    }
}

/// A run-time onset (a float into inlet 0, which also runs the operation) and count (a float into inlet 1) over the
/// host's length: a count cut at the end, an onset past the end, a negative count (the rest of the table).
#[test]
fn array_range_with_a_run_time_onset_and_count() {
    for mode in PD_MODES {
        let p = patch(
            &[
                ("array sum a", &[(1, "2"), (0, "1")]),
                ("array max a 0 2", &[(0, "3")]),
                ("array max a 0 2", &[(0, "9")]),
                ("array sum a 0 1", &[(1, "-1"), (0, "2")]),
                ("array min a 0 1", &[(1, "7"), (0, "-5")]),
            ],
            mode,
        );
        let g = run(&plan(&p, &pts(4, 10.0)));
        let lo = format!("{}", -1e30f32);
        assert_eq!(
            g,
            vec![
                "v0: 23".to_string(),
                "x1: 3".to_string(),
                "v1: 13".to_string(),
                "x2: -1".to_string(),
                format!("v2: {}", lo),
                "v3: 25".to_string(),
                "x4: 0".to_string(),
                "v4: 10".to_string(),
            ],
            "{:?}",
            mode
        );
    }
}

/// The control `tabread` at -3 (clamped to 0), `L - 1`, `L` (clamped to `L - 1`) and a fraction (truncated), and
/// `tabread4` over the same points (Pd's ends: point 1 at or below 1, point `L - 2` at or above `L - 2`); `tabread4`
/// over fewer than 4 points gives 0, and `tabread` over one point gives it at every index.
#[test]
fn tabread_follows_the_host_length() {
    let idx: &[(usize, &str)] = &[(0, "-3 \\, 3 \\, 4 \\, 1.5")];
    for mode in PD_MODES {
        let p = patch(&[("tabread a", idx), ("tabread4 a", idx)], mode);
        let g = run(&plan(&p, &pts(4, 10.0)));
        assert_eq!(
            g,
            lines(&[
                "v0: 10", "v0: 13", "v0: 13", "v0: 11", "v1: 11", "v1: 12", "v1: 12", "v1: 11.5"
            ]),
            "{:?}",
            mode
        );
        // A 10-point file: `tabread4` between its ends interpolates (the points are a line, so the value is f + 10).
        let g10 = run(&plan(&p, &pts(10, 10.0)));
        assert_eq!(
            &g10[4..],
            &lines(&["v1: 11", "v1: 13", "v1: 14", "v1: 11.5"])
        );
        assert_eq!(&g10[..4], &lines(&["v0: 10", "v0: 13", "v0: 14", "v0: 11"]));
        let g3 = run(&plan(&p, &pts(3, 10.0)));
        assert_eq!(&g3[4..], &lines(&["v1: 0", "v1: 0", "v1: 0", "v1: 0"]));
        let g1 = run(&plan(&p, &[7.0]));
        assert_eq!(&g1[..4], &lines(&["v0: 7", "v0: 7", "v0: 7", "v0: 7"]));
    }
}

/// A writer or a walk of such a table stays refused by name, the text saying why; a table no host read sizes keeps
/// its declared-size readers (no run-time-length operation in its plan).
#[test]
fn writers_and_walks_stay_refused() {
    let refusal = |p: &Patch| match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    };
    for mode in PD_MODES {
        for (text, msg) in [
            ("tabwrite a", (0, "1")),
            ("array set a", (0, "1 2")),
            ("array quantile a", (0, "0.5")),
        ] {
            let e = refusal(&patch(&[(text, &[msg])], mode));
            assert!(
                e.text().contains("a control writer or walk of table `a`")
                    && e.text().contains(
                        "is not built: its index or range is clamped to a compile-time length"
                    ),
                "{}: {}",
                text,
                e
            );
        }
    }
}

/// A table no host read sizes (`b`, written at run time by a `tabwrite`): its `array sum`, `tabread` and `tabread4`
/// keep the declared-size operations.
#[test]
fn a_declared_table_keeps_its_constant_length() {
    let bang: &[(usize, &str)] = &[(0, "bang")];
    let one: &[(usize, &str)] = &[(0, "1")];
    for mode in PD_MODES {
        let p = patch(
            &[
                ("tabwrite b", one),
                ("array sum b", bang),
                ("tabread b", one),
                ("tabread4 b", one),
            ],
            mode,
        );
        let q = ControlPlan::build(&desugar_gui(&p))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        let d = format!("{:?}", q);
        assert!(
            d.contains("CellRange(") && d.contains("CellAt(") && d.contains("Cell4("),
            "{:?}",
            mode
        );
        assert!(
            !d.contains("CellRangeL") && !d.contains("CellAtL") && !d.contains("Cell4L"),
            "{:?}",
            mode
        );
    }
}
