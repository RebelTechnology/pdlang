//! A list into `lop~`'s cutoff / `vcf~`'s q. hz2rad's right-connected
//! `[*]` is a cBinop: a float element 1 is STORED as its k (cell lop + 3) and kept for every later float / bang.
//! In vcf~, moses' `[>= $1]` and `[+ 2]` are cBinop_k (moses' inlet 1 is pruned, L28): element 1 is their operand
//! for that message only.

use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use pdlang_front::ids::InletIdx;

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
fn metro_body(obj: &str, inlet: InletIdx, msg: &str) -> String {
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
            QStmt::Store(c, v) if *c == CellId::new(cell) => Some(v.clone()),
            _ => None,
        })
        .collect()
}

fn loads(s: &[QStmt], cell: u32) -> bool {
    s.iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Load(c)) if *c == CellId::new(cell)))
}

/// L04 L12 L14: `500 0.001` into lop~'s cutoff stores 0.001 as hz2rad's k (cell + 3) and multiplies by the loaded
/// k; the per-message `6.28319 / sr` divide is gone (the k cell holds it from init).
#[test]
#[allow(clippy::approx_constant)]
fn lop_list_element_1_is_stored_as_the_hz2rad_k() {
    let q = build_queue(&pp(&metro_body("lop~ 1000", InletIdx::new(1), "500 0.001"))).unwrap();
    let c = q.lop_cells[0].1;
    let s = all_stmts(&q);
    let k = stores(&s, c.get() + 3);
    assert!(
        !k.is_empty()
            && k.iter()
                .all(|v| matches!(v, QV::K(x) if *x == c_float_literal(0.001))),
        "{:?}",
        k
    );
    assert!(loads(&s, c.get() + 3));
    let two_pi = 6.28319f64 as f32;
    assert!(!s.iter().any(
        |x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Div, QV::K(a), _)) if a.to_bits() == two_pi.to_bits())
    ));
    // the 4th cell exists (a placeholder: lower's init writes 6.28319 / sr there)
    assert!(q.cells.len() > (c.get() + 3) as usize);
}

/// L04: a float or a list with a SYMBOL element 1 leaves hz2rad's k alone (no store) and reads the stored one.
#[test]
fn lop_float_and_symbol_element_1_read_the_stored_k() {
    for m in ["500", "500 foo"] {
        let q = build_queue(&pp(&metro_body("lop~ 1000", InletIdx::new(1), m))).unwrap();
        let c = q.lop_cells[0].1;
        let s = all_stmts(&q);
        assert!(stores(&s, c.get() + 3).is_empty(), "{}", m);
        assert!(loads(&s, c.get() + 3), "{}", m);
    }
}

/// hip~ keeps three cells and its per-message `[max 1]` operand: a lop~ has exactly one cell more.
#[test]
fn hip_has_no_stored_k_cell() {
    let qh = build_queue(&pp(&metro_body("hip~ 100", InletIdx::new(1), "500 2000"))).unwrap();
    let ql = build_queue(&pp(&metro_body("lop~ 100", InletIdx::new(1), "500 2000"))).unwrap();
    assert_eq!(ql.cells.len(), qh.cells.len() + 1);
}

fn assert_vcf_stores(m: &str, want: [f32; 3]) {
    let q = build_queue(&pp(&metro_body("vcf~ 1", InletIdx::new(2), m))).unwrap();
    let c = q.vcf_cells[0].1;
    let s = all_stmts(&q);
    for (j, w) in want.iter().enumerate() {
        let got = stores(&s, c.get() + j as u32);
        assert!(
            !got.is_empty()
                && got
                    .iter()
                    .all(|v| matches!(v, QV::K(x) if x.to_bits() == w.to_bits())),
            "{} cell {}: {:?} want {}",
            m,
            j,
            got,
            w
        );
    }
}

/// L05 L20 L28: in vcf~, moses' `[>= $1]` is a cBinop_k (its inlet 1 is pruned): `5 2` uses threshold 2 and
/// `[+ 2]`'s operand 2 for THIS message (folded: right, ampcorrect 2 - 2 / 7); `5 9` goes left (ampcorrect 1, bound
/// -1); `20 9` right with 2 - 2 / 29. Nothing is stored: the block keeps the float form's four cells.
#[test]
fn vcf_list_element_1_is_this_messages_threshold_and_plus_operand() {
    let amp = |s: f32| rt_binop(BinOp::Sub, 2.0, rt_binop(BinOp::Div, 2.0, s));
    assert_vcf_stores("5 2", [5.0, rt_binop(BinOp::Div, 1.0, 5.0), amp(7.0)]);
    assert_vcf_stores("5 9", vcf_q_values(0.0));
    assert_vcf_stores("20 9", [20.0, rt_binop(BinOp::Div, 1.0, 20.0), amp(29.0)]);
    let qa = build_queue(&pp(&metro_body("vcf~ 1", InletIdx::new(2), "5 9"))).unwrap();
    let qb = build_queue(&pp(&metro_body("vcf~ 1", InletIdx::new(2), "5"))).unwrap();
    assert_eq!(qa.cells.len(), qb.cells.len());
}

/// A float into vcf~'s q is folded as before (vcf_q_values: threshold 1e-05, `[+ 2]` adds 2), and a
/// list with a SYMBOL element 1 is the same as its float element 0.
#[test]
fn vcf_float_and_symbol_element_1_fold_as_cycle_69() {
    assert_vcf_stores("5", vcf_q_values(5.0));
    assert_vcf_stores("5 foo", vcf_q_values(5.0));
}

/// A host LIST into vcf~'s q (run-time operands): the threshold is the payload's element 1 (a `>=` of two
/// run-time values, nothing stored) and `[+ 2]` adds the same payload.
#[test]
fn a_host_list_into_vcf_compares_with_its_own_element_1() {
    let b = "#X obj 0 0 r q @hv_param 0 10 1;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 vcf~ 1;\n#X obj 0 0 dac~;\n\
             #X obj 0 0 sig~ 1000;\n#X connect 0 0 2 2;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 4 0 2 1;\n";
    let q = build_queue(&pp(b)).unwrap();
    let two = q
        .targets
        .iter()
        .find_map(|t| t.host_arm(2))
        .expect("a 2-float arm");
    let one = QueuePlan {
        targets: vec![QTarget {
            body: two.to_vec(),
            ..QTarget::default()
        }],
        ..QueuePlan::default()
    };
    let s = all_stmts(&one);
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Gte, QV::L(_), QV::L(_))))));
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Add, QV::L(_), QV::L(_))))));
}

/// A delayed message (the static loadbang route) or a `[metro]` into lop~ / hip~'s cutoff reaches the
/// run-time queue (as a vcf~ q does); the static path refuses it ("a message edge into a signal-only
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
        for pd in [delayed, metro_body(obj, InletIdx::new(1), "500 0.001")] {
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
