use super::*;
use pdlang_front::ids::NodeId;
// These tests check hvcc's output, so they parse in hvcc mode explicitly.
use crate::pdparse::parse_patch_hvcc as parse_patch;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str, seeds: Option<Vec<i64>>) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.random_seeds = seeds;
    p
}

fn all_stmts(q: &QueuePlan) -> Vec<QStmt> {
    fn walk(b: &[QStmt], out: &mut Vec<QStmt>) {
        for s in b {
            out.push(s.clone());
            if let QStmt::If(_, a, c) = s {
                walk(a, out);
                walk(c, out);
            }
        }
    }
    let mut v = Vec::new();
    for t in &q.targets {
        walk(&t.body, &mut v);
    }
    v
}

/// One seed per user `random` box in file order; 0 becomes 1; a negative C int wraps to u32; a longer
/// list or a non-int seed is an error; a missing seed is the default `pd_random_init_state(k)`.
#[test]
fn random_seed_map_follows_c_random_init() {
    let body = "#X obj 0 0 random 5;\n#X obj 0 0 random 7;\n#X obj 0 0 print;\n";
    let m = random_seed_map(&pp(body, None)).unwrap();
    assert_eq!(m.len(), 2);
    assert_eq!(m[&NodeId::new(0)], pd_random_init_state(0));
    assert_eq!(m[&NodeId::new(1)], pd_random_init_state(1));
    let m = random_seed_map(&pp(body, Some(vec![0, -969670115]))).unwrap();
    assert_eq!(m[&NodeId::new(0)], 1);
    assert_eq!(m[&NodeId::new(1)], (-969670115i32) as u32);
    let m = random_seed_map(&pp(body, Some(vec![3]))).unwrap();
    assert_eq!(
        (m[&NodeId::new(0)], m[&NodeId::new(1)]),
        (3, pd_random_init_state(1))
    );
    assert!(random_seed_map(&pp(body, Some(vec![3, 4, 5])))
        .unwrap_err()
        .text()
        .contains("patch has 2 random object(s) but 3 random seed(s) were supplied"));
    assert!(random_seed_map(&pp(body, Some(vec![3, 1 << 40])))
        .unwrap_err()
        .text()
        .contains("not a C int"));
}

/// p63a's shape: a metro-driven `random` on the queue draws from the build seed, a constant `seed` resets it
/// by bits; the reference machine prints the transcribed draws. Without seeds the box starts at the default seed.
#[test]
fn random_on_the_queue_draws_from_the_build_seed() {
    let body =
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 random 1000;\n#X obj 0 0 print R;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let q = build_queue(&pp(body, Some(vec![12345]))).unwrap();
    assert_eq!(q.rand_cells.len(), 1);
    assert_eq!(q.cells[q.rand_cells[0].index()].to_bits(), 12345);
    assert!(all_stmts(&q)
        .iter()
        .any(|s| matches!(s, QStmt::Let(_, QE::Rand(_)))));
    let pr = q.run(48000.0, 100);
    let mut st = 12345u32;
    let want: Vec<f32> = (0..3)
        .map(|_| {
            let (s, f) = random_step(st);
            st = s;
            (f * 1000.0).floor()
        })
        .collect();
    let got: Vec<f32> = pr
        .iter()
        .take(3)
        .map(|(_, _, v)| match v[0] {
            TVal::F(x) => x,
            _ => f32::NAN,
        })
        .collect();
    assert_eq!(got, want);
    let d = build_queue(&pp(body, None)).unwrap();
    let explicit = build_queue(&pp(body, Some(vec![pd_random_init_state(0) as i64]))).unwrap();
    assert_eq!(
        d.cells[d.rand_cells[0].index()].to_bits(),
        pd_random_init_state(0)
    );
    assert_eq!(
        format!("{:?}", d.run(48000.0, 100)),
        format!("{:?}", explicit.run(48000.0, 100))
    );
    let seeded = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X msg 0 0 seed 3;\n#X obj 0 0 random 9;\n\
                      #X obj 0 0 print R;\n#X obj 0 0 t b b;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
                      #X connect 5 1 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 3 0;\n#X connect 3 0 4 0;\n";
    let q = build_queue(&pp(seeded, Some(vec![77]))).unwrap();
    assert!(all_stmts(&q)
        .iter()
        .any(|s| matches!(s, QStmt::SetBits { bits: 3, .. })));
}

/// The static path folds a build-seeded `random` at compile time (m47_r01's shape); without seeds it folds the
/// default seed, the same plan as the explicit default list.
#[test]
fn static_random_uses_the_build_seed() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 random 100;\n#X obj 0 0 print R;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let d = ControlPlan::build(&pp(body, None)).unwrap();
    let explicit = ControlPlan::build(&pp(body, Some(vec![pd_random_init_state(0) as i64])));
    assert_eq!(format!("{:?}", d), format!("{:?}", explicit.unwrap()));
    assert!(
        ControlPlan::build(&pp(body, Some(vec![5]))).is_ok(),
        "{:?}",
        ControlPlan::build(&pp(body, Some(vec![5])))
    );
}

/// A control-driven line~ is a queue target (cells n x m t); `<v> <ms>` = a ramp, `<v>` = a jump,
/// `stop`; the reference machine reproduces HV_SIMD_NONE's `x = (n > 0) ? x + m : t` on a new ramp.
#[test]
fn line_target_cells_and_messages() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 1 10 \\, 0.5 \\, stop;\n#X obj 0 0 line~;\n\
                    #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n";
    let p = pp(body, None);
    assert!(q_line_target(&p, p.node(NodeId::new(3)).unwrap()));
    assert!(!q_sig_target_c62(&p, p.node(NodeId::new(3)).unwrap()));
    let q = build_queue(&p).unwrap();
    assert_eq!(q.line_cells, vec![(NodeId::new(3), CellId::new(0))]);
    let s = all_stmts(&q);
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::LineSet { ms: Some(_), .. })));
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::LineSet { ms: None, .. })));
    assert!(s.iter().any(|x| matches!(x, QStmt::LineStop(_))));
    let mut m = QMachine::new(&q, 48000.0);
    let mut loc = Vec::new();
    let ramp1: &'static [QStmt] = Box::leak(
        vec![QStmt::LineSet {
            cell: CellId::new(0),
            v: QV::K(1.0),
            ms: Some(QV::K(10.0)),
        }]
        .into_boxed_slice(),
    );
    let ramp2: &'static [QStmt] = Box::leak(
        vec![QStmt::LineSet {
            cell: CellId::new(0),
            v: QV::K(0.0),
            ms: Some(QV::K(10.0)),
        }]
        .into_boxed_slice(),
    );
    m.walk(ramp1, 0, &[], &mut loc);
    assert_eq!(m.cells[0].to_bits(), 480);
    assert_eq!(m.cells[2], 1.0 / 480.0);
    m.walk(ramp2, 0, &[], &mut loc);
    assert_eq!(
        m.cells[1],
        1.0 / 480.0,
        "n > 0: the new ramp starts at x + m"
    );
}

/// A bp~ with control on inlet 1 only is a queue target (b0 a1 a2 + the stored fc); a q edge keeps it off.
#[test]
fn bp_target_cells_and_chain() {
    let body = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 2000;\n#X obj 0 0 sig~ 1;\n\
                    #X obj 0 0 bp~ 300 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n";
    let p = pp(body, None);
    assert!(q_bp_target(&p, p.node(NodeId::new(4)).unwrap()));
    let q = build_queue(&p).unwrap();
    assert_eq!(q.bp_cells.len(), 1);
    let c = q.bp_cells[0].1.index();
    assert_eq!(
        q.cells[c + 3],
        300.0,
        "the stored fc starts at the creation arg"
    );
    let s = all_stmts(&q);
    for k in 0..3u32 {
        assert!(s
            .iter()
            .any(|x| matches!(x, QStmt::Store(cc, QV::L(_)) if *cc == CellId::new(c as u32 + k))));
    }
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Un(UnOp::Cos, _)))));
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Pow, _, _)))));
    let q_edge = body.replace(
        "#X connect 2 0 4 1;",
        "#X connect 2 0 4 1;\n#X connect 2 0 4 2;",
    );
    let p2 = pp(&q_edge, None);
    assert!(!q_bp_target(&p2, p2.node(NodeId::new(4)).unwrap()));
}

/// The new entry keeps the static text when the class check would refuse the patch (h05's shape: an unconnected
/// env~ beside a control-driven line~), and is not taken by a control-only patch.
#[test]
fn c63_entry_guards() {
    let base = "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, 0 5;\n#X obj 0 0 line~;\n#X obj 0 0 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    assert!(ControlPlan::build(&pp(base, None))
        .unwrap()
        .unwrap()
        .queue
        .is_some());
    let with_env = format!("{}#X obj 0 0 env~;\n", base);
    let e = ControlPlan::build(&pp(&with_env, None)).unwrap_err();
    assert!(
        e.text().contains("`env~`") && e.text().contains("control that reads a signal"),
        "{}",
        e
    );
    let ctl_only =
        "#X obj 0 0 loadbang;\n#X msg 0 0 1 \\, 2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
                        #X connect 1 0 2 0;\n";
    assert!(!c63_queue_entry(&pp(ctl_only, None)));
}
