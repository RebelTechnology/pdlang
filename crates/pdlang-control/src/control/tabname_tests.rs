//! A run-time table name (`makefilename` -> `[set $1(`) into the control `tabread` / `tabread4` / `tabwrite`
//! (symvals.rs `pd_tab_names_q` / `pd_tab_set_rt`; docs/DESIGN-control-runtime.md section 71) on the queue's reference
//! machine: the lowering over the tables the id range names, Pd's "no such array" post for an id no table binds, the
//! open-set refusal, and the signal reader's unchanged refusal. The renders against libpd are the p204 rows of
//! the compliance test suite (tests/cases/vanobj.mk).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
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
        .collect()
}

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A `#X array` graph holding `vals`.
fn table(name: &str, vals: [u32; 3]) -> String {
    format!(
        "#N canvas 0 0 450 300 (subpatch) 0;\n#X array {} 3 float 1;\n#A 0 {} {} {};\n\
         #X coords 0 1 3 -1 200 140 1 0 0;\n#X restore 0 0 graph;\n",
        name, vals[0], vals[1], vals[2]
    )
}

/// A metro counter `0 .. k - 1`: its value names (`makefilename pn%d`) the table a `set $1` gives `cls pn`, then
/// reads its index (the same value); the tables are pn0 .. pn2 (values 10 + 10 i + j at point j).
fn patch(cls: &str, k: u32, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 mod {};\n\
         #X obj 0 0 t f f;\n#X obj 0 0 makefilename pn%d;\n#X msg 0 0 set \\$1;\n#X obj 0 0 {} pn;\n\
         #X obj 0 0 print r;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n\
         #X connect 5 1 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 5 0 8 0;\n\
         #X connect 8 0 9 0;\n#X connect 4 0 10 0;\n#X connect 10 0 11 0;\n",
        k, cls
    );
    for i in 0..3u32 {
        body += &table(&format!("pn{}", i), [10 + 10 * i, 11 + 10 * i, 12 + 10 * i]);
    }
    body += &table("pn", [1, 2, 3]);
    pt(&body, mode)
}

#[test]
fn a_run_time_set_id_selects_the_table_it_names() {
    for m in PD_MODES {
        let q = queue(&patch("tabread", 3, m));
        // ticks at 0 .. 40 ms: the counter i sets table pni and reads point i: 10, 21, 32, then again
        assert_eq!(
            prints(&q, 2000),
            ["r: 10", "r: 21", "r: 32", "r: 10", "r: 21"],
            "{:?}",
            m
        );
    }
}

#[test]
fn tabread4_follows_the_same_switch() {
    for m in PD_MODES {
        queue(&patch("tabread4", 3, m));
    }
}

#[test]
fn an_id_no_declared_table_binds_posts_no_such_array() {
    for m in PD_MODES {
        let q = queue(&patch("tabread", 4, m));
        assert_eq!(
            prints(&q, 2000),
            [
                "r: 10",
                "r: 21",
                "r: 32",
                "error: pn3: no such array",
                "r: 10"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn the_candidates_are_the_tables_the_range_allows() {
    let p = patch("tabread", 3, CompatMode::Libpd);
    let n = p.nodes.iter().find(|n| n.name == "tabread").expect("box");
    let all = pd_tab_set_names_rt(&p, n, &|_| true, false).expect("candidates");
    assert_eq!(
        all,
        (
            vec!["pn".into(), "pn0".into(), "pn1".into(), "pn2".into()],
            true
        )
    );
    let some = pd_tab_set_names_rt(&p, n, &|t| t == "pn1", true).expect("candidates");
    assert_eq!(some, (vec!["pn".into(), "pn1".into()], true));
}

#[test]
fn a_signal_reader_keeps_its_refusal_for_a_run_time_set() {
    let body =
        "#X obj 0 0 loadbang;\n#X msg 0 0 set \\$1;\n#X obj 0 0 tabread~ pn;\n#X obj 0 0 dac~;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
            .to_string()
            + &table("pn", [1, 2, 3]);
    for m in PD_MODES {
        let p = pt(&body, m);
        let n = p.nodes.iter().find(|n| n.name == "tabread~").expect("box");
        let e = pd_tab_set_names(&p, n).unwrap_err();
        assert!(
            e.text()
                .contains("with a `set` whose argument is not one constant plain symbol"),
            "{:?}: {}",
            m,
            e
        );
    }
}

#[test]
fn an_id_from_an_open_set_is_refused() {
    for m in PD_MODES {
        // `pn` and `x0` .. `x4095`: the ids span more than 4096
        let mut body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                    #X obj 0 0 mod 4096;\n#X obj 0 0 t f f;\n#X obj 0 0 sel 0 1;\n#X msg 0 0 symbol pn;\n\
                    #X msg 0 0 symbol pn;\n#X obj 0 0 makefilename x%d;\n#X obj 0 0 symbol;\n#X msg 0 0 set \\$1;\n\
                    #X obj 0 0 tabread pn;\n#X obj 0 0 print r;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                    #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 1 6 0;\n#X connect 6 0 7 0;\n\
                    #X connect 6 1 8 0;\n#X connect 6 2 9 0;\n#X connect 7 0 10 0;\n#X connect 8 0 10 0;\n\
                    #X connect 9 0 10 0;\n#X connect 10 0 11 0;\n#X connect 11 0 12 0;\n#X connect 5 0 12 0;\n\
                    #X connect 12 0 13 0;\n#X connect 4 0 14 0;\n#X connect 14 0 15 0;\n#X obj 0 0 makefilename y%d;\n\
                    #X connect 4 0 16 0;\n#X connect 16 0 10 0;\n"
            .to_string();
        body += &table("pn", [1, 2, 3]);
        let e = refusal(&pt(&body, m));
        assert!(e.contains(PD_TAB_NAME_OPEN_REFUSAL), "{:?}: {}", m, e);
    }
}
