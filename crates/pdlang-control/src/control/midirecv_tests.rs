//! hvcc's MIDI receive names in a patch: a user receive of a MIDI name is a host receiver, the MIDI input objects'
//! unread creation args, and a `;` remote send to a MIDI receive name.

use super::midiin_tests::events;
use super::*;
use crate::pdparse::parse_patch_hvcc as parse_patch;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

const HEAD: &str = "#N canvas 0 0 100 100 10;\n";

fn plan(pd: &str) -> QueuePlan {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a queue plan")
}
fn err(pd: &str) -> String {
    ControlPlan::build(&parse_patch(pd).expect("parses"))
        .expect_err("refused")
        .into_text()
}
fn trace(q: &QueuePlan, ev: &str) -> Vec<String> {
    q.run_host(48000.0, &events(ev))
        .0
        .into_iter()
        .map(|(ts, l, a)| {
            let s: Vec<String> = a
                .iter()
                .map(|x| match x {
                    TVal::Bang => "bang".into(),
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!(
                "[@ {:.3}] {}: {}",
                ts as f64 * 1000.0 / 48000.0,
                l,
                s.join(" ")
            )
        })
        .collect()
}
fn hash(n: &str) -> String {
    format!("{:08x}", hv_hash_str(n))
}

/// A user receive of each of the 8 names, with NO MIDI input object, is a host receiver (inert on the static
/// path, the host message would be dropped). `r` and `receive` alike.
#[test]
fn b98_every_midi_receiver_alone_is_a_host_receiver() {
    for (k, n) in MIDI_IN_RECEIVERS.iter().enumerate() {
        let cls = if k % 2 == 0 { "r" } else { "receive" };
        let pd = format!(
            "{}#X obj 0 0 {} {};\n#X obj 0 30 print oR;\n#X connect 0 0 1 0;\n",
            HEAD, cls, n
        );
        let p = parse_patch(&pd).unwrap();
        assert!(p.nodes.iter().any(is_midi_in_recv), "{}", n);
        assert!(!p.nodes.iter().any(is_midi_in_obj), "{}", n);
        let q = plan(&pd);
        let t = trace(&q, &format!("send {} 0 60 100 3\nprocess 1024\n", hash(n)));
        assert_eq!(t, ["[@ 0.000] oR: 60 100 3"], "{}", n);
    }
}

/// A receive of any OTHER name is not a MIDI receiver (the static path keeps it).
#[test]
fn b98_other_names_are_not_midi_receivers() {
    for n in [
        "__hv_noteout",
        "notein",
        "__hv_init",
        "x__hv_notein",
        "__hv_notein2",
    ] {
        let p = parse_patch(&format!("{}#X obj 0 0 r {};\n", HEAD, n)).unwrap();
        assert!(!p.nodes.iter().any(is_midi_in_recv), "{}", n);
    }
}

/// Two receivers of one name fire in instantiation order; a sub-patch receiver (deeper) first.
#[test]
fn b98_two_receivers_and_a_subpatch_receiver() {
    let q = plan(&format!(
        "{}#X obj 0 0 r __hv_notein;\n#X obj 0 30 print A;\n#X obj 90 0 r __hv_notein;\n#X obj 90 30 print B;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        HEAD
    ));
    assert_eq!(
        trace(&q, "send 67e37ca3 0 60 100 0\nprocess 1024\n"),
        ["[@ 0.000] A: 60 100 0", "[@ 0.000] B: 60 100 0"]
    );
    let q = plan(&format!(
        "{}#X obj 0 0 r __hv_ctlin;\n#X obj 0 30 print R;\n#N canvas 0 0 400 300 sub 0;\n#X obj 0 0 r __hv_ctlin;\n\
         #X obj 0 30 outlet;\n#X connect 0 0 1 0;\n#X restore 90 0 pd sub;\n#X obj 90 30 print S;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        HEAD
    ));
    assert_eq!(
        trace(&q, "send 41be0f9c 0 64 7 2\nprocess 1024\n"),
        ["[@ 0.000] S: 64 7 2", "[@ 0.000] R: 64 7 2"]
    );
}

/// A receiver beside an `[s __hv_notein]` sender gets both the sender's message and the host's.
#[test]
fn b98_receiver_beside_a_sender() {
    let q = plan(&format!(
        "{}#X obj 0 0 r __hv_notein;\n#X obj 0 30 print oR;\n#X obj 90 0 loadbang;\n#X msg 90 30 64 50 1;\n\
         #X obj 90 60 s __hv_notein;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        HEAD
    ));
    assert_eq!(
        trace(&q, "send 67e37ca3 0 60 100 0\nprocess 1024\n"),
        ["[@ 0.000] oR: 64 50 1", "[@ 0.000] oR: 60 100 0"]
    );
}

/// A decoupled signal chain is fine; a receiver coupled to the signal graph is refused with a TRUE text (it
/// names the receive, not a MIDI object), and a patch WITH a MIDI object keeps the MIDI object's text.
#[test]
fn b98_signal_coupling() {
    let q = plan(&format!(
        "{}#X obj 0 0 r __hv_pgmin;\n#X obj 0 30 print oR;\n#X obj 90 0 osc~ 440;\n#X obj 90 30 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        HEAD
    ));
    assert_eq!(
        trace(&q, "send 2e1ea03d 0 9 0\nprocess 1024\n"),
        ["[@ 0.000] oR: 9 0"]
    );
    // c87_sigc's chain (r -> unpack -> mtof -> osc~ -> dac~) lowers; the refused shape below
    // adds an env~ -> print (a signal -> control edge the host-parameter coupling does not lower).
    let _ = plan(&format!(
        "{}#X obj 0 0 r __hv_notein;\n#X obj 0 30 unpack f f f;\n#X obj 0 60 mtof;\n#X obj 0 90 osc~;\n\
         #X obj 0 120 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
        HEAD
    ));
    let coupled = "#X obj 0 0 r __hv_notein;\n#X obj 0 30 unpack f f f;\n#X obj 0 60 mtof;\n#X obj 0 90 osc~;\n\
         #X obj 0 120 dac~;\n#X obj 100 120 env~;\n#X obj 100 150 print e;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n";
    let e = err(&format!("{}{}", HEAD, coupled));
    assert!(
        e.contains(MIDI_RECV_SIGNAL_REFUSAL) && e.contains("`r` (node 0)"),
        "{}",
        e
    );
    let e = err(&format!("{}{}#X obj 200 0 notein;\n", HEAD, coupled));
    assert!(
        e.contains(MIDI_SIGNAL_REFUSAL) && e.contains("`notein` (node 7)"),
        "{}",
        e
    );
}

/// A creation arg past an abstraction's highest `$k` is never read: `notein 2 5` = `notein 2`,
/// `ctlin 7 2 5` = `ctlin 7 2`, `midiin 3` / `midiin foo` / `midirealtimein foo bar` = no arg.
#[test]
fn bf29_extra_args_of_the_midi_input_objects_are_ignored() {
    let pairs = [
        ("notein 2 5", "notein 2", "67e37ca3", "60 100 1"),
        ("notein 2 foo", "notein 2", "67e37ca3", "60 100 1"),
        ("ctlin 7 2 5", "ctlin 7 2", "41be0f9c", "64 7 1"),
        ("bendin 0 9", "bendin", "3083f0f7", "100 4"),
        ("pgmin 3 x", "pgmin 3", "2e1ea03d", "5 2"),
        ("touchin 1 1", "touchin 1", "553925bd", "70 0"),
        ("polytouchin 0 0 0", "polytouchin", "bc530f59", "90 60 6"),
        ("midiin 3", "midiin", "149631be", "144 0"),
        ("midiin foo", "midiin", "149631be", "144 2"),
        (
            "midirealtimein foo bar",
            "midirealtimein",
            "6fff0bcf",
            "248 0",
        ),
    ];
    for (a, b, h, v) in pairs {
        let ev = format!("send {} 0 {}\nsend {} 0 {}\nprocess 1024\n", h, v, h, v);
        let mk = |o: &str| {
            format!(
                "{}#X obj 0 0 {};\n#X obj 0 30 print o0;\n#X obj 90 30 print o1;\n#X obj 180 30 print o2;\n\
                 #X connect 0 0 1 0;\n#X connect 0 1 2 0;\n",
                HEAD, o
            )
        };
        let (ta, tb) = (trace(&plan(&mk(a)), &ev), trace(&plan(&mk(b)), &ev));
        assert!(!tb.is_empty(), "{}", b);
        assert_eq!(ta, tb, "{} vs {}", a, b);
    }
}

/// An arg the abstraction DOES read keeps its check (`notein foo`: hvcc rejects `[i foo]`).
#[test]
fn bf29_a_read_arg_is_still_checked() {
    let e = err(&format!(
        "{}#X obj 0 0 notein foo;\n#X obj 0 30 print o0;\n#X connect 0 0 1 0;\n",
        HEAD
    ));
    assert!(
        e.contains(QUEUE_ARGS_REFUSAL) && e.contains("creation arg 1"),
        "{}",
        e
    );
    let e = err(&format!(
        "{}#X obj 0 0 ctlin 7 foo 5;\n#X obj 0 30 print o0;\n#X connect 0 0 1 0;\n",
        HEAD
    ));
    assert!(
        e.contains(QUEUE_ARGS_REFUSAL) && e.contains("creation arg 2"),
        "{}",
        e
    );
}

/// A `;` remote send to a MIDI receive name: `[loadbang] -> [bang \; __hv_notein 60 100 0(` beside `notein` = [msg] -> [s].
#[test]
fn b39_remote_send_to_a_midi_receiver_name() {
    let pd = format!(
        "{}#X obj 0 0 notein;\n#X obj 0 30 print o0;\n#X obj 90 30 print o1;\n#X obj 180 30 print o2;\n\
         #X obj 270 0 loadbang;\n#X msg 270 30 bang \\; __hv_notein 60 100 0;\n#X connect 0 0 1 0;\n\
         #X connect 0 1 2 0;\n#X connect 0 2 3 0;\n#X connect 4 0 5 0;\n",
        HEAD
    );
    let q = plan(&pd);
    assert_eq!(
        trace(&q, "process 1024\n"),
        ["[@ 0.000] o2: 1", "[@ 0.000] o1: 100", "[@ 0.000] o0: 60"]
    );
    // Without the notein object: the remote send reaches a user receiver of the name.
    let q = plan(&format!(
        "{}#X obj 0 0 r __hv_bendin;\n#X obj 0 30 print oR;\n#X obj 90 0 loadbang;\n\
         #X msg 90 30 bang \\; __hv_bendin 7 1 \\; __hv_bendin 8 2;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
        HEAD
    ));
    assert_eq!(
        trace(&q, "process 1024\n"),
        ["[@ 0.000] oR: 7 1", "[@ 0.000] oR: 8 2"]
    );
}

/// Every other `;` shape on the queue keeps its refusal: a non-MIDI receiver, a mix, an empty remote message.
#[test]
fn b39_other_remote_shapes_stay_refused() {
    for body in [
        "bang \\; foo 1",
        "bang \\; __hv_notein 1 2 3 \\; foo 1",
        "bang \\; __hv_notein",
    ] {
        let e = err(&format!(
            "{}#X obj 0 0 notein;\n#X obj 0 30 print o0;\n#X obj 90 0 loadbang;\n#X msg 90 30 {};\n\
             #X obj 0 60 s foo;\n#X obj 0 90 r foo;\n#X obj 0 120 print F;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
             #X connect 5 0 6 0;\n",
            HEAD, body
        ));
        assert!(e.contains(QUEUE_REMOTE_REFUSAL), "{}: {}", body, e);
    }
}

/// The rewrite itself: the new box is fed from the upstream's OUTLET 0 (pd2hv's add_parsed_connection(up, 0,
/// ...)) after the patch's own edges, and the original box keeps its local message.
#[test]
fn b39_rewrite_shape() {
    let p = parse_patch(&format!(
        "{}#X obj 0 0 t b b;\n#X msg 0 30 1 \\; __hv_touchin 5 0;\n#X obj 0 60 print L;\n#X connect 0 1 1 0;\n\
         #X connect 1 0 2 0;\n",
        HEAD
    ))
    .unwrap();
    let q = lower_midi_remote_sends(&p);
    assert_eq!(q.nodes.len(), p.nodes.len() + 2);
    assert_eq!(q.nodes[1].body, ["1"]);
    let m = &q.nodes[3];
    let s = &q.nodes[4];
    assert_eq!(
        (m.name.as_str(), m.body.clone()),
        ("msg", vec!["5".to_string(), "0".to_string()])
    );
    assert_eq!(
        (s.name.as_str(), s.args.clone()),
        ("s", vec![Arg::Sym("__hv_touchin".into())])
    );
    assert_eq!(&q.edges[..2], &p.edges[..]);
    assert_eq!(
        (
            q.edges[2].src_node,
            q.edges[2].src_outlet,
            q.edges[2].dst_node
        ),
        (NodeId::new(0), OutletIdx::new(0), m.index)
    );
    assert_eq!(
        (q.edges[3].src_node, q.edges[3].dst_node),
        (m.index, s.index)
    );
    // A patch without such a box is returned unchanged.
    let r = parse_patch(&format!("{}#X msg 0 0 1 \\; foo 2;\n", HEAD)).unwrap();
    assert_eq!(lower_midi_remote_sends(&r), r);
}
