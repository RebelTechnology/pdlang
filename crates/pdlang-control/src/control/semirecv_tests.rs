//! The receives a pd-mode in-patch sender with a run-time target may reach ([`RtReach`]): a message box's `;` part
//! whose target is a `$k` and a `text sequence -g` line keep such a receive in the public default build (no receive
//! exposed to the host), as Pd binds it, with no `unexposed-receive` warning. A receive none of them can reach still
//! warns, and hvcc mode is unchanged. Pd's "no such object" post of a `;` part ends in its trailing space. The
//! renders against libpd are the compliance test suite's p196f, p198c, p198h, p207f and p216e rows.
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// The names the public default build warns `unexposed-receive` for, sorted, and whether every other connected
/// receive of `p` is still a receive.
fn unexposed(p: &Patch) -> Vec<String> {
    let (q, w) = with_host_receives(Some(Vec::new()), || without_unexposed_recvs(p));
    let mut names: Vec<String> = w
        .iter()
        .map(|w| {
            assert_eq!(w.name, warn::UNEXPOSED_RECEIVE, "{}", w.text);
            let nm = w.text.split('\'').nth(1).expect("a quoted name");
            nm.to_string()
        })
        .collect();
    names.sort();
    for n in p.nodes.iter().filter(|n| is_recv_obj(n)) {
        let nm = bus_name(n).expect("a plain name");
        let kept = q.node(n.index).is_some_and(is_recv_obj);
        assert_eq!(kept, !names.contains(&nm), "{}: {:?}", nm, q.nodes);
    }
    names
}

/// `[r NAME] -> [print NAME]` for each name, from node `at` on.
fn recvs(names: &[&str], at: usize) -> String {
    let mut s = String::new();
    for nm in names {
        s += &format!("#X obj 0 0 r {};\n#X obj 0 0 print {};\n", nm, nm);
    }
    for k in 0..names.len() {
        s += &format!("#X connect {} 0 {} 0;\n", at + 2 * k, at + 2 * k + 1);
    }
    s
}

/// A loadbang into `[symbol foo(` into `[pack s f]` into `[; $1 $2 7(` (p198c's shape: the target's domain is not
/// read), then the receives.
fn semi_from_pack(names: &[&str], mode: CompatMode) -> Patch {
    let body = "#X obj 0 0 loadbang;\n#X msg 0 0 symbol foo;\n#X obj 0 0 pack s f;\n#X msg 0 0 \\; \\$1 \\$2 7;\n\
                #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        .to_string()
        + &recvs(names, 4);
    pt(&body, mode)
}

#[test]
fn a_dollar_target_of_open_domain_keeps_every_receive() {
    for m in PD_MODES {
        assert!(
            unexposed(&semi_from_pack(&["foo", "bar"], m)).is_empty(),
            "{:?}",
            m
        );
    }
}

#[test]
fn a_dollar_target_from_makefilename_keeps_the_names_its_format_makes() {
    for m in PD_MODES {
        // p198h / p207f's shape: `[makefilename dst%d]` into `[go $1; $1 1(`; `dst2` can be made, `dst` and
        // `dstx2` cannot, `other` is nothing's.
        let body =
            "#X obj 0 0 loadbang;\n#X obj 0 0 makefilename dst%d;\n#X msg 0 0 go \\$1 \\; \\$1 1;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                .to_string() + &recvs(&["dst2", "dst", "dstx2", "other"], 3);
        assert_eq!(
            unexposed(&pt(&body, m)),
            ["dst", "dstx2", "other"],
            "{:?}",
            m
        );
        // A box that starts with `;` has its first target there (binbuf_eval), and a `set` format joins.
        let body =
            "#X obj 0 0 loadbang;\n#X obj 0 0 makefilename go%d;\n#X msg 0 0 \\; \\$1 bang;\n\
                    #X msg 0 0 set p%dq;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 0;\n"
                .to_string()
                + &recvs(&["go0", "p-3q", "other"], 4);
        assert_eq!(unexposed(&pt(&body, m)), ["other"], "{:?}", m);
    }
}

/// `text define -k t` with `record`, a `[text sequence t -g]` (and `extra` boxes after it), then the receives.
fn seq_g(record: &str, extra: &str, names: &[&str], mode: CompatMode) -> Patch {
    let k = 2 + extra.matches("#X obj").count();
    let body = format!(
        "#X obj 0 0 text define -k t;\n#A set {};\n#X obj 0 0 text sequence t -g;\n{}",
        record, extra
    ) + &recvs(names, k);
    pt(&body, mode)
}

#[test]
fn a_text_sequence_g_line_keeps_the_receive_its_first_symbol_names() {
    for m in PD_MODES {
        // p196f's shape: a line's leading numbers are a wait, its first symbol the target; after a `,` the target
        // holds (`c` is a selector), and a line of numbers sends nothing.
        let rec = "5 a 1 \\; b 2 \\, c 3 \\; 7 8 \\;";
        assert_eq!(
            unexposed(&seq_g(rec, "", &["a", "b", "c", "other"], m)),
            ["c", "other"],
            "{:?}",
            m
        );
        // p216e's shape: a text written at run time may start a line with any name.
        let ins = "#X obj 0 0 text insert t 0;\n";
        assert!(
            unexposed(&seq_g(rec, ins, &["a", "c", "other"], m)).is_empty(),
            "{:?}",
            m
        );
        // Without `-g` the lines go out of the outlet: no receive is reached.
        let body = "#X obj 0 0 text define -k t;\n#A set a 1 \\;;\n#X obj 0 0 text sequence t;\n"
            .to_string()
            + &recvs(&["a"], 2);
        assert_eq!(unexposed(&pt(&body, m)), ["a"], "{:?}", m);
    }
}

#[test]
fn hvcc_mode_counts_no_run_time_target() {
    // hvcc's `;` targets are literal names (PdMessageObject.py): the receives keep their warning.
    assert_eq!(
        unexposed(&semi_from_pack(&["bar", "foo"], CompatMode::Hvcc)),
        ["bar", "foo"]
    );
}

#[test]
fn the_reach_leaves_every_host_entry_as_it_was() {
    // D102: which receives are host entries does not move under either receive rule.
    for m in PD_MODES {
        let p = semi_from_pack(&["foo", "bar"], m);
        for rule in [None, Some(Vec::new()), Some(vec!["foo".to_string()])] {
            let all = with_host_receives(rule.clone(), || plain_host_recvs_all(&p));
            let names: Vec<&str> = all.iter().map(|(_, nm, _)| nm.as_str()).collect();
            let want: &[&str] = match &rule {
                None => &["foo", "bar"],
                Some(v) if v.is_empty() => &[],
                Some(_) => &["foo"],
            };
            assert_eq!(names, want, "{:?} {:?}", m, rule);
        }
    }
}

#[test]
fn the_no_such_object_post_ends_in_pds_space() {
    for m in PD_MODES {
        let body = "#X obj 0 0 loadbang;\n#X msg 0 0 symbol nobody;\n#X msg 0 0 \\; \\$1 3;\n\
                    #X obj 0 0 r foo;\n#X obj 0 0 print f;\n#X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 5 0 6 0;\n\
                    #X connect 6 0 7 0;\n";
        let q = ControlPlan::build(&desugar_gui(&pt(body, m)))
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        let lines: Vec<String> = q
            .run(48000.0, 480)
            .into_iter()
            .map(|(_, label, atoms)| {
                let v: Vec<String> = atoms
                    .iter()
                    .map(|a| match a {
                        TVal::S(s) => s.clone(),
                        other => format!("{:?}", other),
                    })
                    .collect();
                format!("{}: {}", label, v.join(" "))
            })
            .collect();
        assert_eq!(lines, ["error: nobody: no such object "], "{:?}", m);
    }
}

#[test]
fn a_format_makes_its_text_around_the_conversion() {
    let f = |s: &str| super::super::symvals::makefilename::parse_format(s).expect("a format");
    assert!(fmt_may_make(&f("dst%03d"), "dst007"));
    assert!(fmt_may_make(&f("dst%d"), "dst-1"));
    assert!(!fmt_may_make(&f("dst%d"), "dst"));
    assert!(fmt_may_make(&f("%x.k"), "ff.k"));
    assert!(!fmt_may_make(&f("%x.k"), "fg.k"));
    assert!(fmt_may_make(&f("%s-x"), "abc-x"));
    assert!(!fmt_may_make(&f("%s-x"), "abc-y"));
    assert!(fmt_may_make(&f("plain"), "plain"));
    assert!(!fmt_may_make(&f("plain"), "plain2"));
}
