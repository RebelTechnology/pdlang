//! A bang into the left inlet of a class with no bang method ([`super::PD_NO_BANG_CLASSES`]) in libpd / pdlang mode
//! is Pd's: the post `<class>: no method for 'bang'` (an `error` print) and no output, on the static loadbang
//! schedule, at a scheduled `del` dispatch and on the timed path (`makenote`'s `pipe`). hvcc mode keeps its own
//! rule. The renders against libpd: `tests/cases/nomethod.mk`.
use super::super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn plan(body: &str, mode: CompatMode) -> ControlPlan {
    let p = pt(body, mode);
    with_host_receives(Some(Vec::new()), || ControlPlan::build(&desugar_gui(&p)))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("engaged")
}

fn atom(a: &MAtom) -> String {
    match a {
        MAtom::F(f) => format!("{}", f),
        MAtom::Bang => "bang".to_string(),
        MAtom::Sym(s) => s.clone(),
        other => format!("{:?}", other),
    }
}

/// Each print of `ops` as `label: atoms`.
fn prints(ops: &[CtlOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms.iter().map(atom).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// The timed plan's prints as `ms label: atoms` over 100 ms at 48 kHz.
fn tprints(p: &ControlPlan) -> Vec<String> {
    p.timed
        .as_ref()
        .expect("the timed path")
        .trace_at(48000.0, 4800)
        .into_iter()
        .map(|(ts, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{} {}: {}", ts / 48, label, v.join(" "))
        })
        .collect()
}

fn post(class: &str) -> String {
    format!("error: {}: no method for 'bang'", class)
}

/// `loadbang -> [<obj>]`, its outlet 0 to `[print o0]` (a control class) or to `dac~` (a signal class), a
/// constant tone to `dac~`.
fn body(obj: &str, signal: bool) -> String {
    format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 print o0;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 {} {};\n#X connect 3 0 4 0;\n",
        obj,
        if signal { 4 } else { 2 },
        if signal { 1 } else { 0 }
    )
}

#[test]
fn a_loadbang_into_a_control_class_posts_pds_error_and_sends_nothing() {
    for (obj, class) in [
        ("mtof", "mtof"),
        ("dbtorms", "dbtorms"),
        ("sin", "sin"),
        ("wrap", "wrap"),
        ("abs", "abs"),
        ("stripnote", "stripnote"),
    ] {
        for m in PD_MODES {
            let p = plan(&body(obj, false), m);
            assert!(
                p.queue.is_none() && p.timed.is_none(),
                "{:?} {}: the static schedule",
                m,
                obj
            );
            assert_eq!(prints(&p.root_ops), vec![post(class)], "{:?} {}", m, obj);
        }
    }
}

#[test]
fn a_bang_into_sig_does_not_post_sigs_text() {
    // The pd modes put a `sig~` of their own in front of a message-fed signal inlet (`+~`'s right inlet: Pd posts
    // that inlet's error, not `sig~`'s), and the static schedule does not tell it from a user's `sig~`: neither posts
    // (the user's box lacks Pd's post, `PD_NO_BANG_CLASSES`).
    for m in PD_MODES {
        let p = plan(&body("sig~ 3", true), m);
        assert!(prints(&p.root_ops).is_empty(), "{:?}", m);
    }
}

#[test]
fn a_loadbang_into_a_signal_class_posts_pds_error_and_sets_nothing() {
    for (obj, class) in [("line~", "line~")] {
        for m in PD_MODES {
            let p = plan(&body(obj, true), m);
            assert!(
                p.queue.is_none() && p.timed.is_none(),
                "{:?} {}: the static schedule",
                m,
                obj
            );
            assert_eq!(prints(&p.root_ops), vec![post(class)], "{:?} {}", m, obj);
            assert_eq!(
                p.root_ops.len(),
                1,
                "{:?} {}: the post is the only op",
                m,
                obj
            );
        }
    }
}

#[test]
fn a_float_into_the_same_box_keeps_its_path() {
    // `[60(` then a bang into `mtof` (a `t b f`'s outlets, right to left): Pd's mtof(60), then the post.
    let b = "#X obj 0 0 loadbang;\n#X msg 0 0 60;\n#X obj 0 0 t b f;\n#X obj 0 0 mtof;\n#X obj 0 0 print o0;\n\
             #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 1 3 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n";
    for m in PD_MODES {
        let p = plan(b, m);
        assert_eq!(
            prints(&p.root_ops),
            vec!["o0: 261.62555".to_string(), post("mtof")],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_del_bang_into_a_class_posts_at_the_dispatch() {
    let b = "#X obj 0 0 loadbang;\n#X obj 0 0 del 5;\n#X obj 0 0 sqrt;\n#X obj 0 0 print o0;\n\
             #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        // The static schedule refuses a post at a dispatch's time (`pd_no_bang_dispatch_refusal`); the timed path
        // takes the patch and posts at 5 ms.
        let p = plan(b, m);
        assert_eq!(tprints(&p), vec![format!("5 {}", post("sqrt"))], "{:?}", m);
    }
}

#[test]
fn the_static_schedule_refuses_a_post_at_a_dispatch() {
    let b = "#X obj 0 0 loadbang;\n#X obj 0 0 del 5;\n#X obj 0 0 sqrt;\n#X obj 0 0 print o0;\n\
             #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 4 0 5 0;\n";
    for m in PD_MODES {
        let p = desugar_gui(&pt(b, m));
        let e = with_host_receives(Some(Vec::new()), || ControlPlan::build_mode(&p, false))
            .err()
            .unwrap_or_else(|| panic!("{:?}: the static schedule refuses", m));
        assert!(
            e.text().contains("a bang into `sqrt` from a scheduled del bang (vanilla Pd posts \"sqrt: no method for 'bang'\""),
            "{:?}: {}",
            m,
            e
        );
    }
}

/// `loadbang -> [t b b]`: its right outlet a bang into `makenote 100 50`, its left `[60(` through it.
const MAKENOTE: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 60;\n#X obj 0 0 makenote 100 50;\n\
     #X obj 0 0 print o0;\n#X obj 0 0 print o1;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
     #X connect 1 1 3 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 1 5 0;\n\
     #X connect 6 0 7 0;\n";

#[test]
fn a_bang_into_makenote_posts_once_and_sends_no_note() {
    for m in PD_MODES {
        let p = plan(MAKENOTE, m);
        assert_eq!(
            tprints(&p),
            vec![
                format!("0 {}", post("makenote")),
                "0 o1: 100".to_string(),
                "0 o0: 60".to_string(),
                "50 o1: 0".to_string(),
                "50 o0: 60".to_string(),
            ],
            "{:?}",
            m
        );
    }
}

/// The run-time queue's prints as `ms label: atoms` over 100 ms at 48 kHz.
fn qprints(p: &ControlPlan) -> Vec<String> {
    p.queue
        .as_ref()
        .expect("the run-time queue")
        .run(48000.0, 4800)
        .into_iter()
        .map(|(ts, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{} {}: {}", ts / 48, label, v.join(" "))
        })
        .collect()
}

/// `text get`, `text delete` (a float method only) and `poly` (float, `stop`, `clear`, `resize`, `steal`) build on
/// the run-time queue (text.rs, poly.rs): a bang into the left inlet, from the loadbang or from a `del` 5 ms
/// later, is Pd's post as the queue's `error` print, and nothing is sent or changed (the text keeps its line).
#[test]
fn a_bang_into_text_get_text_delete_or_poly_posts_on_the_queue() {
    for (obj, class) in [
        ("text get tx", "text get"),
        ("text delete tx", "text delete"),
        ("poly 4", "poly"),
    ] {
        for (via, at) in [("t b", "0"), ("del 5", "5")] {
            let b = format!(
                "#X obj 0 0 loadbang;\n#X obj 0 0 {};\n#X obj 0 0 {};\n#X obj 0 0 print o0;\n\
                 #X obj 0 0 text define -k tx;\n#A set 1 \\; 2 \\;;\n#X obj 0 0 text size tx;\n\
                 #X obj 0 0 print n;\n#X obj 0 0 del 10;\n#X obj 0 0 r pin;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 0 0 7 0;\n#X connect 7 0 5 0;\n\
                 #X connect 5 0 6 0;\n",
                via, obj
            );
            for m in PD_MODES {
                assert_eq!(
                    qprints(&plan(&b, m)),
                    vec![format!("{} {}", at, post(class)), "10 n: 2".to_string()],
                    "{:?} {} {}",
                    m,
                    obj,
                    via
                );
            }
        }
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    // hvcc's makenote.pd sends the bang on as a note (its `unpack` passes it to the `pipe`); no class posts.
    let p = plan(MAKENOTE, CompatMode::Hvcc);
    let t = tprints(&p);
    assert!(t.iter().all(|l| !l.contains("error:")), "{:?}", t);
    assert!(t.iter().any(|l| l == "0 o1: 100"), "{:?}", t);
    for (obj, signal) in [
        ("mtof", false),
        ("sin", false),
        ("sig~", true),
        ("line~", true),
    ] {
        let p = plan(&body(obj, signal), CompatMode::Hvcc);
        let all = prints(&p.root_ops);
        assert!(
            all.iter().all(|l| !l.starts_with("error:")),
            "{}: {:?}",
            obj,
            all
        );
    }
}

/// `loadbang -> metro 300 -> [<obj>]` (the run-time queue), `pre` boxes first, each control outlet to
/// `[print o<i>]`, a signal outlet to `dac~` beside an `osc~ 440` tone (the census probes of
/// `tests/patches/nomethod/pnmq_*.pd`).
fn metro_body(obj: &str, nout: usize, signal: bool, pre: &[&str]) -> String {
    let mut b = String::new();
    for p in pre {
        b.push_str(&format!("#X obj 0 0 {};\n", p));
    }
    let lb = pre.len();
    let o = lb + 2;
    b.push_str(&format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n#X obj 0 0 {};\n",
        obj
    ));
    for i in 0..nout {
        b.push_str(&format!("#X obj 0 0 print o{};\n", i));
    }
    let osc = o + 1 + nout;
    b.push_str("#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n");
    b.push_str(&format!(
        "#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n",
        lb,
        lb + 1,
        lb + 1,
        o
    ));
    for i in 0..nout {
        b.push_str(&format!("#X connect {} {} {} 0;\n", o, i, o + 1 + i));
    }
    b.push_str(&format!("#X connect {} 0 {} 0;\n", osc, osc + 1));
    if signal {
        b.push_str(&format!("#X connect {} 0 {} 1;\n", o, osc + 1));
    } else {
        b.push_str(&format!("#X connect {} 0 {} 1;\n", osc, osc + 1));
    }
    b
}

/// The queue's prints over `ms` milliseconds at 48 kHz.
fn qprints_ms(p: &ControlPlan, ms: u64) -> Vec<String> {
    p.queue
        .as_ref()
        .expect("the run-time queue")
        .run(48000.0, ms * 48)
        .into_iter()
        .map(|(ts, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{} {}: {}", ts / 48, label, v.join(" "))
        })
        .collect()
}

/// The census classes: box text, class, control outlets, a signal outlet, boxes made first.
const QCLASSES: &[(&str, &str, usize, bool, &[&str])] = &[
    ("mtof", "mtof", 1, false, &[]),
    ("ftom", "ftom", 1, false, &[]),
    ("powtodb", "powtodb", 1, false, &[]),
    ("rmstodb", "rmstodb", 1, false, &[]),
    ("dbtopow", "dbtopow", 1, false, &[]),
    ("dbtorms", "dbtorms", 1, false, &[]),
    ("sin", "sin", 1, false, &[]),
    ("cos", "cos", 1, false, &[]),
    ("tan", "tan", 1, false, &[]),
    ("atan", "atan", 1, false, &[]),
    ("sqrt", "sqrt", 1, false, &[]),
    ("exp", "exp", 1, false, &[]),
    ("abs", "abs", 1, false, &[]),
    ("wrap", "wrap", 1, false, &[]),
    ("stripnote", "stripnote", 2, false, &[]),
    ("makenote 100 50", "makenote", 2, false, &[]),
    ("line~", "line~", 0, true, &[]),
    ("line", "line", 1, false, &[]),
    ("tabread tcs", "tabread", 1, false, &["table tcs 8"]),
    ("tabread4 tcs", "tabread4", 1, false, &["table tcs 8"]),
    ("tabwrite tcs", "tabwrite", 0, false, &["table tcs 8"]),
    ("delread~ dcs", "delread~", 0, true, &["delwrite~ dcs 100"]),
];

/// Every metro bang into a census class is Pd's post on the queue and nothing else (makenote plays no note):
/// one-node classes (mtof, sin, line~), expanded ones (stripnote's `t`, makenote's `__slice`s: one post however
/// many nodes the inlet feeds) and the queue-route classes (line, the table classes, delread~).
#[test]
fn a_metro_bang_into_a_class_posts_on_the_queue() {
    for (obj, class, nout, signal, pre) in QCLASSES {
        for m in PD_MODES {
            let p = plan(&metro_body(obj, *nout, *signal, pre), m);
            let want: Vec<String> = [0, 300, 600]
                .iter()
                .map(|t| format!("{} {}", t, post(class)))
                .collect();
            assert_eq!(qprints_ms(&p, 700), want, "{:?} {}", m, obj);
        }
    }
}

/// `loadbang -> metro 300 -> [t b b]`: its right outlet `[60(` into the box, its left a bang. The float keeps its
/// path, then the bang posts.
fn metro_float_then_bang(obj: &str, nout: usize, pre: &[&str]) -> String {
    let mut b = String::new();
    for p in pre {
        b.push_str(&format!("#X obj 0 0 {};\n", p));
    }
    let k = pre.len();
    b.push_str(&format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 300;\n#X obj 0 0 t b b;\n#X msg 0 0 60;\n#X obj 0 0 {};\n",
        obj
    ));
    for i in 0..nout {
        b.push_str(&format!("#X obj 0 0 print o{};\n", i));
    }
    b.push_str("#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n");
    let o = k + 4;
    b.push_str(&format!(
        "#X connect {k} 0 {} 0;\n#X connect {} 0 {} 0;\n#X connect {} 1 {} 0;\n#X connect {} 0 {o} 0;\n\
         #X connect {} 0 {o} 0;\n",
        k + 1,
        k + 1,
        k + 2,
        k + 2,
        k + 3,
        k + 2,
        k + 3,
    ));
    for i in 0..nout {
        b.push_str(&format!("#X connect {o} {i} {} 0;\n", o + 1 + i));
    }
    let osc = o + 1 + nout;
    b.push_str(&format!(
        "#X connect {osc} 0 {} 0;\n#X connect {osc} 0 {} 1;\n",
        osc + 1,
        osc + 1
    ));
    b
}

#[test]
fn a_float_into_a_queue_box_keeps_its_path() {
    for m in PD_MODES {
        let p = plan(&metro_float_then_bang("mtof", 1, &[]), m);
        assert_eq!(
            qprints_ms(&p, 100),
            vec!["0 o0: 261.62555".to_string(), format!("0 {}", post("mtof"))],
            "{:?}",
            m
        );
        // stripnote: a float with no velocity is a note-off, which stripnote drops; then the post.
        let p = plan(&metro_float_then_bang("stripnote", 2, &[]), m);
        assert_eq!(
            qprints_ms(&p, 100),
            vec![format!("0 {}", post("stripnote"))],
            "{:?}",
            m
        );
        let p = plan(
            &metro_float_then_bang("tabread tcs", 1, &["table tcs 8"]),
            m,
        );
        assert_eq!(
            qprints_ms(&p, 100),
            vec!["0 o0: 0".to_string(), format!("0 {}", post("tabread"))],
            "{:?}",
            m
        );
    }
}

/// makenote with a float between bangs: each float plays a note (its note-off 50 ms later), each bang posts.
#[test]
fn makenote_on_the_queue_plays_floats_and_posts_bangs() {
    for m in PD_MODES {
        let p = plan(&metro_float_then_bang("makenote 100 50", 2, &[]), m);
        assert_eq!(
            qprints_ms(&p, 400),
            vec![
                "0 o1: 100".to_string(),
                "0 o0: 60".to_string(),
                format!("0 {}", post("makenote")),
                "50 o1: 0".to_string(),
                "50 o0: 60".to_string(),
                "300 o1: 100".to_string(),
                "300 o0: 60".to_string(),
                format!("300 {}", post("makenote")),
                "350 o1: 0".to_string(),
                "350 o0: 60".to_string(),
            ],
            "{:?}",
            m
        );
    }
}

/// A host bang into `[r x @hv_param] -> [mtof]` is Pd's post; a host float still converts.
#[test]
fn a_host_bang_into_mtof_posts() {
    let b =
        "#X obj 0 0 r x @hv_param;\n#X obj 0 0 mtof;\n#X obj 0 0 print o0;\n#X obj 0 0 osc~ 440;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n";
    let h = super::super::prims::hv_hash_str("x");
    for m in PD_MODES {
        let p = plan(b, m);
        let q = p.queue.as_ref().expect("the run-time queue");
        let ev: Vec<HostEvent> = vec![
            Err(512),
            Ok((h, 0.0, vec![])),
            Err(512),
            Ok((h, 0.0, vec![69.0])),
            Err(512),
        ];
        let (pr, _) = q.run_host(48000.0, &ev);
        let got: Vec<String> = pr
            .into_iter()
            .map(|(ts, label, atoms)| {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        TVal::F(f) => format!("{}", f),
                        TVal::S(s) => s.clone(),
                        TVal::Bang => "bang".to_string(),
                    })
                    .collect();
                format!("{} {}: {}", ts, label, v.join(" "))
            })
            .collect();
        assert_eq!(
            got,
            vec![format!("512 {}", post("mtof")), "1024 o0: 440".to_string()],
            "{:?}",
            m
        );
    }
}

/// hvcc mode keeps its queue: no class posts; hvcc's makenote.pd plays a note on a bang.
#[test]
fn hvcc_mode_queue_is_unchanged() {
    for (obj, _, nout, signal, pre) in QCLASSES {
        if obj.starts_with("delread~") || obj.starts_with("tab") || *obj == "line" {
            // hvcc mode builds these probes another way (or refuses them); not this rule's.
            continue;
        }
        let p = plan(&metro_body(obj, *nout, *signal, pre), CompatMode::Hvcc);
        let all = qprints_ms(&p, 700);
        assert!(
            all.iter().all(|l| !l.contains("error:")),
            "{}: {:?}",
            obj,
            all
        );
        if obj.starts_with("makenote") {
            assert!(all.iter().any(|l| l == "0 o1: 100"), "{:?}", all);
        }
    }
}

/// A loadbang into `line`, `tabread`, `tabread4`, `tabwrite` or `delread~` builds on the run-time queue
/// (`ControlPlan::build`'s routes): Pd's post at 0 ms, once.
#[test]
fn a_loadbang_into_a_queue_route_class_posts() {
    for (obj, class, pre, signal) in [
        ("line", "line", "", false),
        ("tabread tcs", "tabread", "table tcs 8", false),
        ("tabread4 tcs", "tabread4", "table tcs 8", false),
        ("tabwrite tcs", "tabwrite", "table tcs 8", false),
        ("delread~ dcs", "delread~", "delwrite~ dcs 100", true),
    ] {
        // Box 0 the table or delay line, 1 loadbang, 2 the class, 3 `print o0`, 4 `osc~`, 5 `dac~`.
        let b = format!(
            "#X obj 0 0 {pre};\n#X obj 0 0 loadbang;\n#X obj 0 0 {obj};\n#X obj 0 0 print o0;\n\
             #X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 1 0 2 0;\n#X connect 4 0 5 0;\n{}",
            if signal {
                "#X connect 2 0 5 1;\n"
            } else if class == "tabwrite" {
                ""
            } else {
                "#X connect 2 0 3 0;\n"
            }
        );
        for m in PD_MODES {
            let p = plan(&b, m);
            assert_eq!(
                qprints_ms(&p, 100),
                vec![format!("0 {}", post(class))],
                "{:?} {}",
                m,
                obj
            );
        }
    }
}
