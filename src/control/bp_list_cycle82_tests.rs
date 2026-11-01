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

fn k(x: f32) -> QAtom {
    QAtom::F(QV::K(x))
}

/// P05 / P06: element 1 is an operand only when element 0 AND element 1 are floats (`msg_isFloat(m, 1)`).
#[test]
fn list_operand_reads_a_float_element_1_only() {
    assert!(matches!(list_operand(&[k(2000.0), k(9.0)]), Some(QV::K(v)) if v == 9.0));
    assert!(matches!(list_operand(&[k(2000.0), k(9.0), k(7.0)]), Some(QV::K(v)) if v == 9.0));
    assert!(list_operand(&[k(2000.0)]).is_none());
    assert!(list_operand(&[k(2000.0), QAtom::Sym("foo".into())]).is_none());
    assert!(list_operand(&[QAtom::Bang]).is_none());
    assert!(list_operand(&[QAtom::Sym("foo".into()), k(9.0)]).is_none());
}

/// A metro-driven bp~ fed `<fc> <k>`: [loadbang] -> [metro 5] -> [msg] -> bp~ inlet 1.
fn bp_body(msg: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 5;\n#X msg 0 0 {};\n#X obj 0 0 sig~ 1;\n\
         #X obj 0 0 bp~ 300 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        msg
    )
}

fn has_div_of(s: &[QStmt], num: f32) -> bool {
    s.iter().any(|x| {
        matches!(x, QStmt::Let(_, QE::Bin(BinOp::Div, QV::K(a), QV::L(_))) if a.to_bits() == num.to_bits())
    })
}

/// B90 (P01-P05, P10): `2000 9` into bp~'s fc: [f $1] stores 2000, the cBinop_k [* 6.28319] multiplies by 9:
/// omega = 18000 / sr. A single float keeps 6.28319; a non-float element 1 keeps it too.
#[test]
#[allow(clippy::approx_constant)]
fn bp_fc_list_element_1_is_the_multiplier() {
    let q = build_queue(&pp(&bp_body("2000 9"))).unwrap();
    let s = all_stmts(&q);
    assert!(has_div_of(&s, 18000.0), "omega = (2000 * 9) / sr");
    let c = q.bp_cells[0].1;
    assert!(s
        .iter()
        .any(|x| matches!(x, QStmt::Store(cc, QV::K(v)) if *cc == c + 3 && *v == 2000.0)));
    let two_pi = 6.28319f64 as f32;
    assert!(!has_div_of(&s, 2000.0 * two_pi));
    let q1 = build_queue(&pp(&bp_body("2000"))).unwrap();
    assert!(has_div_of(&all_stmts(&q1), 2000.0 * two_pi));
    let q2 = build_queue(&pp(&bp_body("2000 foo"))).unwrap();
    assert!(has_div_of(&all_stmts(&q2), 2000.0 * two_pi));
    let q3 = build_queue(&pp(&bp_body("2000 9 7"))).unwrap();
    assert!(has_div_of(&all_stmts(&q3), 18000.0));
}

/// A host parameter -> [$1 <k>( -> <obj> inlet `inlet`.
fn param_body(obj: &str, inlet: usize, k2: &str) -> String {
    format!(
        "#X obj 0 0 r fc @hv_param 0 1000 100;\n#X msg 0 0 \\$1 {};\n#X obj 0 0 osc~ 300;\n\
         #X obj 0 0 {};\n#X obj 0 0 dac~;\n#X obj 0 0 sig~ 1000;\n#X connect 0 0 1 0;\n#X connect 1 0 3 {};\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n{}",
        k2,
        obj,
        inlet,
        if obj.starts_with("vcf~") {
            "#X connect 5 0 3 1;\n"
        } else {
            ""
        }
    )
}

/// B90 audit (P16 P17): hip~'s [max 1] is a cBinop_k: a list's float element 1 is its operand.
#[test]
fn hip_fc_list_element_1_is_the_max_operand() {
    let q = build_queue(&pp(&param_body("hip~ 100", 1, "2000"))).unwrap();
    let s = all_stmts(&q);
    assert!(s.iter().any(
        |x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Max, QV::L(_), QV::K(v))) if *v == 2000.0)
    ));
    let q1 = build_queue(&pp(&param_body("hip~ 100", 1, "foo"))).unwrap();
    let s1 = all_stmts(&q1);
    assert!(s1
        .iter()
        .any(|x| matches!(x, QStmt::Let(_, QE::Bin(BinOp::Max, QV::L(_), QV::K(v))) if *v == 1.0)));
}

/// B90 audit: a host parameter straight into lop~'s cutoff / vcf~'s q lowers its 1-float target; the 2..4-float
/// host targets (a host LIST, which hvcc's abstraction would store element 1 of) are not compiled, so
/// pdlang_send_message returns 0 for them (STATE-ABI), never a wrong output. bp~ keeps all four (lowered).
#[test]
fn host_lists_into_lop_and_vcf_get_no_target() {
    for (obj, inlet) in [("lop~ 1000", 1), ("vcf~ 1", 2), ("bp~ 1000 5", 1)] {
        let mut b = format!(
            "#X obj 0 0 r fc @hv_param 0 1000 100;\n#X obj 0 0 osc~ 300;\n#X obj 0 0 {};\n#X obj 0 0 dac~;\n\
             #X obj 0 0 sig~ 1000;\n#X connect 0 0 2 {};\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
            obj, inlet
        );
        if obj.starts_with("vcf~") {
            b.push_str("#X connect 4 0 2 1;\n");
        }
        let q = build_queue(&pp(&b)).unwrap();
        let pays: Vec<u32> = q
            .targets
            .iter()
            .filter(|t| t.host.is_some())
            .map(|t| t.npay)
            .collect();
        let want: Vec<u32> = if obj.starts_with("bp~") {
            vec![1, 2, 3, 4]
        } else {
            vec![1]
        };
        assert_eq!(pays, want, "{}", obj);
        // The reference machine's pdlang_send_message result: a 1-float message is taken (non-zero); a 2-float
        // list to lop~ / vcf~ is a float count the module was not compiled for: 0 (the host is told).
        let h = hv_hash_str("fc");
        let ev: Vec<HostEvent> = vec![
            Ok((h, 0.0, vec![500.0])),
            Ok((h, 0.0, vec![500.0, 9.0])),
            Err(64),
        ];
        let (_, rcs) = q.run_host(48000.0, &ev);
        assert_ne!(rcs[0], 0, "{}", obj);
        assert_eq!(rcs[1] == 0, !obj.starts_with("bp~"), "{}: {:?}", obj, rcs);
    }
}

/// B90 audit (P13 P06, P18-P20): a float element 1 into lop~'s cutoff or vcf~'s q would be STORED by a cBinop
/// (hz2rad's [*], moses' [>= $1]): refused with the cause; a non-float element 1 is ignored there (as a float).
#[test]
fn lop_and_vcf_lists_are_refused() {
    let e = build_queue(&pp(&param_body("lop~ 1000", 1, "0.001"))).unwrap_err();
    assert!(e.contains(QUEUE_LOP_LIST_REFUSAL), "{}", e);
    assert!(e.contains("`lop~`"), "{}", e);
    assert!(build_queue(&pp(&param_body("lop~ 1000", 1, "foo"))).is_ok());
    let e = build_queue(&pp(&param_body("vcf~ 1", 2, "9"))).unwrap_err();
    assert!(e.contains(QUEUE_VCF_LIST_REFUSAL), "{}", e);
    assert!(build_queue(&pp(&param_body("vcf~ 1", 2, "foo"))).is_ok());
}
