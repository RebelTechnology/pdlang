//! A message sent to a name that a table and `receive` boxes share (libpd / pdlang mode): Pd's `pd_bind` keeps one
//! bind list per name, newest-bound first (m_pd.c), so the receives created after the table get the message before the
//! table's `garray_list` / `const` writes it, and the ones created before it after (docs/DESIGN-control-runtime.md, "A
//! name bound by a table and receives"). The run-time queue (qsim.rs `send_to_name`) and the static schedule (sim.rs)
//! both deliver it so; a receive's `[tabread]` shows which side of the write it ran on. The suite's
//! `tests/patches/tabbind/` rows check the same shapes against libpd.
use super::super::*;
use crate::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn patch(pd: &str, compat: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", pd).expect("parses");
    p.compat = compat;
    desugar_gui(&p)
}

/// `boxes` (`(key, "obj 0 0 ..." | "msg ...")`) as a root canvas in this order, wired by key (outlet 0 into inlet 0).
fn raw_canvas(boxes: &[(&str, &str)], wires: &[(&str, &str)]) -> String {
    let at = |k: &str| boxes.iter().position(|(b, _)| *b == k).expect("box key");
    let mut s = String::from("#N canvas 0 0 450 300 10;\n");
    for (i, (_, r)) in boxes.iter().enumerate() {
        match r.strip_prefix("msg ") {
            Some(body) => s += &format!("#X msg {} 10 {};\n", i * 20, body),
            None => {
                s += &format!(
                    "#X {};\n",
                    r.replacen("obj 0 0", &format!("obj {} 40", i * 20), 1)
                )
            }
        }
    }
    for (a, b) in wires {
        s += &format!("#X connect {} 0 {} 0;\n", at(a), at(b));
    }
    s
}

/// The reader of every shape: `[r t]` reads point 1 of table `t` through `[t b] -> [1( -> [tabread t] -> [print rd]`.
const READER: [(&str, &str); 5] = [
    ("r", "obj 0 0 r t"),
    ("tb", "obj 0 0 t b"),
    ("one", "msg 1"),
    ("rd", "obj 0 0 tabread t"),
    ("pr", "obj 0 0 print rd"),
];
const READER_WIRES: [(&str, &str); 4] = [("r", "tb"), ("tb", "one"), ("one", "rd"), ("rd", "pr")];

/// `sender` boxes, then the reader, with the `table` boxes created first (`table_first`) or last.
fn shape(
    sender: &[(&'static str, &'static str)],
    tables: &[(&'static str, &'static str)],
    wires: &[(&'static str, &'static str)],
    table_first: bool,
) -> String {
    let mut b: Vec<(&str, &str)> = sender.iter().chain(READER.iter()).copied().collect();
    if table_first {
        b.splice(0..0, tables.iter().copied());
    } else {
        b.extend(tables.iter().copied());
    }
    let w: Vec<(&str, &str)> = wires.iter().chain(READER_WIRES.iter()).copied().collect();
    raw_canvas(&b, &w)
}

/// A load-time `[MSG(` sent to table `t` (4 points, zeros) by `[loadbang] -> [MSG( -> [s t]`.
fn load_msg(msg: &'static str, table_first: bool) -> String {
    shape(
        &[("lb", "obj 0 0 loadbang"), ("m", msg), ("s", "obj 0 0 s t")],
        &[("tab", "obj 0 0 table t 4")],
        &[("lb", "m"), ("m", "s")],
        table_first,
    )
}

/// The queue plan of `pd` in mode `m`, on a thread of `CTL_STACK_BYTES`.
fn queue(pd: &str, m: CompatMode) -> QueuePlan {
    let p = patch(pd, m);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || {
                ControlPlan::build(&p)
                    .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
            })
            .expect("spawns")
            .join()
            .expect("joins")
    })
    .unwrap_or_else(|e| panic!("{:?}: {}\n{}", m, e, pd))
}

/// The reference machine's prints over `ms` milliseconds at 48 kHz, as `label: atoms` lines.
fn run_lines(q: &QueuePlan, ms: u64) -> Vec<String> {
    q.run(48000.0, 48 * ms)
        .into_iter()
        .map(|(_, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!("{}: {}", l, s.join(" "))
        })
        .collect()
}

/// A load-time list: a receive created after the table reads point 1 before the write (0), one created before it
/// reads it after (6).
#[test]
fn a_load_list_follows_the_bind_order() {
    for m in PD_MODES {
        let q = queue(&load_msg("msg 0 5 6 7", true), m);
        assert_eq!(run_lines(&q, 1), ["rd: 0"], "{:?}", m);
        let q = queue(&load_msg("msg 0 5 6 7", false), m);
        assert_eq!(run_lines(&q, 1), ["rd: 6"], "{:?}", m);
    }
}

/// A float sent to the name writes nothing (`garray_list` returns on one atom): the receive reads the saved point.
#[test]
fn a_float_to_the_name_is_no_write() {
    for m in PD_MODES {
        for first in [true, false] {
            let q = queue(&load_msg("msg 5", first), m);
            assert_eq!(run_lines(&q, 1), ["rd: 0"], "{:?} {}", m, first);
        }
    }
}

/// `[metro 1000]` sends `[0 5 6 7(` to table `t` at load and at each tick; an unfed `[const 0(` into the same `[s t]`
/// makes the table run-time cells (prims.rs `pd_const_tables`), so the list writes them at message time. A receive
/// created after the table reads the points before each write (0, then 6), one created before it after (6, 6).
fn metro_list(table_first: bool) -> String {
    shape(
        &[
            ("lb", "obj 0 0 loadbang"),
            ("mt", "obj 0 0 metro 1000"),
            ("m", "msg 0 5 6 7"),
            ("c", "msg const 0"),
            ("s", "obj 0 0 s t"),
        ],
        &[("tab", "obj 0 0 table t 4")],
        &[("lb", "mt"), ("mt", "m"), ("m", "s"), ("c", "s")],
        table_first,
    )
}

#[test]
fn a_run_time_list_follows_the_bind_order() {
    for m in PD_MODES {
        let q = queue(&metro_list(true), m);
        assert_eq!(run_lines(&q, 1500), ["rd: 0", "rd: 6"], "{:?}", m);
        let q = queue(&metro_list(false), m);
        assert_eq!(run_lines(&q, 1500), ["rd: 6", "rd: 6"], "{:?}", m);
    }
}

/// The table's place: a `table` box's own serial; an `#X array`'s graph box's (the graph's `#X restore`, just after
/// the array), in a `[pd]` sub-patch or at the root.
#[test]
fn an_arrays_place_is_its_graphs() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 r t;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 r t;\n\
              #N canvas 0 0 450 300 (subpatch) 0;\n#X array t 4 float 3;\n#A 0 1 2 3 4;\n\
              #X coords 0 1 4 0 200 140 1;\n#X restore 20 20 graph;\n#X obj 10 50 r t;\n\
              #X restore 10 40 pd sub;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array u 4 float 3;\n\
              #A 0 1 2 3 4;\n#X coords 0 1 4 0 200 140 1;\n#X restore 20 80 graph;\n#X obj 10 100 r t;\n\
              #X obj 10 130 table v;\n";
    for m in PD_MODES {
        let p = patch(pd, m);
        let at = |name: &str| super::super::plan::pd_table_bind_serial(&p, name);
        // creation order: r (0), [pd sub]'s r (1), graph t (2), r (3), the sub box (4), graph u (5), r (6), table v (7)
        assert_eq!(
            [at("t"), at("u"), at("v"), at("x")],
            [Some(2), Some(5), Some(7), None],
            "{:?}",
            m
        );
    }
}

/// Two arrays in one graph: the patch keeps no record position to match them to it, so a write to a name one of them
/// shares with a receive keeps its refusal.
#[test]
fn an_array_without_a_known_place_is_refused() {
    let pd = "#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0 5;\n#X obj 10 70 s t;\n\
              #X obj 100 10 r t;\n#X obj 100 40 print rx;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
              #X array t 4 float 3;\n#A 0 1 2 3 4;\n#X array w 4 float 3;\n#A 0 1 2 3 4;\n\
              #X coords 0 1 4 0 200 140 1;\n#X restore 20 80 graph;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
              #X connect 3 0 4 0;\n";
    for m in PD_MODES {
        let p = patch(pd, m);
        assert_eq!(
            super::super::plan::pd_table_bind_serial(&p, "t"),
            None,
            "{:?}",
            m
        );
        match ControlPlan::build(&p) {
            Err(e) => assert!(
                e.text().contains(PD_TABLIST_ORDER_REFUSAL),
                "{:?}: {}",
                m,
                e
            ),
            Ok(_) => panic!("{:?}: expected the order refusal", m),
        }
    }
}

/// A `[pd]` sub-patch whose boxes a lowering pass dropped (MelSputter's `[pd dbl-pipe]`) is no graph: its boxes keep
/// their `Patch::nesting` entries, so the array still matches its own graph.
#[test]
fn an_emptied_sub_patch_is_no_graph() {
    let pd = "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 e 0;\n#X obj 10 10 r q;\n#X restore 10 10 pd e;\n\
              #X obj 10 40 r t;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array t 4 float 3;\n#A 0 1 2 3 4;\n\
              #X coords 0 1 4 0 200 140 1;\n#X restore 20 80 graph;\n";
    for m in PD_MODES {
        let mut p = patch(pd, m);
        let sub = crate::pdparse::SUB_BASE;
        let e = p
            .pd_canvases
            .iter()
            .find(|(_, c)| c.ordinal == 0)
            .map(|(k, _)| *k);
        p.nodes.retain(|n| Some(n.index.untyped() / sub) != e);
        // creation order: [pd e]'s r (0), the sub box (1), r (2), graph t (3)
        assert_eq!(
            super::super::plan::pd_table_bind_serial(&p, "t"),
            Some(3),
            "{:?}",
            m
        );
    }
}
