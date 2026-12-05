//! The run-time queue's interval fold (`qrange.rs`): the sets it keeps, the cases and comparisons it decides, and the
//! plans it gives. `tests/cases/msgfold.mk` renders `tests/patches/msgfold/msgfold-chip.pd` against libpd.
use super::{decide_cmp, R};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const PATCHES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/patches/msgfold");

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn probe(row: &str, mode: CompatMode) -> Patch {
    let path = format!("{}/{}.pd", PATCHES, row);
    let text = std::fs::read_to_string(&path).expect("probe file");
    let mut p = crate::pdtree::load_patch_file(&path, &text).expect("loads");
    p.compat = mode;
    p
}

/// `build_queue` on a thread of the control plan's stack size (the probes loop through boxes).
fn queue(p: &Patch) -> Result<QueuePlan, String> {
    let p = desugar_gui(p);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(CTL_STACK_BYTES)
            .spawn_scoped(s, || build_queue(&p))
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms`, in order, for the host events `events`.
fn prints(q: &QueuePlan, events: &[HostEvent]) -> Vec<String> {
    q.run_host(48000.0, events)
        .0
        .into_iter()
        .map(|(_, l, v)| {
            format!(
                "{}: {}",
                l,
                v.iter().map(tval_text).collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

/// A bang into `[r name]` at the start of each of `n` blocks of 512 samples.
fn bangs(name: &str, n: usize) -> Vec<HostEvent> {
    let mut e = Vec::new();
    for _ in 0..n {
        e.push(Ok((hv_hash_str(name), 0.0, vec![])));
        e.push(Err(512));
    }
    e
}

/// A float `v` into `[r name]`, then a block.
fn float(name: &str, v: f32) -> Vec<HostEvent> {
    vec![Ok((hv_hash_str(name), 0.0, vec![v])), Err(512)]
}

/// Every `select` / `route` case constant (`If(BitsEq(_, bits))`) of the plan's targets and procs.
fn case_bits(q: &QueuePlan) -> Vec<u32> {
    fn walk(b: &[QStmt], v: &mut Vec<u32>) {
        for s in b {
            match s {
                QStmt::If(c, a, e) => {
                    if let QCond::BitsEq(_, h) = c {
                        v.push(*h);
                    }
                    walk(a, v);
                    walk(e, v);
                }
                QStmt::Loop { body, .. } => walk(body, v),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut v);
    }
    for p in &q.procs {
        walk(&p.body, &mut v);
    }
    v
}

fn range(lo: f32, hi: f32) -> R {
    R::k(lo).join(&R::k(hi))
}

#[test]
fn a_case_outside_the_set_is_excluded_and_one_inside_is_not() {
    let r = range(0.0, 8.0);
    assert!(r.excludes_bits(12.0f32.to_bits()));
    assert!(r.excludes_bits((-1.0f32).to_bits()));
    assert!(!r.excludes_bits(4.0f32.to_bits()));
    assert!(!r.excludes_bits(0.0f32.to_bits()));
    assert!(!r.excludes_bits(8.0f32.to_bits()));
    // an integer set never takes a fraction inside its bounds; a set of any float may
    assert!(r.excludes_bits(2.5f32.to_bits()));
    let f = R::k(0.5).join(&R::k(8.0));
    assert!(!f.int && !f.excludes_bits(2.5f32.to_bits()));
    // a NaN case is excluded only where the value cannot be NaN
    assert!(r.excludes_bits(f32::NAN.to_bits()));
    assert!(!R::TOP.excludes_bits(f32::NAN.to_bits()));
}

#[test]
fn an_unbounded_value_decides_nothing() {
    for bits in [0.0f32, 12.0, -3.0, 1e30].map(f32::to_bits) {
        assert!(!R::TOP.excludes_bits(bits));
    }
    for op in [
        BinOp::Eq,
        BinOp::Neq,
        BinOp::Lt,
        BinOp::Lte,
        BinOp::Gt,
        BinOp::Gte,
    ] {
        assert_eq!(decide_cmp(op, &R::TOP, &R::k(3.0)), None, "{:?}", op);
    }
    assert_eq!(R::TOP.nonzero(), None);
}

#[test]
fn comparisons_with_one_outcome_are_decided() {
    let r = range(0.0, 8.0);
    let k = R::k;
    assert_eq!(decide_cmp(BinOp::Eq, &r, &k(12.0)), Some(false));
    assert_eq!(decide_cmp(BinOp::Neq, &r, &k(12.0)), Some(true));
    assert_eq!(decide_cmp(BinOp::Eq, &r, &k(4.0)), None);
    assert_eq!(decide_cmp(BinOp::Eq, &r, &k(4.5)), Some(false));
    assert_eq!(decide_cmp(BinOp::Lt, &r, &k(9.0)), Some(true));
    assert_eq!(decide_cmp(BinOp::Lt, &r, &k(8.0)), None);
    assert_eq!(decide_cmp(BinOp::Lt, &r, &k(0.0)), Some(false));
    assert_eq!(decide_cmp(BinOp::Lte, &r, &k(8.0)), Some(true));
    assert_eq!(decide_cmp(BinOp::Gt, &r, &k(8.0)), Some(false));
    assert_eq!(decide_cmp(BinOp::Gte, &r, &k(0.0)), Some(true));
    assert_eq!(decide_cmp(BinOp::Gte, &k(0.0), &r), None);
    // a value that may be NaN: `<` cannot be always true, `==` can still be always false
    let n = R {
        iv: crate::control::range::Iv { nan: true, ..r.iv },
        int: true,
    };
    assert_eq!(decide_cmp(BinOp::Lt, &n, &k(9.0)), None);
    assert_eq!(decide_cmp(BinOp::Eq, &n, &k(12.0)), Some(false));
    assert_eq!(range(1.0, 8.0).nonzero(), Some(true));
    assert_eq!(k(0.0).nonzero(), Some(false));
    assert_eq!(r.nonzero(), None);
}

/// Pd 0.56-5's console for `msgfold-chip` with a bang into `[r go]` at each of 94 blocks (libpd's trace: the loop
/// repo's evidence `cycle366-worker5-3nz8oo2r/probes/traces/pmsgloop_chip.pd.trace.txt`, 116 lines).
const CHIP_PD: &str = "0 1 2 3 4 5 6 7 8 9 10 11 6 6 12 7 8 9 10 11 5 5 12 6 7 8 9 10 11 6 6 12 7 8 9 10 11 4 4 12 \
     5 6 7 8 9 10 11 5 5 12 6 7 8 9 10 11 6 6 12 7 8 9 10 11 1 1 12 2 3 4 5 6 7 8 9 10 11 6 6 12 7 8 9 10 11 8 8 12 9 \
     10 11 0 0 12 1 2 3 4 5 6 7 8 9 10 11 0 0 12 1 2 3 4 5 6 7 8";

#[test]
fn a_counter_reseeded_from_random_nests_three_deep_as_in_pd() {
    let want: Vec<String> = CHIP_PD
        .split_whitespace()
        .map(|v| format!("chip: {}", v))
        .collect();
    assert_eq!(want.len(), 116);
    for mode in PD_MODES {
        let q = queue(&probe("msgfold-chip", mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(prints(&q, &bangs("go", 94)), want, "{:?}", mode);
        // the case 12 is tested only where the counter's value is the host-driven one, never on a draw of
        // `[random 9]` or the number box it stored
        assert!(case_bits(&q).contains(&12.0f32.to_bits()), "{:?}", mode);
    }
}

/// `[r go] -> [t b] -> [random 9] -> [select 4 12]`, each outlet printed; `[r h] -> [select 4 12]` from the host.
const SEL: &str = "#X obj 10 10 r go;\n#X obj 10 40 t b;\n#X obj 10 70 random 9;\n#X obj 10 100 select 4 12;\n\
     #X obj 10 130 print hit4;\n#X obj 80 130 print hit12;\n#X obj 150 130 print rej;\n#X obj 200 10 r h;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
     #X connect 3 2 6 0;\n#X connect 7 0 3 0;\n";

#[test]
fn a_draw_keeps_the_cases_it_can_take_and_a_host_float_keeps_every_case() {
    for mode in PD_MODES {
        // the draw alone: case 4 is kept, case 12 is not generated
        let only = SEL.replace("#X connect 7 0 3 0;\n", "");
        let q = queue(&pt(&only, mode)).unwrap();
        let cases = case_bits(&q);
        assert!(cases.contains(&4.0f32.to_bits()), "{:?}", mode);
        assert!(!cases.contains(&12.0f32.to_bits()), "{:?}", mode);
        // a float the host sends into the `random` itself sets its range: nothing is known of the draw
        let wide = only.replace("#X connect 1 0 2 0;\n", "#X connect 0 0 2 0;\n");
        let q = queue(&pt(&wide, mode)).unwrap();
        assert!(case_bits(&q).contains(&12.0f32.to_bits()), "{:?}", mode);
        // a host float into the same `select` (an unbounded value) keeps case 12, and the host's 12 takes it
        let q = queue(&pt(SEL, mode)).unwrap();
        assert!(case_bits(&q).contains(&12.0f32.to_bits()), "{:?}", mode);
        assert_eq!(
            prints(&q, &float("h", 12.0)),
            vec!["hit12: bang"],
            "{:?}",
            mode
        );
        assert_eq!(
            prints(&q, &float("h", 4.0)),
            vec!["hit4: bang"],
            "{:?}",
            mode
        );
    }
}

#[test]
fn a_draw_above_2_24_keeps_the_case_its_top_rounds_to() {
    // `[random 16777220]` draws at most 16777219, which leaves as the f32 16777220
    let big = SEL
        .replace("#X connect 7 0 3 0;\n", "")
        .replace("random 9", "random 16777220")
        .replace("select 4 12", "select 4 16777220");
    for mode in PD_MODES {
        let q = queue(&pt(&big, mode)).unwrap();
        assert!(
            case_bits(&q).contains(&16_777_220.0f32.to_bits()),
            "{:?}",
            mode
        );
    }
}

/// `[r go] -> [t b] -> [random 9] -> [moses 20]` and `-> [> 20]`, printed.
const CMP: &str = "#X obj 10 10 r go;\n#X obj 10 40 t b;\n#X obj 10 70 random 9;\n#X obj 10 100 moses 20;\n\
     #X obj 10 130 print lo;\n#X obj 80 130 print hi;\n#X obj 150 100 > 20;\n#X obj 150 130 print gt;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
     #X connect 2 0 6 0;\n#X connect 6 0 7 0;\n";

/// Does a plan's flat program compute a `>` / `>=` at run time?
fn has_cmp(q: &QueuePlan) -> bool {
    fn walk(b: &[QStmt]) -> bool {
        b.iter().any(|s| match s {
            QStmt::Let(_, QE::Bin(BinOp::Gt | BinOp::Gte, ..)) => true,
            QStmt::If(_, a, e) => walk(a) || walk(e),
            _ => false,
        })
    }
    q.targets.iter().any(|t| walk(&t.body))
}

#[test]
fn a_comparison_and_moses_on_a_draw_take_their_one_branch() {
    for mode in PD_MODES {
        // a draw whose range the host may set compares at run time
        let wide = CMP.replace("#X connect 1 0 2 0;\n", "#X connect 0 0 2 0;\n");
        assert!(has_cmp(&queue(&pt(&wide, mode)).unwrap()), "{:?}", mode);
        let q = queue(&pt(CMP, mode)).unwrap();
        assert!(!has_cmp(&q), "{:?}", mode);
        let got = prints(&q, &bangs("go", 4));
        // `[> 20]` is the constant 0; `moses 20` sends every draw to its left outlet
        assert_eq!(
            got.iter().filter(|l| l.as_str() == "gt: 0").count(),
            4,
            "{:?}: {:?}",
            mode,
            got
        );
        assert_eq!(
            got.iter().filter(|l| l.starts_with("lo: ")).count(),
            4,
            "{:?}: {:?}",
            mode,
            got
        );
        assert!(
            !got.iter().any(|l| l.starts_with("hi: ")),
            "{:?}: {:?}",
            mode,
            got
        );
    }
}

/// One `select` reached from a draw and from the host through `[t f]`: pass 1 makes one proc per answer, so the shared
/// program equals the flat one (`share_plan`) and both senders behave.
const SHARED: &str = "#X obj 10 10 r go;\n#X obj 10 40 t b;\n#X obj 10 70 random 9;\n#X obj 10 100 t f;\n\
     #X obj 10 130 select 12;\n#X obj 10 160 print hit;\n#X obj 80 160 print rej;\n#X obj 200 10 r h;\n\
     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
     #X connect 4 1 6 0;\n#X connect 7 0 3 0;\n";

#[test]
fn a_shared_send_gets_a_proc_per_answer() {
    for mode in PD_MODES {
        let q = queue(&pt(SHARED, mode)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert_eq!(
            prints(&q, &float("h", 12.0)),
            vec!["hit: bang"],
            "{:?}",
            mode
        );
        assert_eq!(prints(&q, &float("h", 3.0)), vec!["rej: 3"], "{:?}", mode);
        let got = prints(&q, &bangs("go", 3));
        assert!(
            got.iter().all(|l| l.starts_with("rej: ")),
            "{:?}: {:?}",
            mode,
            got
        );
    }
}
