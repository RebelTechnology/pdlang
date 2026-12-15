//! Pd's `list store` on the run-time queue in the libpd / pdlang modes (`QSim::pd_list_store_q`, after x_list.c at
//! f009fd8d) when host bangs reach it through other objects than message boxes: a receive or a `trigger` straight
//! into its left inlet keeps the store's `send` names known, so the receive is a host receiver, and `get` with
//! constant floats. The rows of tests/cases/lsqueue.mk check the same patches line by line against libpd.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).unwrap();
    p.compat = mode;
    p
}

fn tval_text(v: &TVal) -> String {
    match v {
        TVal::Bang => "bang".to_string(),
        TVal::F(f) => format!("{}", f),
        TVal::S(s) => s.clone(),
    }
}

/// The queue's prints `label: atoms` after a bang to each name of `names` in turn, a 512-sample block after each.
fn queue_prints(p: &Patch, names: &[&str]) -> Vec<String> {
    let mut events: Vec<HostEvent> = vec![Err(512)];
    for nm in names {
        events.push(Ok((hv_hash_str(nm), 0.0, Vec::new())));
        events.push(Err(512));
    }
    build_queue(p)
        .unwrap_or_else(|e| panic!("{:?}: {}", p.compat, e))
        .run_host(48000.0, &events)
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

/// `list store 1 2 3` (box 0) into `print L` (1); `[r go]` straight into the store, `[r tb] -> [t b]` and
/// `[r fill] -> [7 8(` into its right inlet.
const BANGED: &str = "#X obj 20 140 list store 1 2 3;\n#X obj 20 170 print L;\n#X obj 20 20 r go;\n\
    #X obj 120 20 r tb;\n#X obj 120 50 t b;\n#X obj 220 20 r fill;\n#X msg 220 50 7 8;\n#X connect 0 0 1 0;\n\
    #X connect 2 0 0 0;\n#X connect 3 0 4 0;\n#X connect 4 0 0 0;\n#X connect 5 0 6 0;\n#X connect 6 0 0 1;\n";

/// A host bang from a receive or through `[t b]` outputs the stored list, whichever list the store holds.
#[test]
fn a_bang_from_a_receive_or_a_trigger_outputs_the_stored_list() {
    for mode in PD_MODES {
        let p = pt(BANGED, mode);
        assert_eq!(
            crate::control::host::pd_list_store_sends_known_q(&p),
            Some(Vec::new())
        );
        assert_eq!(
            queue_prints(&p, &["go", "tb", "fill", "go", "tb"]),
            ["L: 1 2 3", "L: 1 2 3", "L: 7 8", "L: 7 8"],
            "{:?}",
            mode
        );
    }
}

/// An object that may pass a `send` message on (`[t a]`, a receive an in-patch `s` sends to) still leaves the
/// store's `send` names unknown; hvcc mode knows none.
#[test]
fn a_feed_that_may_carry_send_leaves_the_names_unknown() {
    let t_a = BANGED.replace("t b;", "t a;");
    let sent = format!(
        "{}#X obj 320 20 loadbang;\n#X obj 320 50 s go;\n#X connect 7 0 8 0;\n",
        BANGED
    );
    for mode in PD_MODES {
        assert_eq!(
            crate::control::host::pd_list_store_sends_known_q(&pt(&t_a, mode)),
            None
        );
        assert_eq!(
            crate::control::host::pd_list_store_sends_known_q(&pt(&sent, mode)),
            None
        );
    }
    let p = pt(BANGED, CompatMode::Hvcc);
    assert_eq!(crate::control::host::pd_list_store_sends_known_q(&p), None);
}

/// `list store 1 2 3` (box 0), outlet 0 into `print L`, outlet 1 into `print R`; `[r g<k>] -> [<msg>(` into its
/// left inlet for each message, `[r fill] -> [7 8 9 10(` into its right inlet.
fn get_body(msgs: &[&str]) -> String {
    let mut s = "#X obj 20 140 list store 1 2 3;\n#X obj 20 170 print L;\n#X obj 120 170 print R;\n\
                 #X obj 220 20 r fill;\n#X msg 220 50 7 8 9 10;\n#X connect 0 0 1 0;\n#X connect 0 1 2 0;\n\
                 #X connect 3 0 4 0;\n#X connect 4 0 0 1;\n"
        .to_string();
    for (k, m) in msgs.iter().enumerate() {
        let r = 5 + 2 * k;
        s += &format!(
            "#X obj 20 20 r g{};\n#X msg 20 50 {};\n#X connect {} 0 {} 0;\n#X connect {} 0 0 0;\n",
            k,
            m,
            r,
            r + 1,
            r + 1
        );
    }
    s
}

/// `get` with constant floats takes its slice of each stored list (Pd's `list_store_get`): a count of 0 is 1, a
/// negative count runs to the end, and a range outside the list is a bang out of outlet 1.
#[test]
fn get_with_constant_floats() {
    let msgs = [
        "get 1 2", "get 0 -1", "get 3 1", "get 2", "get -1 1", "get 3 -1",
    ];
    for mode in PD_MODES {
        let p = pt(&get_body(&msgs), mode);
        let order = [
            "g0", "g1", "g2", "g3", "g4", "g5", "fill", "g0", "g1", "g2", "g3", "g5",
        ];
        assert_eq!(
            queue_prints(&p, &order),
            [
                "L: 2 3",
                "L: 1 2 3",
                "R: bang",
                "L: 3",
                "R: bang",
                "R: bang",
                "L: 8 9",
                "L: 7 8 9 10",
                "L: 10",
                "L: 9",
                "L: 10",
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn get_range_follows_list_store_get() {
    let r = super::pd_list_store_get_range;
    assert_eq!(r(3, 1, 2), Some(1..3));
    assert_eq!(r(3, 2, 0), Some(2..3));
    assert_eq!(r(3, 0, -1), Some(0..3));
    assert_eq!(r(3, 2, -5), Some(2..3));
    assert_eq!(r(3, 3, -1), None);
    assert_eq!(r(3, 3, 1), None);
    assert_eq!(r(3, -1, 1), None);
    assert_eq!(r(0, 0, 0), None);
}

/// The methods the queue still does not model, and a `get` of other atoms than one or two constant floats, are
/// refused with the queue's own reason, naming the method.
#[test]
fn other_methods_are_refused_by_name() {
    for (m, why) in [
        ("append 4 5", "the `append` method"),
        ("prepend 7", "the `prepend` method"),
        ("insert 1 9", "the `insert` method"),
        ("delete 0", "the `delete` method"),
        ("set 0 9", "the `set` method"),
        ("get x", "a `get` other than one or two constant floats"),
        ("get 0 1 2", "a `get` other than one or two constant floats"),
    ] {
        for mode in PD_MODES {
            let e = build_queue(&pt(&get_body(&[m]), mode))
                .map(|_| ())
                .expect_err("refused");
            assert!(
                e.text().contains(super::PD_LSTORE_QUEUE_REFUSAL) && e.text().contains(why),
                "{} {:?}: {}",
                m,
                mode,
                e
            );
        }
    }
}
