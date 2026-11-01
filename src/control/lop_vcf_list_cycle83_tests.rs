//! Cycle 83 (B91, quotes83 L04 L05 L12-L21): a list into `lop~`'s cutoff / `vcf~`'s q. hz2rad's right-connected
//! `[*]` and moses' `[>= $1]` are cBinops: a float element 1 is STORED as their k (cells lop + 3 / vcf + 4) and kept
//! for every later float / bang; vcf~'s `[+ 2]` (a cBinop_k) takes element 1 for that message only.

use super::*;
use crate::pdparse::parse_patch;

const H: &str = "#N canvas 0 0 400 300 10;\n";

fn pp(body: &str) -> Patch {
    parse_patch(&format!("{}{}", H, body)).unwrap()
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

/// [loadbang] -> [metro 5] -> [msg] -> <obj> inlet `inlet`; [osc~ 300] into inlet 0 (and [sig~ 1000] into a
/// vcf~'s centre inlet 1).
fn metro_body(obj: &str, inlet: usize, msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 {};\n\
         #X obj 0 0 dac~;\n#X obj 0 0 sig~ 1000;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 4 {};\n\
         #X connect 3 0 4 0;\n#X connect 4 0 5 0;\n{}",
        msg,
        obj,
        inlet,
        if obj.starts_with("vcf~") {
            "#X connect 6 0 4 1;\n"
        } else {
            ""
        }
    )
}

fn stores(s: &[QStmt], cell: u32) -> Vec<QV> {
    s.iter()
        .filter_map(|x| match x {
            QStmt::Store(c, v) if *c == cell => Some(v.clone()),
            _ => None,
        })
        .collect()
}

fn loads(s: &[QStmt], cell: u32) -> bool {
    s.iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Load(c)) if *c == cell))
}

/// L04 L12 L14: `500 0.001` into lop~'s cutoff stores 0.001 as hz2rad's k (cell + 3) and multiplies by the loaded
/// k; the per-message `6.28319 / sr` divide is gone (the k cell holds it from init).
#[test]
#[allow(clippy::approx_constant)]
fn lop_list_element_1_is_stored_as_the_hz2rad_k() {
    let q = build_queue(&pp(&metro_body("lop~ 1000", 1, "500 0.001"))).unwrap();
    let c = q.lop_cells[0].1;
    let s = all_stmts(&q);
    let k = stores(&s, c + 3);
    assert!(
        !k.is_empty()
            && k.iter()
                .all(|v| matches!(v, QV::K(x) if *x == c_float_literal(0.001))),
        "{:?}",
        k
    );
    assert!(loads(&s, c + 3));
    let two_pi = 6.28319f64 as f32;
    assert!(!s.iter().any(
        |x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Div, QV::K(a), _)) if a.to_bits() == two_pi.to_bits())
    ));
    // the 4th cell exists (a placeholder: slice0's init writes 6.28319 / sr there)
    assert!(q.cells.len() > (c + 3) as usize);
}

/// L04: a float or a list with a SYMBOL element 1 leaves hz2rad's k alone (no store) and reads the stored one.
#[test]
fn lop_float_and_symbol_element_1_read_the_stored_k() {
    for m in ["500", "500 foo"] {
        let q = build_queue(&pp(&metro_body("lop~ 1000", 1, m))).unwrap();
        let c = q.lop_cells[0].1;
        let s = all_stmts(&q);
        assert!(stores(&s, c + 3).is_empty(), "{}", m);
        assert!(loads(&s, c + 3), "{}", m);
    }
}

/// hip~ keeps three cells and its per-message `[max 1]` operand (cycle 82): a lop~ has exactly one cell more.
#[test]
fn hip_has_no_stored_k_cell() {
    let qh = build_queue(&pp(&metro_body("hip~ 100", 1, "500 2000"))).unwrap();
    let ql = build_queue(&pp(&metro_body("lop~ 100", 1, "500 2000"))).unwrap();
    assert_eq!(ql.cells.len(), qh.cells.len() + 1);
}

/// L19 L20 L05: `5 9` into vcf~'s q stores 9 as moses' threshold (cell + 4, initialised to 1e-05), compares 5
/// against the loaded threshold at run time, and `[+ 2]` takes 9 for this message (folded: q and 9 are constants).
#[test]
fn vcf_list_element_1_is_the_threshold_and_the_plus_operand() {
    let q = build_queue(&pp(&metro_body("vcf~ 1", 2, "5 9"))).unwrap();
    let c = q.vcf_cells[0].1;
    assert_eq!(q.cells[(c + 4) as usize], c_float_literal(1e-05));
    let s = all_stmts(&q);
    let t = stores(&s, c + 4);
    assert!(
        !t.is_empty() && t.iter().all(|v| matches!(v, QV::K(x) if *x == 9.0)),
        "{:?}",
        t
    );
    assert!(loads(&s, c + 4));
    // hi branch (5 >= 9 is false at run time, but both branches are generated): ampcorrect = 2 - 2 / (5 + 9)
    let amp = rt_binop(BinOp::Sub, 2.0, rt_binop(BinOp::Div, 2.0, 14.0));
    let a = stores(&s, c + 2);
    assert!(
        a.iter()
            .any(|v| matches!(v, QV::K(x) if x.to_bits() == amp.to_bits())),
        "{:?}",
        a
    );
    // the lo branch's ampcorrect is 1 (msg 0 -> [+ 2])
    assert!(
        a.iter().any(|v| matches!(v, QV::K(x) if *x == 1.0)),
        "{:?}",
        a
    );
}

/// A float into vcf~'s q compares against the STORED threshold (a load, no store) and `[+ 2]` adds 2.
#[test]
fn vcf_float_compares_with_the_stored_threshold() {
    let q = build_queue(&pp(&metro_body("vcf~ 1", 2, "5"))).unwrap();
    let c = q.vcf_cells[0].1;
    let s = all_stmts(&q);
    assert!(stores(&s, c + 4).is_empty());
    assert!(loads(&s, c + 4));
    let amp = rt_binop(BinOp::Sub, 2.0, rt_binop(BinOp::Div, 2.0, 7.0));
    assert!(stores(&s, c + 2)
        .iter()
        .any(|v| matches!(v, QV::K(x) if x.to_bits() == amp.to_bits())));
}

/// Cycle 83: a delayed message (the static loadbang route) or a `[metro]` into lop~ / hip~'s cutoff reaches the
/// run-time queue (as cycle 70's vcf~ q); before, the static path refused it ("a message edge into a signal-only
/// object", "a periodic / runtime-timed control object").
#[test]
fn a_delayed_or_metro_message_into_lop_or_hip_takes_the_queue() {
    for obj in ["lop~ 1000", "hip~ 100"] {
        let delayed = format!(
            "#X obj 0 0 {};\n#X obj 0 0 osc~ 300;\n#X obj 0 0 loadbang;\n#X obj 0 0 delay 100;\n\
             #X msg 0 0 500 0.001;\n#X obj 0 0 dac~;\n#X connect 1 0 0 0;\n#X connect 2 0 3 0;\n\
             #X connect 3 0 4 0;\n#X connect 4 0 0 1;\n#X connect 0 0 5 0;\n",
            obj
        );
        for pd in [delayed, metro_body(obj, 1, "500 0.001")] {
            let cp = ControlPlan::build(&pp(&pd))
                .unwrap_or_else(|e| panic!("{}: {}", obj, e))
                .expect("a plan");
            let q = cp.queue.expect("the run-time queue");
            assert_eq!(q.lop_cells.len(), 1, "{}", obj);
        }
    }
}

/// The reference machine runs a host list `500 0.001` then a float `800` into lop~'s cutoff (rc != 0 both).
#[test]
fn a_host_list_then_a_float_into_lop_is_taken() {
    let b = "#X obj 0 0 r fc @hv_param 0 1000 100;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 lop~ 1000;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
    let q = build_queue(&pp(b)).unwrap();
    let h = hv_hash_str("fc");
    let ev: Vec<HostEvent> = vec![
        Ok((h, 0.0, vec![500.0, 0.001])),
        Err(480),
        Ok((h, 0.0, vec![800.0])),
        Err(480),
    ];
    let (_, rcs) = q.run_host(48000.0, &ev);
    assert!(rcs.iter().all(|r| *r != 0), "{:?}", rcs);
}
