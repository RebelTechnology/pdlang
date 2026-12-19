//! Run-time symbol values on the pd-mode queue (symvals.rs): the static table, `[symbol]`'s cell, `sel` on ids and
//! the refusals that name every other consumer. Run through `desugar_gui` and `ControlPlan::build` on the queue's
//! reference machine; the renders against libpd are the p193 rows of the compliance test suite
//! (tests/cases/vanobj.mk, the patches in tests/patches/vanobj).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PROBES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/vanobj");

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

/// A probe of step S1 part 2 (a p194 row of tests/cases/vanobj.mk).
fn probe194(row: &str, mode: CompatMode) -> Patch {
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

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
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

/// The run-time queue's refusal of `p` (the static schedule's own refusal of the metro is the outer diagnostic).
fn refusal(p: &Patch) -> String {
    match build_queue(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// A metro (10 ms) whose tick first stores the next of `symbol foo` / `bar` / `baz` into `[symbol]`'s right inlet
/// (object 3), then bangs it (object 3 outlet 0 is free for the caller's `tail`, its objects numbered from 15).
fn cell_patch(tail: &str, mode: CompatMode) -> Patch {
    let body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 t b b;\n#X obj 0 0 symbol;\n#X obj 0 0 f;\n\
         #X obj 0 0 + 1;\n#X obj 0 0 mod 3;\n#X obj 0 0 sel 0 1 2;\n#X msg 0 0 symbol foo;\n\
         #X msg 0 0 symbol bar;\n#X msg 0 0 symbol baz;\n#X obj 0 0 sig~;\n#X obj 0 0 *~ 0.05;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 r pin;\n{}\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n\
         #X connect 4 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 7 1 9 0;\n#X connect 7 2 10 0;\n\
         #X connect 8 0 3 1;\n#X connect 9 0 3 1;\n#X connect 10 0 3 1;\n#X connect 2 0 3 0;\n\
         #X connect 6 0 11 0;\n#X connect 11 0 12 0;\n#X connect 12 0 13 0;\n",
        tail
    );
    pt(&body, mode)
}

#[test]
fn the_table_starts_with_the_empty_symbol_and_gives_one_id_per_string_in_first_use_order() {
    let mut t = SymTab::default();
    assert!(
        t.names().is_empty(),
        "no id given: no table (unchanged layout)"
    );
    assert_eq!(t.intern("b"), 1);
    assert_eq!(t.intern(""), 0, "id 0 is the empty symbol");
    assert_eq!(t.intern("a"), 2);
    assert_eq!(t.intern("b"), 1, "equal strings are one id");
    assert_eq!(t.intern("a"), 2);
    assert_eq!(t.names(), ["", "b", "a"]);
    let mut e = SymTab::default();
    assert_eq!(e.intern(""), 0);
    assert_eq!(e.names(), [""]);
}

#[test]
fn a_symbol_cell_stores_on_its_right_inlet_and_outputs_the_id_on_a_bang() {
    for m in PD_MODES {
        let p = cell_patch("#X obj 0 0 print s;\n#X connect 3 0 15 0;\n", m);
        let q = queue(&p);
        // The table: the empty symbol, then each string once, in the order the generation first needs them (the
        // `sel 0 1 2` cases are generated last case first).
        assert_eq!(q.syms, ["", "baz", "bar", "foo"], "{:?}", m);
        let pr = prints(&q, 48000 * 6 / 100);
        assert_eq!(
            pr[..5],
            [
                "s: symbol foo",
                "s: symbol bar",
                "s: symbol baz",
                "s: symbol foo",
                "s: symbol bar"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn sel_compares_ids_and_its_reject_outlet_passes_the_id_on() {
    // `sel bar foo`: case 0 bar, case 1 foo, the reject outlet 2 into a print; `baz` is no case.
    let tail = "#X obj 0 0 sel bar foo;\n#X obj 0 0 print hb;\n#X obj 0 0 print hf;\n#X obj 0 0 print rej;\n\
                #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 15 1 17 0;\n#X connect 15 2 18 0;\n";
    for m in PD_MODES {
        let q = queue(&cell_patch(tail, m));
        let pr = prints(&q, 48000 * 4 / 100);
        assert_eq!(
            pr[..4],
            ["hf: bang", "hb: bang", "rej: symbol baz", "hf: bang"],
            "{:?}",
            m
        );
        // The dispatch compares the stored id with each case's id as f32 bits, the first case first.
        let ids: Vec<u32> = ["bar", "foo"]
            .iter()
            .map(|s| q.syms.iter().position(|x| x == s).expect("in the table") as u32)
            .collect();
        let mut seen = Vec::new();
        fn walk(b: &[QStmt], seen: &mut Vec<u32>) {
            for s in b {
                if let QStmt::If(c, a, e) = s {
                    if let QCond::BitsEq(QV::L(_), h) = c {
                        seen.push(*h);
                    }
                    walk(a, seen);
                    walk(e, seen);
                }
            }
        }
        for t in &q.targets {
            walk(&t.body, &mut seen);
        }
        let want: Vec<u32> = ids.iter().map(|k| (*k as f32).to_bits()).collect();
        assert!(
            seen.windows(2).any(|w| w == want.as_slice()),
            "{:?}: {:?} in {:?}",
            m,
            want,
            seen
        );
    }
}

#[test]
fn a_sel_whose_first_argument_is_a_float_rejects_every_symbol_and_a_float_argument_of_a_symbol_sel_is_empty(
) {
    // `sel 1 2` never matches a symbol; `sel baz 0`'s float case is the empty symbol, which the cell never holds.
    let tail = "#X obj 0 0 sel 1 2;\n#X obj 0 0 print f1;\n#X obj 0 0 print f2;\n#X obj 0 0 print frej;\n\
                #X obj 0 0 sel baz 0;\n#X obj 0 0 print hbaz;\n#X obj 0 0 print hempty;\n#X obj 0 0 print srej;\n\
                #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 15 1 17 0;\n#X connect 15 2 18 0;\n\
                #X connect 3 0 19 0;\n#X connect 19 0 20 0;\n#X connect 19 1 21 0;\n#X connect 19 2 22 0;\n";
    for m in PD_MODES {
        let q = queue(&cell_patch(tail, m));
        let pr = prints(&q, 48000 * 3 / 100);
        assert_eq!(
            pr[..6],
            [
                "frej: symbol foo",
                "srej: symbol foo",
                "frej: symbol bar",
                "srej: symbol bar",
                "frej: symbol baz",
                "hbaz: bang"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_made_symbol_equal_to_a_constant_takes_the_constants_case() {
    // p193k_rejchain: `sel a` -> reject -> `sel b` -> reject -> another `[symbol]` -> print.
    for m in PD_MODES {
        let q = queue(&probe("p193k_rejchain", m));
        let pr = prints(&q, 48000 * 5 * 9 / 1000);
        assert_eq!(
            pr[..5],
            [
                "a: bang",
                "b: bang",
                "rest: symbol c",
                "rest: symbol d",
                "a: bang"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_symbol_cells_left_inlet_follows_pds_methods() {
    // p193f_any: a float stores `float`, `foo 1 2` stores `foo`, `list a` stores `a`, `list 1 2` stores `list`.
    for m in PD_MODES {
        let q = queue(&probe("p193f_any", m));
        let pr = prints(&q, 48000 * 5 / 100);
        assert_eq!(
            pr[..10],
            [
                "s: symbol float",
                "isfloat: bang",
                "s: symbol foo",
                "isfoo: bang",
                "s: symbol a",
                "isa: bang",
                "s: symbol list",
                "islist: bang",
                "s: symbol bar",
                "rej: symbol bar"
            ],
            "{:?}",
            m
        );
    }
}

#[test]
fn every_other_consumer_of_a_run_time_symbol_is_refused_by_name() {
    // (A float-only `pack` takes one as Pd does, "pack_symbol: wrong type": simmsgtype_tests.rs.)
    let cases = [
        ("#X obj 0 0 f;\n", "`@hv __var`", QUEUE_SYMID_REFUSAL),
        // `unpack`'s slices would make a lone symbol atom a selector.
        (
            "#X obj 0 0 unpack f f;\n",
            "`@hv __slice`",
            QUEUE_SYMID_REFUSAL,
        ),
    ];
    for m in PD_MODES {
        for (obj, name, why) in cases {
            let tail = format!(
                "{}#X obj 0 0 print o;\n#X connect 3 0 15 0;\n#X connect 15 0 16 0;\n",
                obj
            );
            let e = build_queue(&desugar_gui(&cell_patch(&tail, m)))
                .err()
                .unwrap_or_else(|| panic!("{:?} {}: lowered", m, obj));
            assert!(
                e.text().contains(name) && e.text().contains(why),
                "{:?} {}: {}",
                m,
                obj,
                e
            );
        }
    }
}

#[test]
fn a_symbol_cell_refuses_what_vanilla_pd_does_not_create_or_posts_about() {
    for m in PD_MODES {
        // A float into the right (symbol) inlet: Pd posts "inlet: expected 'symbol'".
        let e = refusal(&cell_patch(
            "#X msg 0 0 5;\n#X connect 2 0 15 0;\n#X connect 15 0 3 1;\n",
            m,
        ));
        assert!(e.contains(PD_SYMBOL_IN1_REFUSAL), "{:?}: {}", m, e);
        // A nonzero number as the creation argument: Pd does not create the box.
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 symbol 5;\n#X obj 0 0 print s;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            m,
        );
        let e = refusal(&p);
        assert!(e.contains(PD_SYMBOL_ARG_REFUSAL), "{:?}: {}", m, e);
    }
}

#[test]
fn a_symbol_message_with_a_float_argument_stores_the_empty_symbol_in_either_inlet() {
    // Pd's `pd_typedmess` gives the symbol method the empty symbol unless the first argument is a symbol. On each
    // tick the right inlet first stores `foo`, then `t b b`'s left outlet sends `symbol 5` (connected first) and
    // bangs the cell.
    let print = "#X obj 0 0 print o;\n#X connect 3 0 16 0;\n";
    let left = format!(
        "#X msg 0 0 symbol 5;\n{}#X connect 2 0 15 0;\n#X connect 15 0 3 0;\n",
        print
    );
    for pr in cell_prints(&left, 25) {
        assert_eq!(
            pr[..4],
            ["o: symbol ", "o: symbol ", "o: symbol ", "o: symbol "]
        );
    }
    let right = format!(
        "#X msg 0 0 symbol 5;\n{}#X connect 2 0 15 0;\n#X connect 15 0 3 1;\n",
        print
    );
    for pr in cell_prints(&right, 25) {
        assert_eq!(pr[..2], ["o: symbol ", "o: symbol "]);
    }
    // The word `bang` as the argument is not carried as a symbol: still refused.
    for m in PD_MODES {
        let e = refusal(&cell_patch(
            "#X msg 0 0 symbol bang;\n#X connect 2 0 15 0;\n#X connect 15 0 3 0;\n",
            m,
        ));
        assert!(e.contains(PD_SYMBOL_MSG_REFUSAL), "{:?}: {}", m, e);
    }
}

/// `cell_patch` with `tail`, its prints over `ms` milliseconds in both pd modes.
fn cell_prints(tail: &str, ms: u64) -> Vec<Vec<String>> {
    PD_MODES
        .iter()
        .map(|m| prints(&queue(&cell_patch(tail, *m)), 48000 * ms / 1000))
        .collect()
}

#[test]
fn a_trigger_s_outlet_casts_and_an_a_outlet_passes_a_run_time_symbol() {
    // `t a s b f` on the cell's `symbol <id>`, outlets right to left; `t s` of a float reads `float`, of a bang
    // `symbol` (Pd's `trigger_list`).
    let tail = "#X obj 0 0 t a s b f;\n#X obj 0 0 print a;\n#X obj 0 0 print s;\n#X obj 0 0 print b;\n\
                #X obj 0 0 print f;\n#X obj 0 0 t s s;\n#X obj 0 0 print ns;\n#X obj 0 0 print bs;\n\
                #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 15 1 17 0;\n#X connect 15 2 18 0;\n\
                #X connect 15 3 19 0;\n#X connect 4 0 20 0;\n#X connect 20 1 21 0;\n#X obj 0 0 t s;\n\
                #X connect 2 0 23 0;\n#X connect 23 0 22 0;\n";
    for pr in cell_prints(tail, 15) {
        assert_eq!(
            pr[..6],
            [
                "ns: symbol float",
                "bs: symbol symbol",
                "f: 0",
                "b: bang",
                "s: symbol foo",
                "a: symbol foo"
            ],
            "{:?}",
            pr
        );
    }
}

#[test]
fn a_pack_symbol_slot_holds_a_run_time_symbol_and_starts_as_symbol() {
    // `pack f s`: the counter into the left inlet outputs the slot before the tick's bang stores the new id.
    let tail = "#X obj 0 0 pack f s;\n#X obj 0 0 print p;\n#X obj 0 0 pack s;\n#X obj 0 0 print one;\n\
                #X connect 4 0 15 0;\n#X connect 3 0 15 1;\n#X connect 15 0 16 0;\n#X connect 3 0 17 0;\n\
                #X connect 17 0 18 0;\n";
    for pr in cell_prints(tail, 25) {
        assert_eq!(
            pr[..5],
            [
                "p: 0 symbol",
                "one: symbol foo",
                "p: 1 foo",
                "one: symbol bar",
                "p: 2 bar"
            ],
            "{:?}",
            pr
        );
    }
}

#[test]
fn a_message_boxs_dollar_names_the_symbol_message_argument() {
    // Pd's `$1` of `symbol x` is `x`: `symbol $1` relays it, `$1 7` makes `x` the selector, `7 $1` a list.
    let tail = "#X msg 0 0 symbol \\$1;\n#X obj 0 0 print sd;\n#X msg 0 0 \\$1 7;\n#X obj 0 0 print a7;\n\
                #X msg 0 0 7 \\$1;\n#X obj 0 0 print f7;\n\
                #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 3 0 17 0;\n#X connect 17 0 18 0;\n\
                #X connect 3 0 19 0;\n#X connect 19 0 20 0;\n";
    for pr in cell_prints(tail, 5) {
        assert_eq!(
            pr[..3],
            ["sd: symbol foo", "a7: foo 7", "f7: 7 foo"],
            "{:?}",
            pr
        );
    }
}

#[test]
fn a_constant_symbol_messages_dollar_is_its_argument_in_the_pd_modes_and_hvccs_atom_in_hvcc_mode() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X msg 0 0 symbol foo;\n#X msg 0 0 \\$1;\n\
                #X obj 0 0 print d;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n";
    for m in PD_MODES {
        assert_eq!(prints(&queue(&pt(body, m)), 480)[0], "d: foo", "{:?}", m);
    }
    assert_eq!(
        prints(&queue(&pt(body, CompatMode::Hvcc)), 480)[0],
        "d: symbol"
    );
}

#[test]
fn route_matches_a_run_time_selector_and_symbol_for_a_symbol_message() {
    // `$1 5` makes the id the selector: `route foo bar` sends the rest (`5`), the reject outlet the whole message.
    // `symbol <id>` into `route symbol` matches `symbol`; `route foo` rejects it (its selector is `symbol`).
    let tail = "#X msg 0 0 \\$1 5;\n#X obj 0 0 route foo bar;\n#X obj 0 0 print rf;\n#X obj 0 0 print rb;\n\
                #X obj 0 0 print rr;\n#X obj 0 0 route symbol;\n#X obj 0 0 print rs;\n#X obj 0 0 route foo;\n\
                #X obj 0 0 print xr;\n\
                #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n#X connect 16 1 18 0;\n\
                #X connect 16 2 19 0;\n#X connect 3 0 20 0;\n#X connect 20 0 21 0;\n#X connect 3 0 22 0;\n\
                #X connect 22 1 23 0;\n";
    for pr in cell_prints(tail, 25) {
        assert_eq!(
            pr[..9],
            [
                "rf: 5",
                "rs: symbol foo",
                "xr: symbol foo",
                "rb: 5",
                "rs: symbol bar",
                "xr: symbol bar",
                "rr: baz 5",
                "rs: symbol baz",
                "xr: symbol baz"
            ],
            "{:?}",
            pr
        );
    }
}

#[test]
fn a_one_argument_sels_right_inlet_sets_the_compared_value() {
    // p194k_sel1f: `sel 1`'s right inlet set to 0 / 2 by the counter, `sel foo`'s to `foo` by a constant.
    for m in PD_MODES {
        let pr = prints(&queue(&probe194("p194k_sel1f", m)), 48000 * 33 / 1000);
        assert_eq!(
            pr[..6],
            [
                "smiss: symbol bar",
                "fhit: bang",
                "fmiss: 1",
                "shit: bang",
                "fhit: bang",
                "smiss: symbol bar"
            ],
            "{:?}: {:?}",
            m,
            pr
        );
    }
    // p194g_sel1: the right inlet set by a run-time id.
    for m in PD_MODES {
        let pr = prints(&queue(&probe194("p194g_sel1", m)), 48000 * 17 / 1000);
        assert_eq!(
            pr[..3],
            ["sr: symbol foo", "fhit: bang", "hit: bang"],
            "{:?}: {:?}",
            m,
            pr
        );
    }
}

#[test]
fn the_part_2_consumers_refuse_what_vanilla_pd_posts_about() {
    let cases = [
        // A run-time selector into `sel` (no method) and into a `trigger` float outlet.
        (
            "#X msg 0 0 \\$1;\n#X obj 0 0 sel foo;\n#X obj 0 0 print o;\n\
             #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 0 17 0;\n",
            PD_SEL_ANY_REFUSAL,
        ),
        (
            "#X msg 0 0 \\$1;\n#X obj 0 0 t b f;\n#X obj 0 0 print o;\n\
             #X connect 3 0 15 0;\n#X connect 15 0 16 0;\n#X connect 16 1 17 0;\n",
            PD_TRIGGER_ANY_REFUSAL,
        ),
        // (A message box's `float` message whose argument is a symbol never reaches `t s` or a one-argument `sel`:
        // the box's responder drops it with Pd's bad-arguments post, simmsgtype_tests.rs.)
        // A symbol into a `pack` float slot; a pointer slot.
        (
            "#X obj 0 0 pack f s;\n#X obj 0 0 print o;\n#X connect 3 0 15 0;\n#X connect 15 0 16 0;\n",
            PD_PACK_MSG_REFUSAL,
        ),
        (
            "#X obj 0 0 pack s p;\n#X obj 0 0 print o;\n#X connect 3 0 15 0;\n#X connect 15 0 16 0;\n",
            PD_PACK_ARG_REFUSAL,
        ),
        // A list of a run-time float and a run-time symbol into `route` (hvcc's hash test on the float).
        (
            "#X obj 0 0 pack f s;\n#X obj 0 0 route 1;\n#X obj 0 0 print o;\n#X connect 4 0 15 0;\n\
             #X connect 3 0 15 1;\n#X connect 15 0 16 0;\n#X connect 16 1 17 0;\n",
            QUEUE_SYMID_ROUTE_REFUSAL,
        ),
    ];
    for m in PD_MODES {
        for (tail, why) in cases {
            let e = refusal(&cell_patch(tail, m));
            assert!(e.contains(why), "{:?} {}: {}", m, tail, e);
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_refusal_and_a_plan_without_a_run_time_symbol_has_no_table() {
    let e = refusal(&cell_patch(
        "#X obj 0 0 print s;\n#X connect 3 0 15 0;\n",
        CompatMode::Hvcc,
    ));
    assert!(e.contains(QUEUE_VALUE_REFUSAL), "{}", e);
    for m in PD_MODES {
        let p = pt(
            "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 print n;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n",
            m,
        );
        assert!(queue(&p).syms.is_empty(), "{:?}", m);
    }
}

/// A one-argument symbol `route` with its right inlet wired (`PD_ROUTE1`, Pd's `symbolinlet_new` on the case): a host
/// bang into `[r go] -> [t b b b b b b b]` sends, right outlet first, `symbol bar` into the right inlet, `bar 2` and
/// `foo 1` into the left, `symbol list` into the right, `1 2` into the left, a bang into the right (Pd's
/// `inlet_wrong` post, the case kept) and `list a` into the left (one symbol: keyed `symbol`, so rejected).
#[test]
fn pd_symbol_route1_sets_routes_and_posts() {
    let b = "#X obj 10 10 r go;\n#X obj 10 30 t b b b b b b b;\n#X msg 10 60 symbol bar;\n#X msg 10 80 bar 2;\n\
             #X msg 10 100 foo 1;\n#X msg 10 120 symbol list;\n#X msg 10 140 1 2;\n#X msg 10 160 bang;\n\
             #X msg 10 180 list a;\n#X obj 10 210 route foo;\n#X obj 10 240 print A;\n#X obj 100 240 print B;\n\
             #X connect 0 0 1 0;\n#X connect 1 6 2 0;\n#X connect 1 5 3 0;\n#X connect 1 4 4 0;\n\
             #X connect 1 3 5 0;\n#X connect 1 2 6 0;\n#X connect 1 1 7 0;\n#X connect 1 0 8 0;\n\
             #X connect 2 0 9 1;\n#X connect 3 0 9 0;\n#X connect 4 0 9 0;\n#X connect 5 0 9 1;\n\
             #X connect 6 0 9 0;\n#X connect 7 0 9 1;\n#X connect 8 0 9 0;\n#X connect 9 0 10 0;\n\
             #X connect 9 1 11 0;\n";
    for mode in PD_MODES {
        let q = queue(&pt(b, mode));
        let events: Vec<HostEvent> = vec![Err(64), Ok((hv_hash_str("go"), 0.0, vec![])), Err(64)];
        let got: Vec<String> = q
            .run_host(48000.0, &events)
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
        assert_eq!(
            got,
            [
                "A: 2",
                "B: foo 1",
                "A: 1 2",
                "error: inlet: expected 'symbol' but got 'bang'",
                "B: symbol a",
            ],
            "{:?}",
            mode
        );
    }
}

/// A host list into a one-argument `sel 3` whose right inlet is wired: Pd's `obj_list` (src/m_obj.c) sends atom 1 into
/// the right inlet, drops the atoms past it, then sends atom 0 into the left inlet.
#[test]
fn pd_sel1_list_spreads_over_the_inlets() {
    let b = "#X obj 10 10 r go;\n#X obj 100 10 r k;\n#X obj 10 40 sel 3;\n#X obj 10 70 print A;\n\
             #X obj 100 70 print B;\n#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n\
             #X connect 2 1 4 0;\n";
    for mode in PD_MODES {
        let q = queue(&pt(b, mode));
        for (list, want) in [
            (vec![3.0, 5.0], "B"),
            (vec![5.0, 5.0], "A"),
            (vec![1.0, 2.0, 1.0], "B"),
        ] {
            let events: Vec<HostEvent> =
                vec![Err(64), Ok((hv_hash_str("go"), 0.0, list.clone())), Err(64)];
            let got: Vec<String> = q
                .run_host(48000.0, &events)
                .0
                .into_iter()
                .map(|(_, l, _)| l)
                .collect();
            assert_eq!(got, [want], "{:?} {:?}", mode, list);
        }
    }
}

/// A one-argument `route` whose right inlet is wired (`PD_ROUTE1`) sends a case's `float`-led rest with
/// `outlet_anything`, which the receiver reads as the float (`pd_typedmess`): `foo float 5` out of `[route foo]` (its
/// case set to `foo` there) prints `5` and makes `[+ 1]` send 6, `bar float 7` is rejected whole; `[route foo]` whose
/// case the right inlet sets to `bar` sends `7` for `bar float 7`; `[route 1]` given `2` there sends `6` for
/// `2 float 6`. libpd's trace: tests/cases/rtfloat.mk p372a_q.
#[test]
fn pd_route1_sends_a_float_led_case_as_the_float() {
    let b = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 t b b b b b b b;\n\
             #X msg 0 0 symbol foo;\n#X msg 0 0 foo float 5;\n#X msg 0 0 bar float 7;\n#X obj 0 0 route foo;\n\
             #X obj 0 0 + 1;\n#X obj 0 0 print P;\n#X obj 0 0 print Q;\n#X obj 0 0 print R;\n#X msg 0 0 2;\n\
             #X msg 0 0 2 float 6;\n#X obj 0 0 route 1;\n#X obj 0 0 print S;\n#X msg 0 0 symbol bar;\n\
             #X obj 0 0 route foo;\n#X obj 0 0 print T;\n#X msg 0 0 bar float 7;\n#X obj 0 0 osc~ 440;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 6 3 0;\n\
             #X connect 3 0 6 1;\n#X connect 2 5 4 0;\n#X connect 4 0 6 0;\n#X connect 2 4 5 0;\n\
             #X connect 5 0 6 0;\n#X connect 6 0 7 0;\n#X connect 7 0 8 0;\n#X connect 6 0 9 0;\n\
             #X connect 6 1 10 0;\n#X connect 2 3 11 0;\n#X connect 11 0 13 1;\n#X connect 2 2 12 0;\n\
             #X connect 12 0 13 0;\n#X connect 13 0 14 0;\n#X connect 2 1 15 0;\n#X connect 15 0 16 1;\n\
             #X connect 2 0 18 0;\n#X connect 18 0 16 0;\n#X connect 16 0 17 0;\n#X connect 19 0 20 0;\n";
    for mode in PD_MODES {
        let got = prints(&queue(&pt(b, mode)), 240);
        assert_eq!(
            got,
            ["P: 6", "Q: 5", "R: bar float 7", "S: 6", "T: 7"],
            "{:?}",
            mode
        );
    }
}

/// The message boxes whose list makes a one-case `sel` a [`PD_SEL1`] ([`pd_list_may_reach`]): a part of two or more
/// atoms led by a number or a `$` argument, or `list` and two or more atoms; not `list 5`, a selector's message or a
/// `;` part.
#[test]
fn a_message_box_sends_a_list_of_two_atoms() {
    let t = |s: &str| -> Vec<String> { s.split(' ').map(str::to_string).collect() };
    for (body, want) in [
        ("2 4", true),
        ("list 2 4", true),
        ("\\$1 4", true),
        ("5 \\, 1 2", true),
        ("list 5", false),
        ("5", false),
        ("foo 1 2", false),
        ("symbol foo", false),
        ("5 \\; r 1 2", false),
    ] {
        assert_eq!(super::msg_may_list(&t(body)), want, "{}", body);
    }
}
