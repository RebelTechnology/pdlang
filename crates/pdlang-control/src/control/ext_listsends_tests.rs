//! Tests of the `listsends` line (docs/DESIGN-externals.md 2.11, *Lists: the design*): the reader's refusals, each
//! with its whole text; the fixture `pfxgroups` (`crates/pdlang-control/testdata/extpath/fixtures/pfxgroups.desc`, shaped as ELSE's
//! `unmerge`) read and loaded; [`ListRule::calls`] of `groups` and `deal` against every call of `unmerge` and `delace`
//! measured under libpd running ELSE's C (`testdata/listsends/calls.txt`), and of `each`, `one`, `widest`, `split`
//! (as ELSE's `slice` cuts a list) and an `@0` suffix by their rules.

use super::*;

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

/// The measured calls of `unmerge` and `delace`.
const CALLS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/listsends/calls.txt");

/// The fixture's text.
fn groups_text() -> String {
    let p = std::path::Path::new(FIXTURES).join("pfxgroups.desc");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

/// The fixture's text with its `listsends` value `v`.
fn with_line(v: &str) -> String {
    let t: String = groups_text()
        .lines()
        .filter(|l| !l.starts_with("listsends"))
        .map(|l| format!("{}\n", l))
        .collect();
    format!("{}listsends          {}\n", t, v)
}

/// A class shaped as ELSE's `delace`: one inlet, a `list` method, two outlets below 3 and one more an integer from 3
/// to 4 and from 4 up (as the descriptor's rows of the fixture), its `listsends` value `v`.
fn deal_text(v: &str) -> String {
    format!(
        "format             13\n\
         class              pfxdeal\n\
         setup              pfxdeal_setup\n\
         library            fixture  pdlang unit tests, no C source\n\
         pd                 0.56-5 f009fd8d  extrt 1\n\
         creation           A_GIMME\n\
         inlets             c\n\
         outlets            c:list1 c:anything\n\
         methods            list\n\
         size               72\n\
         heap_ctor          const 16\n\
         heap_msg           0\n\
         clocks             0\n\
         alloc_in_perform   no\n\
         emits_from_perform no\n\
         variadic           none\n\
         sends              list=0:1,1:1\n\
         letvalues          arg0=<3\n\
         letshapes          arg0=3..<4 in c out c:list1 c:anything c:anything heap 32 sends list=0:1,1:1,2:1 ; \
         arg0=4..<=8 in c out c:list1 c:anything c:anything c:anything heap 32 sends list=0:1,1:1,2:1,3:1\n\
         listsends          {}\n",
        v
    )
}

/// A control class of the inlets `inlets`, the outlets `outlets` and the methods `methods` (each sending one message
/// from outlet 0), and the `listsends` value `v`.
fn class_text(inlets: &str, outlets: &str, methods: &str, v: &str) -> String {
    let sends: Vec<String> = methods
        .split_whitespace()
        .map(|m| format!("{}=0:1", m))
        .collect();
    format!(
        "format             13\n\
         class              pfxlist\n\
         setup              pfxlist_setup\n\
         library            fixture  pdlang unit tests, no C source\n\
         pd                 0.56-5 f009fd8d  extrt 1\n\
         creation           A_GIMME\n\
         inlets             {}\n\
         outlets            {}\n\
         methods            {}\n\
         size               48\n\
         heap_ctor          const 0\n\
         heap_msg           0\n\
         clocks             0\n\
         alloc_in_perform   no\n\
         emits_from_perform no\n\
         variadic           none\n\
         sends              {}\n\
         listsends          {}\n",
        inlets,
        outlets,
        methods,
        sends.join(" "),
        v
    )
}

/// The reader's refusal of `text`, whole.
fn refusal(text: &str) -> String {
    parse_descriptor(text).unwrap_err().into_text()
}

/// The atoms of a box text after its class, as the parser gives them.
fn box_args(text: &str) -> Vec<Arg> {
    text.split_whitespace()
        .skip(1)
        .map(|t| match t.parse::<f64>() {
            Ok(x) => Arg::Num(x),
            Err(_) => Arg::Sym(t.to_string()),
        })
        .collect()
}

/// The messages of `calls` as the fixture writes them for the list `1 .. L`: `o<outlet>=<atom>,...` each, `-` for
/// none; a made atom is `?`.
fn shown(msgs: &[(usize, Vec<ListAtom>)]) -> String {
    let text: Vec<String> = msgs
        .iter()
        .map(|(o, atoms)| {
            let a: Vec<String> = atoms
                .iter()
                .map(|x| match x {
                    ListAtom::In(i) => (i + 1).to_string(),
                    ListAtom::Made => "?".to_string(),
                })
                .collect();
            format!("o{}={}", o, a.join(","))
        })
        .collect();
    if text.is_empty() {
        "-".to_string()
    } else {
        text.join(" ")
    }
}

/// The lengths of the messages of `calls`, by outlet in Pd's order.
fn lengths(msgs: &[(usize, Vec<ListAtom>)]) -> Vec<(usize, usize)> {
    msgs.iter().map(|(o, a)| (*o, a.len())).collect()
}

/// The fixture read: one `groups` entry for `list`, of creation atom 1 and inlet 1, no `@0` suffix.
#[test]
fn the_fixture_reads_its_line() {
    let c = parse_descriptor(&groups_text()).unwrap();
    assert_eq!(
        c.listsends,
        vec![ListRule {
            selector: "list".to_string(),
            kind: ListKind::Groups {
                arg: 1,
                inlet: InletIdx::new(1)
            },
            empty: None,
        }]
    );
    let plain =
        parse_descriptor(&groups_text().replace("listsends          list=groups:1:1\n", ""))
            .unwrap();
    assert_eq!(
        ExtClass {
            listsends: Vec::new(),
            ..c
        },
        plain
    );
}

/// The fixture loads as an `--ext-path` descriptor beside the others, and its class is found by name, with the rule of
/// its `list` method for a box that sends the list it got and none for `float`, which is no method of it.
#[test]
fn the_fixture_loads_from_the_ext_path() {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxgroups"]).expect("the fixture loads");
    let c = ext_class("pfxgroups").expect("the class is registered");
    let args = box_args("pfxgroups 3 1");
    assert_eq!(
        c.list_sends(&args, "list").map(|r| &r.kind),
        Some(&ListKind::Groups {
            arg: 1,
            inlet: InletIdx::new(1)
        })
    );
    assert!(c.list_sends(&args, "float").is_none());
    assert_eq!(
        c.kind().unwrap(),
        ExtKind::Control,
        "the fixture is a control class"
    );
}

/// The line is of format 13: a descriptor of format 12 that holds it is refused by name.
#[test]
fn the_line_is_of_format_13() {
    assert_eq!(
        refusal(&groups_text().replace("format             13", "format             12")),
        "descriptor of `pfxgroups`: key `listsends`: a key of format 13, in a descriptor of format 12"
    );
}

/// `groups` (the fixture, shaped as `unmerge`) and `deal` (shaped as `delace`) give every call of the libpd
/// measurement, atom for atom and in Pd's order: `unmerge` at n 2..4 and the group sizes 0..3 of its creation atom 1,
/// bare, and at 2 and 2.5 written into its inlet 1; `delace` at n 2..4 and bare; each over the lists of 0 to 12 atoms.
#[test]
fn groups_and_deal_give_every_measured_call() {
    let groups = parse_descriptor(&groups_text()).unwrap();
    let deal = parse_descriptor(&deal_text("list=deal")).unwrap();
    let text = std::fs::read_to_string(CALLS).unwrap_or_else(|e| panic!("{}: {}", CALLS, e));
    let (mut rows, mut bad) = (0, Vec::new());
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let cols: Vec<&str> = line.split(" | ").collect();
        let [boxt, writes, l, want] = cols[..] else {
            panic!("{}: a line of four columns: {}", CALLS, line);
        };
        let cls = match boxt.split_whitespace().next() {
            Some("unmerge") => &groups,
            Some("delace") => &deal,
            _ => panic!("{}: a box of another class: {}", CALLS, line),
        };
        let args = box_args(boxt);
        let floats: Vec<(usize, Vec<f32>)> = writes
            .split(',')
            .filter(|w| *w != "-")
            .map(|w| {
                let (i, v) = w.split_once('=').unwrap();
                (i.parse().unwrap(), vec![v.parse().unwrap()])
            })
            .collect();
        let ws: Vec<(usize, &[f32])> = floats.iter().map(|(i, v)| (*i, v.as_slice())).collect();
        let rule = cls
            .list_sends(&args, "list")
            .expect("the box sends the list it got");
        let got = shown(&rule.calls(cls, &args, l.parse().unwrap(), &ws).unwrap());
        if got != want {
            bad.push(format!("{}: got {}", line, got));
        }
        rows += 1;
    }
    assert_eq!(rows, 247, "the measured calls");
    assert!(
        bad.is_empty(),
        "{} calls differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// `each:1,0` (shaped as `sort`): a message of L atoms from outlet 1, then one from outlet 0, for a float and every
/// list; `one:0|1|2` (shaped as `routeall 1 2`): the alternatives, L atoms from each outlet; the empty list sends nothing
/// without an `@0` suffix.
#[test]
fn each_and_one_send_the_lists_length() {
    let sort = parse_descriptor(&class_text(
        "c c:float",
        "c:list1 c:list1",
        "list anything",
        "list=each:1,0",
    ))
    .unwrap();
    let route = parse_descriptor(&class_text(
        "c c:float",
        "c:anything c:anything c:list1",
        "list anything",
        "list=one:0|1|2",
    ))
    .unwrap();
    for l in 1..=12 {
        let r = sort.list_sends(&[], "list").unwrap();
        assert_eq!(
            lengths(&r.calls(&sort, &[], l, &[]).unwrap()),
            vec![(1, l), (0, l)]
        );
        let args = box_args("routeall 1 2");
        let r = route.list_sends(&args, "list").unwrap();
        assert_eq!(
            lengths(&r.calls(&route, &args, l, &[]).unwrap()),
            vec![(0, l), (1, l), (2, l)]
        );
    }
    let r = sort.list_sends(&[], "list").unwrap();
    assert_eq!(r.calls(&sort, &[], 0, &[]).unwrap(), Vec::new());
    // a box of fewer outlets than the entry's picks among its own (the fixture bare: three of `one:0|1|2|3|4`)
    let g = parse_descriptor(&with_line("list=one:0|1|2|3|4")).unwrap();
    let r = g.list_sends(&[], "list").unwrap();
    assert_eq!(
        lengths(&r.calls(&g, &[], 2, &[]).unwrap()),
        vec![(0, 2), (1, 2), (2, 2)]
    );
    let g = parse_descriptor(&with_line("list=one:3|4")).unwrap();
    let r = g.list_sends(&[], "list").unwrap();
    assert_eq!(
        r.calls(&g, &[], 2, &[]),
        Err("an outlet of the entry is past the box's outlets")
    );
}

/// `widest:0` (shaped as `op`): max(L, k) atoms from outlet 0, k the box's float creation atoms (1 for none, `op +`) or
/// the length of the last message into inlet 1, for a float (L 1) and the lists of 1 to 6 atoms.
#[test]
fn widest_sends_the_longer_of_the_list_and_the_right_operand() {
    let op = parse_descriptor(&class_text(
        "c c",
        "c:list1",
        "float list",
        "float=widest:0 list=widest:0",
    ))
    .unwrap();
    for (boxt, k) in [
        ("op +", 1),
        ("op + 10", 1),
        ("op + 10 20", 2),
        ("op + 10 20 30", 3),
    ] {
        let args = box_args(boxt);
        let f = op.list_sends(&args, "float").unwrap();
        assert_eq!(
            lengths(&f.calls(&op, &args, 1, &[]).unwrap()),
            vec![(0, k)],
            "{} given a float",
            boxt
        );
        for l in 1..=6 {
            let r = op.list_sends(&args, "list").unwrap();
            assert_eq!(
                lengths(&r.calls(&op, &args, l, &[]).unwrap()),
                vec![(0, l.max(k))],
                "{} given {} atoms",
                boxt,
                l
            );
            let two: &[f32] = &[1.0, 2.0];
            assert_eq!(
                lengths(&r.calls(&op, &args, l, &[(1, two), (0, &[5.0])]).unwrap()),
                vec![(0, l.max(2))],
                "{} given {} atoms after a list of two into inlet 1",
                boxt,
                l
            );
        }
    }
}

/// The descriptor of ELSE's `slice` as the generator writes it (its `list` method cut at a count).
fn slice_class() -> ExtClass {
    parse_descriptor(&class_text(
        "c c:float",
        "c:list1 c:list1",
        "list",
        "list=split:0:1",
    ))
    .unwrap()
}

/// `split:0:1` reads as the count of creation atom 0 or inlet 1.
#[test]
fn split_reads_its_atom_and_inlet() {
    assert_eq!(
        slice_class().listsends,
        vec![ListRule {
            selector: "list".to_string(),
            kind: ListKind::Split {
                arg: 0,
                inlet: InletIdx::new(1)
            },
            empty: None,
        }]
    );
}

/// `split:0:1` (shaped as `slice`) for the counts 2, -2, 0 (bare) and 5 and the lists of 1 to 6 atoms, as ELSE's
/// `slice_list` sends them: a float out of outlet 0 at a count of 0 or more, else outlet 1; a longer list cut at the
/// count, the part past it out of outlet 1 first; a negative count cuts as many off its end. The float last written
/// into inlet 1 is the count, truncated toward zero, in place of the atom.
#[test]
fn split_cuts_the_list_at_the_count() {
    let c = slice_class();
    let r = c.list_sends(&[], "list").unwrap();
    for (boxt, want) in [
        (
            "slice 2",
            [
                "o0=1",
                "o0=1,2",
                "o1=3 o0=1,2",
                "o1=3,4 o0=1,2",
                "o1=3,4,5 o0=1,2",
                "o1=3,4,5,6 o0=1,2",
            ],
        ),
        (
            "slice -2",
            [
                "o1=1",
                "o1=1,2",
                "o1=2,3 o0=1",
                "o1=3,4 o0=1,2",
                "o1=4,5 o0=1,2,3",
                "o1=5,6 o0=1,2,3,4",
            ],
        ),
        (
            "slice",
            [
                "o0=1",
                "o0=1,2",
                "o0=1,2,3",
                "o0=1,2,3,4",
                "o0=1,2,3,4,5",
                "o0=1,2,3,4,5,6",
            ],
        ),
        (
            "slice 5",
            [
                "o0=1",
                "o0=1,2",
                "o0=1,2,3",
                "o0=1,2,3,4",
                "o0=1,2,3,4,5",
                "o1=6 o0=1,2,3,4,5",
            ],
        ),
    ] {
        let args = box_args(boxt);
        for (l, w) in (1..=6).zip(want) {
            assert_eq!(
                shown(&r.calls(&c, &args, l, &[]).unwrap()),
                w,
                "{} given {} atoms",
                boxt,
                l
            );
        }
    }
    // inlet 1's float, truncated toward zero: -2.5 is -2, 0.75 is 0
    let args = box_args("slice 2");
    assert_eq!(
        shown(&r.calls(&c, &args, 5, &[(1, &[-2.5])]).unwrap()),
        "o1=4,5 o0=1,2,3"
    );
    assert_eq!(
        shown(&r.calls(&c, &args, 5, &[(1, &[0.75])]).unwrap()),
        "o0=1,2,3,4,5"
    );
    assert_eq!(
        shown(&r.calls(&c, &box_args("slice -1.5"), 3, &[]).unwrap()),
        "o1=3 o0=1,2"
    );
    assert_eq!(r.calls(&c, &args, 0, &[]).unwrap(), Vec::new());
    // a box of one outlet has no outlet 1
    let one = ExtClass {
        outlets: vec![Let::Control(Some("list1".to_string()))],
        ..c.clone()
    };
    assert_eq!(
        r.calls(&one, &args, 3, &[]),
        Err("`split` needs a box of two or more outlets")
    );
}

/// An `@0=<o>:<k>` suffix gives the empty list's message, k made atoms from outlet o (`quantizer`'s empty list,
/// `fold`'s last value), and leaves the lists of one or more atoms to the rule.
#[test]
fn an_empty_list_sends_the_suffixs_message() {
    for (v, want) in [("list=each:0@0=0:0", 0), ("list=each:0@0=0:1", 1)] {
        let c = parse_descriptor(&class_text("c c:float", "c:list1", "list", v)).unwrap();
        let r = c.list_sends(&[], "list").unwrap();
        assert_eq!(r.empty, Some((0, want)));
        assert_eq!(
            r.calls(&c, &[], 0, &[]).unwrap(),
            vec![(0, vec![ListAtom::Made; want])]
        );
        assert_eq!(lengths(&r.calls(&c, &[], 3, &[]).unwrap()), vec![(0, 3)]);
    }
}

/// A box that does not send the list it got has no rule: a box whose lets have no `c:list1` outlet.
#[test]
fn a_box_with_no_list1_outlet_has_no_rule() {
    let c = parse_descriptor(&class_text("c", "c:list1", "list", "list=each:0")).unwrap();
    assert!(c.list_sends(&[], "list").is_some());
    let other = ExtClass {
        outlets: vec![Let::Control(Some("float".to_string()))],
        ..c
    };
    assert!(other.list_sends(&[], "list").is_none());
}

/// Each refusal of `calls`: `groups` on a box of one outlet, `deal` on a box with a symbol creation atom
/// (`delace -z 3`), an outlet of the entry past the box's outlets (the bare fixture's three, a row's five).
#[test]
fn calls_refuse_what_the_rule_does_not_give() {
    let one = parse_descriptor(&class_text(
        "c c:float",
        "c:list1",
        "list",
        "list=groups:1:1",
    ))
    .unwrap();
    let r = one.list_sends(&[], "list").unwrap();
    assert_eq!(
        r.calls(&one, &[], 2, &[]),
        Err("`groups` needs a box of two or more outlets")
    );
    let deal = parse_descriptor(&deal_text("list=deal")).unwrap();
    let r = deal.list_sends(&[], "list").unwrap();
    assert_eq!(
        r.calls(&deal, &box_args("delace -z 3"), 2, &[]),
        Err("`deal` does not give the lists of a box with a symbol creation atom")
    );
    let g = parse_descriptor(&with_line("list=each:4")).unwrap();
    let r = g.list_sends(&[], "list").unwrap();
    assert_eq!(
        r.calls(&g, &[], 2, &[]),
        Err("an outlet of the entry is past the box's outlets")
    );
    assert_eq!(
        lengths(&r.calls(&g, &box_args("unmerge 4"), 2, &[]).unwrap()),
        vec![(4, 2)]
    );
}

/// Each refusal of the reader, naming the class, the key and the entry.
#[test]
fn a_bad_listsends_line_is_refused_naming_the_entry() {
    let pre = |class: &str, entry: &str| {
        format!(
            "descriptor of `{}`: key `listsends`: entry `{}`: ",
            class, entry
        )
    };
    let malformed = "not `<selector>=<rule>`, then `@0=<outlet>:<atoms>` or nothing, a rule \
                     `each:<outlet>[,<outlet>...]`, `one:<outlet>|<outlet>...`, `widest:<outlet>`, \
                     `groups:<atom>:<inlet>`, `split:<atom>:<inlet>` or `deal`";
    for (v, entry, why) in [
        ("list", "list", malformed.to_string()),
        ("=each:0", "=each:0", malformed.to_string()),
        ("list=@0=0:0", "list=@0=0:0", malformed.to_string()),
        (
            "list=spread:0",
            "list=spread:0",
            "`spread` is not a rule of the line (`each`, `one`, `widest`, `groups`, `split`, `deal`)"
                .to_string(),
        ),
        (
            "list=each:a",
            "list=each:a",
            "`each:a` is not `each:<outlet>[,<outlet>...]`".to_string(),
        ),
        (
            "list=each:01",
            "list=each:01",
            "`each:01` is not `each:<outlet>[,<outlet>...]`".to_string(),
        ),
        (
            "list=one:0,1",
            "list=one:0,1",
            "`one:0,1` is not `one:<outlet>|<outlet>...`".to_string(),
        ),
        (
            "list=widest:0,1",
            "list=widest:0,1",
            "`widest:0,1` is not `widest:<outlet>`".to_string(),
        ),
        (
            "list=groups:1",
            "list=groups:1",
            "`groups:1` is not `groups:<atom>:<inlet>`".to_string(),
        ),
        (
            "list=split:0",
            "list=split:0",
            "`split:0` is not `split:<atom>:<inlet>`".to_string(),
        ),
        (
            "list=split:0:1:2",
            "list=split:0:1:2",
            "`split:0:1:2` is not `split:<atom>:<inlet>`".to_string(),
        ),
        (
            "list=split:0:0",
            "list=split:0:0",
            "the class has no float inlet 0 (`c:float`) to set the count".to_string(),
        ),
        (
            "list=split:0:2",
            "list=split:0:2",
            "the class has no float inlet 2 (`c:float`) to set the count".to_string(),
        ),
        (
            "list=deal:0",
            "list=deal:0",
            "`deal:0` is not `deal`".to_string(),
        ),
        (
            "bang=each:0",
            "bang=each:0",
            "`bang` is neither `float` nor `list`, the methods a float or a list reaches"
                .to_string(),
        ),
        (
            "float=each:0",
            "float=each:0",
            "the class has no `float` method".to_string(),
        ),
        (
            "list=each:0 list=deal",
            "list=deal",
            "the selector `list` has an entry already".to_string(),
        ),
        (
            "list=each:5",
            "list=each:5",
            "outlet 5 is past the class's outlets (5 at most, at its lines and its rows)"
                .to_string(),
        ),
        (
            "list=deal@0=5:1",
            "list=deal@0=5:1",
            "outlet 5 is past the class's outlets (5 at most, at its lines and its rows)"
                .to_string(),
        ),
        (
            "list=groups:1:0",
            "list=groups:1:0",
            "the class has no float inlet 0 (`c:float`) to set the group size".to_string(),
        ),
        (
            "list=groups:1:2",
            "list=groups:1:2",
            "the class has no float inlet 2 (`c:float`) to set the group size".to_string(),
        ),
        (
            "list=each:0@0=0",
            "list=each:0@0=0",
            "`@0=0` is not `@0=<outlet>:<atoms>`".to_string(),
        ),
        (
            "list=each:0@0=0:65",
            "list=each:0@0=0:65",
            "an empty list's message of 65 atoms is longer than the 64 the outlet hook carries"
                .to_string(),
        ),
    ] {
        assert_eq!(
            refusal(&with_line(v)),
            format!("{}{}", pre("pfxgroups", entry), why),
            "{}",
            v
        );
    }
    for (inlets, outlets, methods, v, why) in [
        (
            "c",
            "c:list1",
            "float",
            "float=each:0",
            "the class has no `list` method, and the line is for a class that sends the list it got",
        ),
        (
            "c",
            "c:float",
            "list",
            "list=each:0",
            "the class has no `c:list1` outlet at its lines or a `letshapes` row, and the line is for a class \
             that sends the list it got",
        ),
        (
            "c",
            "c:list1",
            "list",
            "list=widest:0",
            "the class has no inlet 1 to set the right operand",
        ),
        (
            "c",
            "c:list1",
            "list",
            "list=each:1",
            "outlet 1 is past the class's outlets (1 at most, at its lines and its rows)",
        ),
        (
            "c c:float",
            "c:list1",
            "list",
            "list=split:0:1",
            "outlet 1 is past the class's outlets (1 at most, at its lines and its rows)",
        ),
        (
            "c c",
            "c:list1 c:list1",
            "list",
            "list=split:0:1",
            "the class has no float inlet 1 (`c:float`) to set the count",
        ),
    ] {
        assert_eq!(
            refusal(&class_text(inlets, outlets, methods, v)),
            format!("{}{}", pre("pfxlist", v), why),
            "{}",
            v
        );
    }
}
