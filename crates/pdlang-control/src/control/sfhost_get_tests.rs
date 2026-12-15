//! `array get` over a table whose length a host-loaded `soundfiler read -resize` sets at load
//! (`QSim::pd_array_get_host_q`): Pd's range (pure-data f009fd8d src/x_array.c:553-590 `array_rangeop_getrange`,
//! 638-650 `array_get_bang`) holds `min(c, max(0, L - o))` points of the table's `L`. The host is played by the test:
//! it writes the table's points and its length cell into the plan's cells before the queue's reference machine runs
//! (the compiled module reads the same points from the host's buffer, its block). Run in both pd modes.
use crate::control::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A root patch with tables `a` and `b` of 10 points, a `loadbang` into `[t b b]` whose right outlet sends
/// `read_msg` into a `soundfiler` and whose left outlet bangs each `array get` of `gets` (each into `print g<i>`).
fn patch(read_msg: &str, gets: &[&str], mode: CompatMode) -> Patch {
    let mut s = String::from("#N canvas 0 0 400 300 10;\n");
    for t in ["a", "b"] {
        s.push_str(&format!(
            "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {} 10 float 0;\n\
             #X coords 0 1 10 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
            t
        ));
    }
    s.push_str(&format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 {};\n#X obj 0 0 soundfiler;\n",
        read_msg
    ));
    let mut e = String::from("#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n#X connect 4 0 5 0;\n");
    for (i, g) in gets.iter().enumerate() {
        let m = 6 + 2 * i;
        s.push_str(&format!(
            "#X obj 0 0 array get {};\n#X obj 0 0 print g{};\n",
            g, i
        ));
        e.push_str(&format!(
            "#X connect 3 0 {} 0;\n#X connect {} 0 {} 0;\n",
            m,
            m,
            m + 1
        ));
    }
    s.push_str(&e);
    let mut p = crate::pdtree::parse_patch_file("t.pd", &s).expect("parses");
    p.compat = mode;
    soundfiler::host_reads(&mut p, &s).expect("host reads");
    p
}

/// The queue plan of `p`, with each `(table, points)` of `host` written as the host's read leaves it: the points
/// from the table's first cell, the length cell the point count.
fn plan(p: &Patch, host: &[(&str, Vec<f32>)]) -> QueuePlan {
    let mut q = ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan");
    for (t, pts) in host {
        let (_, c, n) = q.mtabs.iter().find(|(m, _, _)| m == t).unwrap().clone();
        assert!(
            pts.len() <= n as usize,
            "the test's host writes inside the block"
        );
        for (i, v) in pts.iter().enumerate() {
            q.cells[c as usize + i] = *v;
        }
        let key = pd_mtab_len_key(t);
        let (_, lc, _) = q.mtabs.iter().find(|(m, _, _)| *m == key).unwrap().clone();
        q.cells[lc as usize] = pts.len() as f32;
    }
    q
}

/// The `print g<i>` lines of a run, by label (the readers share one outlet, whose fan-out order is not tested here).
fn gets(q: &QueuePlan) -> Vec<String> {
    let mut g: Vec<String> = q
        .run(48000.0, 64)
        .into_iter()
        .filter(|(_, label, _)| label.starts_with('g'))
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    a => format!("{:?}", a),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect();
    g.sort();
    g
}

fn pts(n: usize, from: f32) -> Vec<f32> {
    (0..n).map(|i| from + i as f32).collect()
}

/// A file shorter than the range gives the points it has; the exact fit gives all of them; an onset past the end
/// (or at it) gives the empty list, which reaches `print` as a bang.
#[test]
fn array_get_follows_the_host_length() {
    for mode in PD_MODES {
        let p = patch("read -resize x.wav a", &["a 2 3", "a 0 4", "a 5 2"], mode);
        // A 4-point file: `2 3` holds points 2, 3 (cut at the length), `0 4` is the exact fit, `5 2` is past the end.
        let q = plan(&p, &[("a", pts(4, 10.0))]);
        let g = gets(&q);
        assert_eq!(g.len(), 3, "{:?}", g);
        assert_eq!(g[0], "g0: 12 13", "{:?}", mode);
        assert_eq!(g[1], "g1: 10 11 12 13");
        assert_eq!(g[2], "g2: Bang");
        // A 5-point file: `5 2` starts at the end (onset clamped to the length): still empty; `2 3` is whole.
        let g5 = gets(&plan(&p, &[("a", pts(5, 20.0))]));
        assert_eq!(g5[0], "g0: 22 23 24");
        assert_eq!(g5[2], g[2]);
        // A 7-point file: `5 2` is the exact fit at the end; `0 4` is cut at the count.
        let g7 = gets(&plan(&p, &[("a", pts(7, 30.0))]));
        assert_eq!(g7[1], "g1: 30 31 32 33");
        assert_eq!(g7[2], "g2: 35 36");
        // A 1-point file (an empty file's length under `-resize` too): one point, a float.
        let g1 = gets(&plan(&p, &[("a", pts(1, 40.0))]));
        assert_eq!(g1[1], "g1: 40");
    }
}

/// One read into two tables: each reader follows its own table's length cell.
#[test]
fn array_get_reads_each_table_of_one_read() {
    for mode in PD_MODES {
        let p = patch("read -resize x.wav a b", &["a 1 2", "b 1 2"], mode);
        let g = gets(&plan(&p, &[("a", pts(3, 1.0)), ("b", pts(2, 100.0))]));
        assert_eq!(g, vec!["g0: 2 3".to_string(), "g1: 101".to_string()]);
    }
}

/// A count of -1 (the rest of the table, the default) or a run-time onset is refused by name: the list's length
/// would be the table's run-time length. A table no host read sizes keeps its declared-size check.
#[test]
fn array_get_with_an_open_range_is_refused() {
    let refusal = |p: &Patch| match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    };
    for mode in PD_MODES {
        let p = patch("read -resize x.wav a", &["a"], mode);
        let e = refusal(&p);
        assert!(
            e.text()
                .contains("whose length a host-loaded `soundfiler read -resize` sets at load")
                && e.text().contains("no count or a negative one"),
            "{}",
            e
        );
        let p = patch("read -resize x.wav a", &["b 12 2"], mode);
        let e = refusal(&p);
        assert!(e.text().contains("over an empty range"), "{}", e);
    }
}
