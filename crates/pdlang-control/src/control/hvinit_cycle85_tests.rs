//! Cycle 85 (w1-init): B95 (a user `[r __hv_init]` is an init receiver), B58 (loadbang priority arguments), the
//! symbolatom text and `until <arg>`. Quotes: crates/pdlang-codegen/testdata/init-cycle85/hvcc_quotes85.txt (J01-J30); the
//! hvcc-measured probes: 35ea9b65:harness/evidence/init-cycle85/logs/ctl85_new.log.

use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;

fn build(pd: &str) -> Result<Option<ControlPlan>, String> {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
}

/// "label: atoms" of every loadbang-instant print, in order.
fn prints(pd: &str) -> Vec<String> {
    let p = build(pd).expect("lowers").expect("engaged");
    p.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        MAtom::F(f) => format!("{}", f),
                        MAtom::Bang => "bang".to_string(),
                        MAtom::Stop => "stop".to_string(),
                        MAtom::Sym(s) => s.clone(),
                    })
                    .collect();
                Some(format!("{}: {}", label, t.join(" ")))
            }
            _ => None,
        })
        .collect()
}

const H: &str = "#N canvas 0 0 900 700 10;\n";

fn rx(idx: usize, explicit: Option<i128>, rdepth: u32, serial: usize) -> InitRx<usize> {
    InitRx {
        idx,
        explicit,
        rdepth,
        serial,
    }
}

/// J22: the init bang reaches a user `[r __hv_init]` on its own (c84_hvinit_alone).
#[test]
fn hv_init_receive_alone_fires() {
    let pd =
        format!("{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X connect 0 0 1 0;\n");
    assert_eq!(prints(&pd), vec!["oR: bang"]);
    let pd = pd.replace("r __hv_init", "receive __hv_init");
    assert_eq!(prints(&pd), vec!["oR: bang"]);
}

/// J03 / J04 / J20: a root `[r __hv_init]` (depth 1: 1000 - i) fires after a root loadbang (its receive inside
/// loadbang.pd: depth 2), whatever the file order (f84_lb16, p85_hv02).
#[test]
fn hv_init_receive_after_root_loadbang() {
    let a = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 150 20 print o0;\n#X obj 280 20 r __hv_init;\n\
         #X obj 410 20 print oR;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    assert_eq!(prints(&a), vec!["o0: bang", "oR: bang"]);
    let b = format!(
        "{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X obj 280 20 loadbang;\n\
         #X obj 410 20 print o0;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    assert_eq!(prints(&b), vec!["o0: bang", "oR: bang"]);
}

/// J02: an explicit priority on a user receive (`r __hv_init 5000` before the loadbang's ~1998; `-3` after
/// everything); `0` leaves it unset (p85_hv08, p85_hv09, c84_hvinit_prio).
#[test]
fn hv_init_receive_priorities() {
    let p = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 150 20 print o0;\n#X obj 280 20 r __hv_init 5000;\n\
         #X obj 410 20 print oR;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    assert_eq!(prints(&p), vec!["oR: bang", "o0: bang"]);
    let n = format!(
        "{H}#X obj 20 20 r __hv_init -3;\n#X obj 150 20 print oN;\n#X obj 280 20 r __hv_init;\n\
         #X obj 410 20 print oR;\n#X obj 540 20 loadbang;\n#X obj 670 20 print o0;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n"
    );
    assert_eq!(prints(&n), vec!["o0: bang", "oR: bang", "oN: bang"]);
    let z = p.replace("r __hv_init 5000", "r __hv_init 0");
    assert_eq!(prints(&z), vec!["o0: bang", "oR: bang"]);
}

/// B58: loadbang priority args as hvcc orders them (f84_lb04 / lb05 / lb06 / lb07 / lb08 / lb09 / lb14, p85_lb21).
#[test]
fn loadbang_priority_args() {
    let two = |a: &str, b: &str| {
        format!(
            "{H}#X obj 20 20 {a};\n#X obj 150 20 print A;\n#X obj 280 20 {b};\n#X obj 410 20 print B;\n\
             #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
        )
    };
    let ab = vec!["A: bang".to_string(), "B: bang".to_string()];
    let ba = vec!["B: bang".to_string(), "A: bang".to_string()];
    assert_eq!(prints(&two("loadbang 5", "loadbang")), ba); // 5 < 1998
    assert_eq!(prints(&two("loadbang", "loadbang 5000")), ba); // 5000 > 1999
    assert_eq!(prints(&two("loadbang -1", "loadbang")), ba); // -1: the lowest
    assert_eq!(prints(&two("loadbang foo", "loadbang")), ab); // int('foo') raises: unset
    assert_eq!(prints(&two("loadbang 0", "loadbang")), ab); // 0: unset
    assert_eq!(prints(&two("loadbang 1.5", "loadbang")), ab); // int('1.5') raises: unset
    assert_eq!(prints(&two("loadbang 3 4", "loadbang")), ba); // only $1: 3
    assert_eq!(prints(&two("loadbang 7", "loadbang 7")), ab); // equal: registration order
    assert_eq!(prints(&two("loadbang 5.0", "loadbang")), ab); // int('5.0') raises: unset
    assert_eq!(prints(&two("loadbang", "loadbang 2000")), ba); // 2000 > 1999 (p85_lb27)
}

/// An explicit priority inside the range of a computed one is refused (p85_lb26, p85_lb28): hvcc's order then
/// depends on its exact instance counter.
#[test]
fn loadbang_priority_in_computed_range_refused() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang;\n#X obj 150 20 print A;\n#X obj 280 20 loadbang 1999;\n\
         #X obj 410 20 print B;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    let e = build(&pd).unwrap_err();
    assert!(e.contains(HV_INIT_PRIO_RANGE_REFUSAL), "{}", e);
    assert!(e.contains("`loadbang` (node 2)"), "{}", e);
    // an `r __hv_init 1999` beside the plain loadbang (depth 2: 2000 - i): refused, named as the receive
    let r = pd.replace("loadbang 1999", "r __hv_init 1999");
    let e = build(&r).unwrap_err();
    assert!(e.contains(HV_INIT_PRIO_RANGE_REFUSAL), "{}", e);
    assert!(e.contains("`r __hv_init` (node 2)"), "{}", e);
    // `r __hv_init 999` is far below 2000 - i: lowered (hvcc: A, B)
    let low = pd.replace("loadbang 1999", "r __hv_init 999");
    assert_eq!(prints(&low), vec!["A: bang", "B: bang"]);
}

/// A send to `__hv_init` re-fires every init receiver: refused (p85_hv14, p85_hv19); an extern init receiver
/// (p85_hv16) and a GUI receive named `__hv_init` (p85_hv20) too.
#[test]
fn hv_init_refusals() {
    let send = format!(
        "{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X obj 280 20 loadbang;\n\
         #X obj 410 20 delay 10;\n#X obj 540 20 s __hv_init;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n"
    );
    let e = build(&send).unwrap_err();
    assert!(e.contains(HV_INIT_SEND_REFUSAL), "{}", e);
    let rem = format!(
        "{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X obj 280 20 loadbang;\n\
         #X msg 410 20 bang \\; __hv_init bang;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    let e = build(&rem).unwrap_err();
    assert!(e.contains(HV_INIT_SEND_REFUSAL), "{}", e);
    let ext = format!(
        "{H}#X obj 20 20 r __hv_init @hv_param;\n#X obj 150 20 print oR;\n#X connect 0 0 1 0;\n"
    );
    let e = build(&ext).unwrap_err();
    assert!(e.contains(HV_INIT_EXTERN_REFUSAL), "{}", e);
    let gui = format!(
        "{H}#X obj 20 20 tgl 15 0 empty __hv_init empty 17 7 0 10 -262144 -1 -1 0 1;\n\
         #X obj 150 20 print oT;\n#X connect 0 0 1 0;\n"
    );
    let e = build(&gui).unwrap_err();
    assert!(e.contains(HV_INIT_GUI_REFUSAL), "{}", e);
    // a `list store` whose `send` may name `__hv_init` (its receiver is named at run time)
    let ls = format!(
        "{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X obj 280 20 loadbang;\n\
         #X msg 410 20 send __hv_init;\n#X obj 540 20 list store;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n"
    );
    let e = build(&ls).unwrap_err();
    assert!(e.contains(HV_INIT_SEND_REFUSAL), "{}", e);
}

/// A `\;` at the START of a message box is not a remote send (hvcc drops the empty first part: p85_hv15
/// measured), so it is not refused.
#[test]
fn leading_semicolon_is_not_a_send() {
    let pd = format!(
        "{H}#X obj 20 20 r __hv_init;\n#X obj 150 20 print oR;\n#X obj 280 20 loadbang;\n\
         #X msg 410 20 \\; __hv_init bang;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n"
    );
    assert!(build(&pd).is_ok());
}

/// The raw arg tokens of a loadbang / `r __hv_init` are kept (pdparse / pdtree), and the rewrite marks the receive.
#[test]
fn raw_tokens_and_rewrite() {
    let pd = format!(
        "{H}#X obj 20 20 loadbang 5.0;\n#X obj 20 40 r __hv_init 7;\n#X obj 20 60 r foo 7;\n\
         #X obj 20 80 print;\n#X connect 1 0 3 0;\n"
    );
    let p = parse_patch(&pd).expect("parses");
    assert_eq!(p.nodes[0].body, vec!["5.0"]);
    assert_eq!(p.nodes[1].body, vec!["__hv_init", "7"]);
    assert!(p.nodes[2].body.is_empty());
    let q = lower_hv_init(&p).expect("rewrites");
    assert!(is_hv_init_recv(&q.nodes[1]));
    assert_eq!(q.nodes[1].name, "loadbang");
    assert_eq!(init_priority(&q.nodes[1]), Ok(Some(7)));
    assert_eq!(init_priority(&q.nodes[0]), Ok(None));
    assert_eq!(q.nodes[2], p.nodes[2]);
    // a patch with no `r __hv_init` is returned unchanged
    let plain = format!("{H}#X obj 20 20 loadbang;\n#X obj 20 40 print;\n#X connect 0 0 1 0;\n");
    let pp = parse_patch(&plain).expect("parses");
    assert_eq!(lower_hv_init(&pp).expect("ok").nodes, pp.nodes);
}

/// Python's int() of the argument string (J02).
#[test]
fn py_int_text_rules() {
    let n = |t: &str| {
        let mut node = parse_patch(&format!("{H}#X obj 0 0 loadbang {t};\n"))
            .expect("parses")
            .nodes
            .remove(0);
        node.body = vec![t.to_string()];
        init_priority(&node)
    };
    assert_eq!(n("5"), Ok(Some(5)));
    assert_eq!(n("+5"), Ok(Some(5)));
    assert_eq!(n("-12"), Ok(Some(-12)));
    assert_eq!(n("007"), Ok(Some(7)));
    assert_eq!(n("1_000"), Ok(Some(1000)));
    assert_eq!(n("0"), Ok(None));
    assert_eq!(n("-0"), Ok(None));
    assert_eq!(n("5.0"), Ok(None));
    assert_eq!(n("1e3"), Ok(None));
    assert_eq!(n("foo"), Ok(None));
    assert_eq!(n("1__0"), Ok(None));
    assert_eq!(n("_1"), Ok(None));
    assert_eq!(
        n("99999999999999999999999999999999999999999"),
        Err(HV_INIT_PRIO_TEXT_REFUSAL)
    );
}

/// order_init: descending priority, a pseudo instance in parse order, explicit ties in parse order, the range
/// and bound refusals.
#[test]
fn order_init_rules() {
    // two computed at depths 2 and 3 (deeper first), one explicit 2500 between them
    let v = vec![
        rx(10, None, 2, 0),
        rx(11, Some(2500), 2, 1),
        rx(12, None, 3, 2),
    ];
    assert_eq!(order_init(&v, 10), Ok(vec![12, 11, 10]));
    // equal explicit priorities keep parse order
    let v = vec![
        rx(1, Some(7), 2, 5),
        rx(2, Some(7), 3, 1),
        rx(3, Some(7), 2, 9),
    ];
    assert_eq!(order_init(&v, 10), Ok(vec![2, 1, 3]));
    // an explicit 1995 within [2000 - 10, 1999] of a computed depth-2 receiver: refused
    let v = vec![rx(1, None, 2, 0), rx(2, Some(1995), 2, 1)];
    assert_eq!(order_init(&v, 10), Err((2, HV_INIT_PRIO_RANGE_REFUSAL)));
    // 1989 is below the range: lowered
    let v = vec![rx(1, None, 2, 0), rx(2, Some(1989), 2, 1)];
    assert_eq!(order_init(&v, 10), Ok(vec![1, 2]));
    // 1000 or more receive objects
    let v = vec![rx(1, None, 2, 0), rx(2, None, 2, 1)];
    assert_eq!(order_init(&v, 1000), Err((1, HV_INIT_BOUND_REFUSAL)));
    // one receiver: never refused
    assert_eq!(order_init(&[rx(4, Some(1999), 2, 0)], 5000), Ok(vec![4]));
}

/// recv_bound counts receive-family nodes, GUIs and the library receives (librecv85).
#[test]
fn recv_bound_counts() {
    let pd = format!(
        "{H}#X obj 0 0 r a;\n#X obj 0 0 catch~ b;\n#X obj 0 0 loadbang;\n#X obj 0 0 lop~ 100;\n\
         #X obj 0 0 poly 4;\n#X obj 0 0 tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1;\n\
         #X floatatom 0 0 5 0 0 0 - - -;\n#X obj 0 0 + 1;\n"
    );
    assert_eq!(
        recv_bound(&parse_patch(&pd).expect("parses")),
        1 + 1 + 1 + 1 + 13 + 1 + 1
    );
}

/// un13: `until <arg>` is accepted (until.pd has no `$n`: J28-J30); symbolatom's text is the true one (J26-J27).
#[test]
fn until_arg_and_symbolatom_text() {
    let pd = format!(
        "{H}#X obj 20 20 until 5;\n#X obj 150 20 print o0;\n#X obj 280 20 loadbang;\n#X obj 410 20 t b b;\n\
         #X msg 540 20 bang;\n#X msg 670 20 2;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 1 4 0;\n\
         #X connect 4 0 0 0;\n#X connect 3 0 5 0;\n#X connect 5 0 0 0;\n"
    );
    assert_eq!(prints(&pd), vec!["o0: bang", "o0: bang"]);
    let sa = format!(
        "{H}#X obj 20 20 loadbang;\n#X msg 20 40 symbol foo;\n#X symbolatom 20 60 10 0 0 0 - - -;\n\
         #X obj 20 80 print o0;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
    );
    // hvcc mode lowers it (libs/pd/symbolatom.pd = [symbol $1]): the `symbol foo` message is forwarded to the print.
    assert_eq!(
        symbolatom_cycle221_tests::lines(&sa),
        vec!["o0: symbol foo"]
    );
    // the pd modes keep the refusal
    for mode in [
        crate::pdparse::CompatMode::Libpd,
        crate::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = crate::pdparse::parse_patch(&sa).expect("parses");
        p.compat = mode;
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.contains(SYMBOLATOM_REFUSAL), "{}", e);
        assert!(!e.contains("host input"), "{}", e);
    }
}

mod symbolatom_cycle221_tests;
