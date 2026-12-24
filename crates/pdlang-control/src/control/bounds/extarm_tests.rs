//! Rule I's interval facts of the `makefilename` names over a plan in which a C external's outlet writes a state cell
//! ([`super::ext_arm_effects`], `build_queue::bq_mkfn_domains`; docs/DESIGN-control-runtime.md, the paragraph on the
//! external's arms): a cell an arm writes is unknown to the facts, as a loop's cells are, so a name the load makes from
//! other values still folds; a name input an arm reaches, or whose value an arm's cell gives, is refused naming its box;
//! an arm that enqueues is refused naming the external.
//!
//! The external is the fixture class `pfxacos` (`crates/pdlang-control/testdata/extpath/fixtures/pfxacos.desc`: one float outlet,
//! a float method, slot 1), run on the reference machine with a scripted answer. Each patch's loadbang runs, right to
//! left: `[0.5(` into the external, whose outlet stores into an `[f]`'s right inlet; `[3(` into `[makefilename n%d]`,
//! which names a nameless `[s]`; then a `[metro 100]`, whose tick bangs the `[f]`.
use super::super::*;
use super::{ext_arm_effects, EXT_ARM_NAME_REFUSAL, EXT_ARM_TIMED_REFUSAL};
use crate::pdparse::CompatMode;
use pdlang_front::diag::Diag;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

fn pt(body: &str, mode: CompatMode) -> Patch {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxacos"]).expect("the fixture loads");
    });
    let mut p =
        crate::pdtree::parse_patch_file("t.pd", &format!("#N canvas 0 0 900 700 10;\n{}", body))
            .expect("parses");
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> Result<QueuePlan, Diag> {
    ControlPlan::build(&desugar_gui(p))
        .map(|c| c.expect("engaged").queue.expect("a run-time queue plan"))
}

fn refusal(p: &Patch) -> String {
    match queue(p) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// Objects: 0 `loadbang`, 1 `t b b b`, 2 `0.5(`, 3 `pfxacos`, 4 `f`, 5 `3(`, 6 `makefilename n%d`, 7 `s`,
/// 8 `metro 100`, 9 `r n3`, 10 `print x`. The metro's tick sends the stored value to `n3`.
const STORE: &str = "#X obj 20 20 loadbang;
#X obj 20 60 t b b b;
#X msg 200 100 0.5;
#X obj 200 140 pfxacos;
#X obj 20 180 f;
#X msg 120 100 3;
#X obj 120 140 makefilename n%d;
#X obj 20 220 s;
#X obj 20 140 metro 100;
#X obj 300 20 r n3;
#X obj 300 60 print x;
#X connect 0 0 1 0;
#X connect 1 2 2 0;
#X connect 2 0 3 0;
#X connect 3 0 4 1;
#X connect 1 1 5 0;
#X connect 5 0 6 0;
#X connect 6 0 7 1;
#X connect 1 0 8 0;
#X connect 8 0 4 0;
#X connect 4 0 7 0;
#X connect 9 0 10 0;
";

/// Records every call and answers a float method (slot 1) with ten times its float out of outlet 0.
struct Times10 {
    calls: Vec<(u32, u32, Vec<f32>)>,
}

impl ExtHost for Times10 {
    fn call(&mut self, inst: u32, method: u32, args: &[f32]) -> Vec<(u32, Vec<f32>)> {
        self.calls.push((inst, method, args.to_vec()));
        match (method, args) {
            (1, [x]) => vec![(0, vec![x * 10.0])],
            _ => Vec::new(),
        }
    }
}

fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    let mut h = Times10 { calls: Vec::new() };
    q.run_ext(48000.0, samples, &mut h)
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
            format!("@{} {}: {}", t, label, v.join(" "))
        })
        .collect()
}

#[test]
fn an_external_storing_a_cell_beside_a_load_made_name_builds_and_its_name_folds() {
    for mode in PD_MODES {
        let q = queue(&pt(STORE, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e.into_text()));
        assert_eq!(q.exts.len(), 1, "{:?}", mode);
        // 100 ms is 4800 samples: the ticks at 0 and 4800 each send the stored 5 through the folded name `n3`
        assert_eq!(
            prints(&q, 6000),
            vec!["@0 x: 5".to_string(), "@4800 x: 5".to_string()],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_cells_an_arm_writes_are_listed_and_a_plain_store_arm_enqueues_nothing() {
    let p = pt(STORE, CompatMode::Pdlang);
    let q = queue(&p).expect("lowers");
    let (cells, timed) = ext_arm_effects(&q.targets);
    assert_eq!(timed, None);
    assert_eq!(cells.len(), 1, "the `[f]`'s cell: {:?}", cells);
}

/// [`STORE`] with the metro's tick through the `[f]` into the `makefilename` (`4 0 6 0`) instead of the send: the
/// name's value is the cell the arm writes, which the facts do not bound. Folding it to the load's `n3` would be
/// wrong from the first tick on (the arm stored 5): it is refused naming the `makefilename`, whose input is open.
#[test]
fn a_cell_an_arm_writes_into_the_makefilename_is_not_folded_but_refused_naming_the_box() {
    let body = STORE.replace("#X connect 4 0 7 0;\n", "#X connect 4 0 6 0;\n");
    for mode in PD_MODES {
        let e = refusal(&pt(&body, mode));
        assert!(
            e.contains("`makefilename` (node 6)")
                && e.contains(crate::control::symvals::makefilename::PD_MKFN_OPEN_REFUSAL),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// The external's outlet straight into the `makefilename` (`3 0 6 0`): the box's recorded input lies in the arm, which
/// the domains do not read, so it is refused naming the `makefilename`.
#[test]
fn an_arm_reaching_the_makefilename_input_is_refused_naming_the_box() {
    let body = STORE.replace("#X connect 3 0 4 1;\n", "#X connect 3 0 6 0;\n");
    for mode in PD_MODES {
        let e = refusal(&pt(&body, mode));
        let what = EXT_ARM_NAME_REFUSAL.replace("{}", "");
        let (head, tail) = what.split_at(what.find("  ").expect("the analysis' place"));
        assert!(
            e.contains("`makefilename` (node 6)")
                && e.contains(head)
                && e.contains(tail.trim_start()),
            "{:?}: {}",
            mode,
            e
        );
    }
}

/// The external's outlet into a `[delay 5]` (`3 0 11 0`) besides the `[f]`: an arm that enqueues is refused naming the
/// external.
#[test]
fn an_arm_that_enqueues_stays_refused_naming_the_external() {
    let body = format!(
        "{}#X obj 200 180 delay 5;\n#X obj 200 220 print late;\n#X connect 3 0 11 0;\n#X connect 11 0 12 0;\n",
        STORE
    );
    for mode in PD_MODES {
        let e = refusal(&pt(&body, mode));
        let what = EXT_ARM_TIMED_REFUSAL.replace("{}", "");
        let (head, tail) = what.split_at(what.find("  ").expect("the analysis' place"));
        assert!(
            e.contains("`pfxacos` (node 3)") && e.contains(head) && e.contains(tail.trim_start()),
            "{:?}: {}",
            mode,
            e
        );
    }
}
