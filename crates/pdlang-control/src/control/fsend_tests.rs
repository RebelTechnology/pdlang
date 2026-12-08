//! Pd's `send` method of `float` / `int` and `float`'s `symbol` method (src/x_connective.c at f009fd8d:
//! `pdfloat_send`, `pdint_send`, `pdfloat_symbol`) in the libpd / pdlang modes, on the static loadbang schedule
//! (`Sim::pd_value_method_s`) and the run-time queue (`QSim::pd_value_method_q`): the stored value (an `int`'s
//! truncated) to the receives of the name or Pd's `no such object` post, strtod's conversion of a symbol's text
//! ([`pd_strtod`], checked against the C library's `strtod`), and Pd's posts for a `send` without a symbol and a
//! `symbol` into `int`. The rows of tests/cases/fsend.mk check the same shapes line by line against libpd. hvcc
//! mode keeps its refusals.
use super::{pd_strtod, pd_value_method, PdValArg, PdValMeth};
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    insert_binop_vars(&p)
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The loadbang instant's prints (`label: atoms`) of the static schedule's own plan.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let plan = ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged");
    assert!(
        plan.queue.is_none() && plan.timed.is_none(),
        "{:?}: not the static schedule",
        mode
    );
    plan.root_ops
        .iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => {
                let t: Vec<String> = atoms.iter().map(atom_text).collect();
                Some(format!("{}: {}", label, t.join(" ")))
            }
            _ => None,
        })
        .collect()
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints after one host bang to `pin`.
fn queue_prints(body: &str, mode: CompatMode) -> Vec<String> {
    let events: Vec<HostEvent> = vec![
        Err(512),
        Ok((hv_hash_str("pin"), 0.0, Vec::new())),
        Err(512),
    ];
    build_queue(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .run_host(48000.0, &events)
        .0
        .into_iter()
        .map(|(_, l, v)| {
            let t: Vec<String> = v.iter().map(tval_text).collect();
            format!("{}: {}", l, t.join(" "))
        })
        .collect()
}

fn queue_refusal(body: &str, mode: CompatMode) -> String {
    match build_queue(&pt(body, mode)) {
        Ok(_) => panic!("{:?}: the queue builds", mode),
        Err(e) => e,
    }
}

/// `msg` (box 1) into `obj` (box 2) into `print D` (3), from `loadbang` (0); an `osc~` to the `dac~` (4-6).
fn lb(msg: &str, obj: &str) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print D;\n#X obj 0 0 osc~ 330;\n\
         #X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 4 0 5 0;\n#X connect 5 0 6 0;\n",
        msg, obj
    )
}

/// [`lb`]'s patch fed from `[r pin]` (box 0) instead, with `[r pqx] -> [print R]` (7, 8).
fn q(msg: &str, obj: &str) -> String {
    format!(
        "#X obj 0 0 r pin;\n#X msg 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print D;\n#X obj 0 0 osc~ 330;\n\
         #X obj 0 0 *~ 0.1;\n#X obj 0 0 dac~;\n#X obj 0 0 r pqx;\n#X obj 0 0 print R;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n",
        msg, obj
    )
}

extern "C" {
    fn strtod(s: *const std::ffi::c_char, end: *mut *mut std::ffi::c_char) -> f64;
}

/// The C library's `strtod` on `s`: `None` when it reads nothing (Pd's `f == 0 && s_name == str_end`).
fn c_strtod(s: &str) -> Option<f64> {
    let c = std::ffi::CString::new(s).expect("no NUL");
    let mut end: *mut std::ffi::c_char = std::ptr::null_mut();
    // SAFETY: `c` is a NUL-terminated string that outlives the call, and `end` a valid out pointer.
    let v = unsafe { strtod(c.as_ptr(), &mut end) };
    if v == 0.0 && std::ptr::eq(end, c.as_ptr()) {
        None
    } else {
        Some(v)
    }
}

/// `pd_strtod` reads what the C library's `strtod` reads, value and sign bit, on the probe names and the grammar's
/// edges (white space, signs, a point or an exponent with no digits after, `inf` / `infinity` / `nan` in any case,
/// hexadecimal floats, overflow and underflow).
#[test]
fn strtod_matches_the_c_library() {
    let cases = [
        "12",
        "1e3",
        "0x10",
        "inf",
        "-3abc",
        "pqy",
        "",
        " 7",
        "\t-2.5x",
        "+4",
        "-",
        "+",
        ".",
        ".5",
        "5.",
        "1e",
        "1e+",
        "1e-2z",
        "1E2",
        "-inf",
        "INFINITY",
        "infinit",
        "Inf3",
        "nan",
        "-nan",
        "NaN(12)",
        "0x",
        "0xg",
        "0x.8",
        "0x1.8p1",
        "0X1P-3",
        "0x10p",
        "0xffp+2x",
        "0x10000000000000000000",
        "1e400",
        "-1e400",
        "1e-400",
        "0",
        "-0",
        "00012",
        "3.4028235e38",
        "3.4028236e38",
        "1.17549435e-38",
        "abc12",
        "--1",
    ];
    for s in cases {
        let mine = pd_strtod(s).unwrap_or_else(|e| panic!("`{}`: {}", s, e));
        let c = c_strtod(s);
        match (mine, c) {
            (None, None) => {}
            (Some(a), Some(b)) if a.is_nan() && b.is_nan() => {
                assert_eq!(a.is_sign_negative(), b.is_sign_negative(), "`{}`", s)
            }
            (Some(a), Some(b)) => assert_eq!(a.to_bits(), b.to_bits(), "`{}`: {} vs C {}", s, a, b),
            _ => panic!("`{}`: {:?} vs C {:?}", s, mine, c),
        }
    }
    assert_eq!(pd_strtod("0x10").unwrap(), Some(16.0));
    assert_eq!(pd_strtod("-3abc").unwrap(), Some(-3.0));
    assert_eq!(pd_strtod("pqy").unwrap(), None);
}

/// A hexadecimal float of more than 53 significant bits, or a subnormal or overflowing one, is not converted.
#[test]
fn strtod_refuses_an_inexact_hexadecimal_float() {
    for s in [
        "0x1fffffffffffffff",
        "0x1p-1074",
        "0x1p1024",
        "0x1.0000000000001p-1030",
    ] {
        assert_eq!(
            pd_strtod(s),
            Err(crate::control::host::PD_VALUE_HEX_REFUSAL),
            "`{}`",
            s
        );
    }
    // The same digits within range are exact: trailing zero digits leave the value as it is.
    assert_eq!(
        pd_strtod("0x1fffffffffffff").unwrap(),
        Some(9007199254740991.0)
    );
    assert_eq!(pd_strtod("0x1p-1022").unwrap(), Some(f64::MIN_POSITIVE));
}

/// The methods by selector and argument, Pd's posts spelled word by word.
#[test]
fn value_methods_by_selector() {
    let post = |s: &str| PdValMeth::Post(s.split(' ').map(String::from).collect());
    assert_eq!(
        pd_value_method("float", "send", PdValArg::Sym("pqx")),
        Some(PdValMeth::Send("pqx".into()))
    );
    assert_eq!(
        pd_value_method("int", "send", PdValArg::Sym("pqx")),
        Some(PdValMeth::Send("pqx".into()))
    );
    for a in [PdValArg::Missing, PdValArg::Num] {
        assert_eq!(
            pd_value_method("float", "send", a),
            Some(post("bad arguments for message 'send' to object 'float'"))
        );
        assert_eq!(
            pd_value_method("int", "send", a),
            Some(post("bad arguments for message 'send' to object 'int'"))
        );
        // A `symbol` message whose argument is no symbol is the empty symbol's.
        assert_eq!(
            pd_value_method("float", "symbol", a),
            Some(PdValMeth::Post(
                ["couldn't", "convert", "", "to", "float"]
                    .map(String::from)
                    .to_vec()
            ))
        );
    }
    assert_eq!(
        pd_value_method("float", "symbol", PdValArg::Sym("1e3")),
        Some(PdValMeth::Float(1000.0))
    );
    assert_eq!(
        pd_value_method("float", "symbol", PdValArg::Sym("pqy")),
        Some(post("couldn't convert pqy to float"))
    );
    assert_eq!(
        pd_value_method("int", "symbol", PdValArg::Sym("12")),
        Some(post("int: no method for 'symbol'"))
    );
    for sel in ["send", "symbol"] {
        assert_eq!(
            pd_value_method("float", sel, PdValArg::RtSym),
            Some(PdValMeth::Refuse(
                crate::control::host::PD_VALUE_RTSYM_REFUSAL.to_string()
            ))
        );
    }
    assert_eq!(pd_value_method("float", "set", PdValArg::Num), None);
    assert_eq!(pd_value_method("float", "foo", PdValArg::Sym("x")), None);
}

/// The static schedule: `symbol` converts or posts, `int` has no symbol method, a `send` to a name nothing is bound
/// to and a `send` without a symbol post Pd's errors.
#[test]
fn static_schedule_methods() {
    for m in PD {
        assert_eq!(
            static_prints(
                &lb(
                    "symbol inf \\, symbol -3abc \\, symbol 0x10 \\, bang",
                    "f 3"
                ),
                m
            ),
            ["D: inf", "D: -3", "D: 16", "D: 16"]
        );
        assert_eq!(
            static_prints(&lb("symbol pqy \\, symbol 12 \\, symbol", "f 3"), m),
            [
                "error: couldn't convert pqy to float",
                "error: couldn't convert  to float",
                "error: couldn't convert  to float"
            ]
        );
        assert_eq!(
            static_prints(&lb("symbol pqy", "int 3"), m),
            ["error: int: no method for 'symbol'"]
        );
        assert_eq!(
            static_prints(&lb("send pqz \\, send \\, send 4", "f 3"), m),
            [
                "error: pqz: no such object",
                "error: bad arguments for message 'send' to object 'float'",
                "error: bad arguments for message 'send' to object 'float'"
            ]
        );
    }
}

/// The run-time queue: the stored value (an `int`'s truncated toward zero, never -0) to the receives of the name,
/// `symbol` stored and output, the posts.
#[test]
fn queue_methods() {
    for m in PD {
        assert_eq!(queue_prints(&q("send pqx", "f 3"), m), ["R: 3"]);
        assert_eq!(queue_prints(&q("send pqx", "int 3.7"), m), ["R: 3"]);
        assert_eq!(queue_prints(&q("send pqx", "i -2.5"), m), ["R: -2"]);
        assert_eq!(queue_prints(&q("send pqx", "int -0.5"), m), ["R: 0"]);
        assert_eq!(
            queue_prints(
                &q(
                    "7 \\, send pqx \\, send pqz \\, symbol 1e3x \\, send pqx",
                    "f 3"
                ),
                m
            ),
            [
                "D: 7",
                "R: 7",
                "error: pqz: no such object",
                "D: 1000",
                "R: 1000"
            ]
        );
        assert_eq!(
            queue_prints(&q("symbol pqy \\, symbol -inf \\, send", "f 3"), m),
            [
                "error: couldn't convert pqy to float",
                "D: -inf",
                "error: bad arguments for message 'send' to object 'float'"
            ]
        );
        assert_eq!(
            queue_prints(&q("symbol pqy \\, send pqx", "int -3.7"), m),
            ["error: int: no method for 'symbol'", "R: -3"]
        );
    }
}

/// A `send` to a name a table is bound to, and a `symbol` holding a run-time symbol, stay refused by name.
#[test]
fn queue_refusals_by_name() {
    for m in PD {
        let tab = format!("{}#X obj 0 0 table pqx;\n", q("send pqx", "f 3"));
        let e = queue_refusal(&tab, m);
        assert!(
            e.contains("a name another object than a receive may be bound to"),
            "{:?}: {}",
            m,
            e
        );
        // A `[symbol]` cell holding one of two symbols outputs a run-time symbol.
        let rt = "#X obj 0 0 r pin;\n#X obj 0 0 symbol;\n#X obj 0 0 f 3;\n#X obj 0 0 print D;\n\
                  #X obj 0 0 r pa;\n#X msg 0 0 symbol x;\n#X obj 0 0 r pb;\n#X msg 0 0 symbol y;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 4 0 5 0;\n\
                  #X connect 5 0 1 1;\n#X connect 6 0 7 0;\n#X connect 7 0 1 1;\n";
        // The queue's run-time symbol rule refuses it before the value object's methods, naming no hvcc rule.
        let e = queue_refusal(rt, m);
        assert!(
            e.contains("a run-time symbol") && !e.contains("hvcc"),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// A build that exposes only the receives it lists refuses a `send` to a name with no receive it takes: the
/// no-sender proof does not count the `send`, so the driver's `without_unexposed_recvs` drops a receive of the name,
/// which would never fire where Pd sends to it.
#[test]
fn a_send_to_an_unlisted_name_is_refused_under_a_listed_receive_rule() {
    let build = |names: &[&str], m: CompatMode| {
        with_host_receives(Some(names.iter().map(|s| s.to_string()).collect()), || {
            let (p, _) = without_unexposed_recvs(&pt(&q("send pqx", "f 3"), m));
            build_queue(&p).map(|_| ())
        })
    };
    for m in PD {
        let e = build(&["pin"], m).expect_err("refused");
        assert!(
            e.contains(&crate::control::host::pd_value_send_unlowered_refusal(
                "pqx"
            )),
            "{:?}: {}",
            m,
            e
        );
        // Listed, the receive is lowered and takes the value.
        let p = build(&["pin", "pqx"], m);
        assert!(p.is_ok(), "{:?}: {:?}", m, p.err());
    }
}

/// hvcc mode keeps its refusals of a symbol into a value object.
#[test]
fn hvcc_mode_keeps_its_refusals() {
    let e = queue_refusal(&q("send pqx", "f 3"), CompatMode::Hvcc);
    assert!(
        e.contains(crate::control::host::QUEUE_VALUE_REFUSAL),
        "{}",
        e
    );
    let e =
        ControlPlan::build(&pt(&lb("symbol pqy", "f 3"), CompatMode::Hvcc)).expect_err("refused");
    assert!(e.contains("hvcc stores"), "{}", e);
}
