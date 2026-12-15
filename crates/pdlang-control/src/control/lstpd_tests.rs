//! `list store`, `list split` and `list append` in the libpd / pdlang modes on the static loadbang schedule: Pd's
//! methods (src/x_list.c `list_store_*`, `list_split_*`, `list_append_list`), its console posts as `error` prints
//! (`badarg`, an index out of range, `no method`, `inlet_wrong`, `no such object`) and `list store`'s synchronous
//! `send`. Expected lines are libpd 0.56-5's (the rows of tests/cases/lstpd.mk). hvcc mode keeps its refusals.
use crate::control::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

fn atom_text(a: &MAtom) -> String {
    match a {
        MAtom::F(v) => format!("{}", v),
        MAtom::Bang => "bang".to_string(),
        MAtom::Stop => "stop".to_string(),
        MAtom::Sym(s) => s.clone(),
    }
}

/// The static plan's prints `label: atoms`, in order.
fn static_prints(body: &str, mode: CompatMode) -> Vec<String> {
    ControlPlan::build(&pt(body, mode))
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e))
        .expect("a control plan")
        .all_ops()
        .filter_map(|o| match o {
            CtlOp::Print { label, atoms } => Some(format!(
                "{}: {}",
                label,
                atoms.iter().map(atom_text).collect::<Vec<_>>().join(" ")
            )),
            _ => None,
        })
        .collect()
}

/// Each pd mode prints `want`; hvcc mode refuses with a text holding `hvcc_why`.
fn check(body: &str, want: &[&str], hvcc_why: &str) {
    for mode in PD_MODES {
        assert_eq!(static_prints(body, mode), want, "{:?}", mode);
    }
    let e = ControlPlan::build(&pt(body, CompatMode::Hvcc)).expect_err("hvcc refuses");
    assert!(e.text().contains(hvcc_why), "hvcc: {}", e);
}

/// A loadbang's `t b b` sending `[M1(` (right) then `[M0(` (left) into a `list store` whose outlets print `G` / `R`.
fn store2(m0: &str, m1_right: &str) -> String {
    format!(
        "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X msg 10 70 {};\n#X msg 100 70 {};\n#X obj 10 100 list store;\n\
         #X obj 10 130 print G;\n#X obj 100 130 print R;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X connect 1 1 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 1;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n",
        m0, m1_right
    )
}

/// `list append`'s output fed back into its own right inlet through `t a a`: Pd copies the stored list out first.
#[test]
fn list_append_feedback_into_its_right_inlet() {
    let body = "#X obj 10 10 loadbang;\n#X msg 10 40 1 2;\n#X obj 10 70 list append;\n#X obj 10 100 t a a;\n\
                #X obj 10 130 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                #X connect 3 0 4 0;\n#X connect 3 1 2 1;\n";
    check(body, &["print: 1 2"], "a feedback path");
}

/// `get` without an index (`A_FLOAT` missing) and with a symbol count: Pd's `badarg` post, nothing out.
#[test]
fn get_with_bad_arguments_is_pds_badarg_post() {
    let want = ["error: bad arguments for message 'get' to object 'list store'"];
    check(&store2("get", "1 2"), &want, "the `get` index");
    for mode in PD_MODES {
        assert_eq!(
            static_prints(&store2("get 0 x", "1 2"), mode),
            want,
            "{:?}",
            mode
        );
    }
}

/// `get` ranges: the default count is 1, a negative count runs to the end, and a range outside the list bangs the
/// right outlet.
#[test]
fn get_ranges() {
    for (m, want) in [
        ("get 1", "G: 2"),
        ("get 1 -1", "G: 2 3"),
        ("get 0 3", "G: 1 2 3"),
        ("get 3 -1", "R: bang"),
        ("get 2 2", "R: bang"),
        ("get -1", "R: bang"),
    ] {
        for mode in PD_MODES {
            assert_eq!(
                static_prints(&store2(m, "1 2 3"), mode),
                [want],
                "{} {:?}",
                m,
                mode
            );
        }
    }
}

/// `set` at an index outside the list posts Pd's error and leaves it; inside, it overwrites up to the list's end.
#[test]
fn set_out_of_range_posts_and_keeps_the_list() {
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 t b b b;\n#X msg 10 70 bang;\n#X msg 100 70 set -1 5;\n\
                #X msg 190 70 1 2;\n#X obj 10 100 list store;\n#X obj 10 130 print G;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n#X connect 2 0 5 0;\n\
                #X connect 3 0 5 0;\n#X connect 4 0 5 1;\n#X connect 5 0 6 0;\n";
    check(
        body,
        &["error: list_store_set: index -1 out of range", "G: 1 2"],
        "writes before the start",
    );
    for (set, want) in [
        (
            "set 2 5",
            vec!["error: list_store_set: index 2 out of range", "G: 1 2"],
        ),
        ("set 1 7 8 9", vec!["G: 1 7"]),
    ] {
        let b = body.replace("set -1 5", set);
        for mode in PD_MODES {
            assert_eq!(static_prints(&b, mode), want, "{} {:?}", set, mode);
        }
    }
}

/// A `set` whose symbol comes out of `list trim` (another list object's output): Pd copies the atom.
#[test]
fn set_of_a_symbol_from_another_list_object() {
    let body = "#X obj 10 10 loadbang;\n#X obj 10 40 t b b b;\n#X msg 10 70 bang;\n#X msg 100 70 set 0 z;\n\
                #X msg 190 70 1 2;\n#X obj 100 100 list trim;\n#X obj 10 130 list store;\n#X obj 10 160 print G;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 3 0;\n#X connect 1 2 4 0;\n\
                #X connect 2 0 6 0;\n#X connect 3 0 5 0;\n#X connect 5 0 6 0;\n#X connect 4 0 6 1;\n\
                #X connect 6 0 7 0;\n";
    check(body, &["G: list z 2"], "another list object's buffer");
}

/// `insert`, `delete`, `append`, `prepend` and `get` / `set` ranges on a list holding symbols stored from the right
/// inlet (libpd's trace of the probe).
#[test]
fn store_get_set_insert_delete_ranges() {
    let msgs = [
        "a 1 b 2",
        "get 0 2",
        "get 1 -1",
        "get 3",
        "get 4",
        "get 2 5",
        "set 1 9 c",
        "set 3 7 8 9",
        "bang",
        "set 5 1",
        "insert 2 x",
        "bang",
        "delete 0 -1",
        "bang",
        "get 0",
        "append 5 6",
        "prepend k",
        "bang",
        "9",
        "delete 1 2",
        "bang",
    ];
    let k = msgs.len();
    let mut b = format!(
        "#X obj 10 10 loadbang;\n#X obj 100 10 t{};\n",
        " b".repeat(k)
    );
    for (i, m) in msgs.iter().enumerate() {
        b.push_str(&format!(
            "#X msg {} {} {};\n",
            10 + 90 * (i % 7),
            50 + 40 * (i / 7),
            m
        ));
    }
    let st = 2 + k;
    b.push_str(
        "#X obj 10 300 list store;\n#X obj 10 330 print G;\n#X obj 100 330 print R;\n#X connect 0 0 1 0;\n",
    );
    for i in 0..k {
        // The trigger fires right to left: its outlet k-1-i sends message i.
        b.push_str(&format!("#X connect 1 {} {} 0;\n", k - 1 - i, 2 + i));
        b.push_str(&format!(
            "#X connect {} 0 {} {};\n",
            2 + i,
            st,
            usize::from(i == 0)
        ));
    }
    b.push_str(&format!(
        "#X connect {} 0 {} 0;\n#X connect {} 1 {} 0;\n",
        st,
        st + 1,
        st,
        st + 2
    ));
    let want = [
        "G: list a 1",
        "G: 1 b 2",
        "G: 2",
        "R: bang",
        "R: bang",
        "G: list a 9 c 7",
        "error: list_store_set: index 5 out of range",
        "G: list a 9 x c 7",
        "G: bang",
        "R: bang",
        "G: list k 5 6",
        "G: 9 k 5 6",
        "G: symbol k",
    ];
    check(&b, &want, "use-after-free");
}

/// `insert` at a negative index and `delete` outside the list post Pd's errors; an unknown selector is Pd's
/// `no method` post.
#[test]
fn insert_delete_out_of_range_and_no_method() {
    for (m, want) in [
        (
            "insert -1 5",
            "error: list_store_insert: index -1 out of range",
        ),
        ("delete 2", "error: list_store_delete: index 2 out of range"),
        (
            "delete x",
            "error: bad arguments for message 'delete' to object 'list store'",
        ),
        ("foo 1", "error: list store: no method for 'foo'"),
    ] {
        for mode in PD_MODES {
            assert_eq!(
                static_prints(&store2(m, "1 2"), mode),
                [want],
                "{} {:?}",
                m,
                mode
            );
        }
    }
}

/// `send foo` delivers the stored list to `[r foo]` at once; a float name is Pd's `badarg` post; a name nothing is
/// bound to is Pd's `no such object` post.
#[test]
fn send_on_the_static_schedule() {
    let send = |m: &str, right: &str, recv: &str| {
        format!(
            "#X obj 10 10 loadbang;\n#X obj 10 40 t b b;\n#X msg 100 70 {};\n#X msg 10 70 {};\n\
             #X obj 10 100 list store;\n#X obj 10 130 print L;\n#X obj 200 100 r {};\n#X obj 200 130 + 1;\n\
             #X obj 200 160 print F;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 1 1 2 0;\n\
             #X connect 2 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 6 0 7 0;\n\
             #X connect 7 0 8 0;\n",
            right, m, recv
        )
    };
    check(
        &send("send foo", "3", "foo"),
        &["F: 4"],
        "must connect only to `print` inlets",
    );
    check(
        &send("send 5", "1 2", "foo"),
        &["error: bad arguments for message 'send' to object 'list store'"],
        "whose name element is not a symbol",
    );
    for mode in PD_MODES {
        assert_eq!(
            static_prints(&send("send bar", "3", "foo"), mode),
            ["error: bar: no such object"],
            "{:?}",
            mode
        );
    }
}

/// `send foo` from a store holding `10 20 30` to `[r foo] -> [print oR]` in a patch with a signal chain.
#[test]
fn send_to_a_print_receive() {
    let body = "#X obj 20 20 list store;\n#X obj 150 20 print o0;\n#X obj 280 20 print o1;\n#X obj 410 20 loadbang;\n\
                #X obj 540 20 t b b;\n#X msg 670 20 10 20 30;\n#X msg 20 70 send foo;\n#X obj 150 70 r foo;\n\
                #X obj 280 70 print oR;\n#X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 3 0 4 0;\n\
                #X connect 4 1 5 0;\n#X connect 5 0 0 1;\n#X connect 4 0 6 0;\n#X connect 6 0 0 0;\n\
                #X connect 7 0 8 0;\n#X msg 20 200 0.5;\n#X obj 20 230 sig~;\n#X obj 20 260 dac~;\n\
                #X connect 4 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 11 0;\n";
    check(body, &["oR: 10 20 30"], "the `send` message");
}
