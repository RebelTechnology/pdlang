//! Tests of the `letshapes` line (docs/DESIGN-externals.md 2.11): the reader's refusals, each with its whole text, the
//! fixture `pfxshape~` (`harness/testdata/extpath/fixtures/pfxshape~.desc`, shaped as ELSE's `xfade~`) read and loaded,
//! and the lets [`ExtClass::box_lets`] gives a box at a value of a row, outside every row and at a `letvalues` value.

use super::*;

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../harness/testdata/extpath/fixtures"
);

/// The fixture's text.
fn fixture() -> String {
    let p = std::path::Path::new(FIXTURES).join("pfxshape~.desc");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

/// The fixture's text with its `letshapes` value `v` (no line for `None`).
fn with_shapes(v: Option<&str>) -> String {
    let mut t: String = fixture()
        .lines()
        .filter(|l| !l.starts_with("letshapes"))
        .map(|l| format!("{}\n", l))
        .collect();
    if let Some(v) = v {
        t.push_str(&format!("letshapes          {}\n", v));
    }
    t
}

/// A control class beside the fixture: `pfxaccum`'s lines (`harness/testdata/extpath/fixtures/pfxaccum.desc`, written
/// out here) with a `letvalues` line and the `letshapes` value `v`.
fn control(v: &str) -> String {
    format!(
        "format             12\n\
         class              pfxshapec\n\
         setup              pfxshapec_setup\n\
         library            fixture  pdlang unit tests, no C source\n\
         pd                 0.56-5 f009fd8d  extrt 1\n\
         creation           A_DEFFLOAT\n\
         inlets             c c:ft1 c:ft2\n\
         outlets            c:float\n\
         methods            bang float ft1(f) ft2(f) set(f)\n\
         size               56\n\
         heap_ctor          const 16\n\
         heap_msg           0\n\
         clocks             0\n\
         alloc_in_perform   no\n\
         emits_from_perform no\n\
         variadic           none\n\
         sends              bang=0:1 float=0:1 ft1=none ft2=none set=none\n\
         letvalues          arg0=<2\n\
         letshapes          {}\n",
        v
    )
}

/// The reader's refusal of `text`, whole.
fn refusal(text: &str) -> String {
    parse_descriptor(text).unwrap_err().into_text()
}

fn num(v: &[f64]) -> Vec<Arg> {
    v.iter().map(|x| Arg::Num(*x)).collect()
}

/// The fixture read: three rows, each with its range, lets, heap and inlet scalar; the class's own lines as without the
/// line.
#[test]
fn the_fixture_reads_its_rows() {
    let c = parse_descriptor(&fixture()).unwrap();
    let rows: Vec<(String, usize, usize, u32, Vec<usize>)> = c
        .letshapes
        .iter()
        .map(|s| {
            (
                s.range.text(),
                s.inlets.len(),
                s.outlets.len(),
                s.heap,
                s.inlet_scalars.iter().map(|x| x.inlet).collect(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("2..<3".to_string(), 5, 2, 80, vec![4]),
            ("3..<4".to_string(), 7, 3, 128, vec![6]),
            ("4".to_string(), 9, 4, 160, vec![8]),
        ]
    );
    assert!(c.letshapes.iter().all(|s| s.sends.is_none()
        && s.proxies.is_empty()
        && s.inlets.iter().chain(&s.outlets).all(|l| *l == Let::Signal)
        && s.inlet_scalars.iter().all(|x| x.ctor)));
    let plain =
        parse_descriptor(&with_shapes(None).replace("format             12\n", "")).unwrap();
    assert_eq!(
        ExtClass {
            letshapes: Vec::new(),
            ..c
        },
        plain
    );
}

/// The fixture loads as an `--ext-path` descriptor beside the others, and its class is found by name.
#[test]
fn the_fixture_loads_from_the_ext_path() {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxshape~"]).expect("the fixture loads");
    let c = ext_class("pfxshape~").expect("the class is registered");
    assert_eq!(c.letshapes.len(), 3);
    assert_eq!(c.kind().unwrap(), ExtKind::Unit);
}

/// `box_lets` at a value of a row is the row's (its value as Pd's box holds it, a 32-bit float), and the class's lines
/// at a `letvalues` value, outside every row, with no atom, and with a symbol at or before the entry's atom.
#[test]
fn box_lets_is_the_rows_inside_a_row_and_the_classs_elsewhere() {
    let c = parse_descriptor(&fixture()).unwrap();
    let at = |args: &[Arg]| {
        let b = c.box_lets(args);
        (
            b.inlets.len(),
            b.outlets.len(),
            b.heap,
            b.inlet_scalars.iter().map(|x| x.inlet).collect::<Vec<_>>(),
        )
    };
    for (v, want) in [
        (2.0, (5, 2, Some(80), vec![4])),
        (2.5, (5, 2, Some(80), vec![4])),
        (3.0 - 1e-9, (7, 3, Some(128), vec![6])),
        (3.0, (7, 3, Some(128), vec![6])),
        (3.99, (7, 3, Some(128), vec![6])),
        (4.0, (9, 4, Some(160), vec![8])),
    ] {
        assert_eq!(at(&num(&[v])), want, "{}", v);
        assert_eq!(at(&num(&[v, 7.0])), want, "{} 7", v);
    }
    let lines = (3, 1, None, vec![2]);
    for v in [-100.0, 0.0, 1.0, 1.99, 4.5, 5.0, 8.0, 9.0] {
        assert_eq!(at(&num(&[v])), lines, "{}", v);
    }
    assert_eq!(at(&[]), lines);
    assert_eq!(at(&[Arg::Sym("lin".into()), Arg::Num(3.0)]), lines);
    let b = c.box_lets(&num(&[1.0]));
    assert!(std::ptr::eq(b.inlets, c.inlets.as_slice()));
    assert!(std::ptr::eq(b.outlets, c.outlets.as_slice()));
    assert!(std::ptr::eq(b.inlet_scalars, c.inlet_scalars.as_slice()));
    let b = c.box_lets(&num(&[2.0]));
    assert!(std::ptr::eq(b.inlets, c.letshapes[0].inlets.as_slice()));
    assert_eq!(c.box_outlets(&num(&[3.0])).len(), 3);
    assert_eq!(c.box_outlets(&num(&[1.0])).len(), 1);
}

/// `check_shape` is unchanged: a value of a row is still refused with the `letvalues` text, a value of its ranges builds.
#[test]
fn check_shape_still_refuses_a_rows_value() {
    let c = parse_descriptor(&fixture()).unwrap();
    assert!(c.check_shape(&num(&[1.0])).is_ok());
    assert_eq!(
        c.check_shape(&num(&[2.0])).unwrap_err().into_text(),
        "`pfxshape~ 2` has creation argument 0 of 2: the constructor of `pfxshape~` makes other lets for it than its \
         `inlets` / `outlets` lines (`in s s s out s`), and its descriptor's `letvalues` line (`arg0=<2`) lists only \
         values below 2 there, so it is not lowered in libpd / pdlang mode"
    );
}

/// A control class's rows: the row's `sends` (its proxy methods' too) replace the class's for the box.
#[test]
fn a_control_class_row_has_its_sends_and_proxies() {
    let c = parse_descriptor(&control(
        "arg0=2..<3 in c c out c:float c:list2 heap 32 proxies 1=pfxp:float,set(f) sends bang=0:1,1:1 float=0:1 \
         ft1=none ft2=none set=none 1:float=1:1 1:set=none",
    ))
    .unwrap();
    let b = c.box_lets(&num(&[2.0]));
    assert_eq!(
        b.outlets,
        [
            Let::Control(Some("float".into())),
            Let::Control(Some("list2".into()))
        ]
    );
    assert_eq!(b.proxies.len(), 1);
    assert_eq!(b.proxies[0].class, "pfxp");
    assert_eq!(
        b.proxies[0].sends.as_ref().unwrap()[0].outlets,
        [(1, SendCount::Bounded(1))]
    );
    assert_eq!(b.sends.unwrap()[0].total(), Some(2));
    assert_eq!(c.box_lets(&num(&[1.0])).sends.unwrap()[0].total(), Some(1));
    assert!(c.box_lets(&num(&[1.0])).proxies.is_empty());
}

/// The line is of format 12: a descriptor of format 11 that holds it is refused by name.
#[test]
fn the_line_is_of_format_12() {
    assert_eq!(
        refusal(&fixture().replace("format             12", "format             11")),
        "descriptor of `pfxshape~`: key `letshapes`: a key of format 12, in a descriptor of format 11"
    );
}

/// Each refusal of the reader, naming the class, the key and the row.
#[test]
fn a_bad_letshapes_line_is_refused_naming_the_row() {
    let pre = "descriptor of `pfxshape~`: key `letshapes`: row ";
    let ok = "arg0=2..<3 in s s s s s out s s heap 80";
    let malformed =
        "not `arg<i>=<range> in <inlet tokens> out <outlet tokens> heap <bytes>`, then `scalars`, \
                     `proxies` and `sends` entries";
    for (row, why) in [
        (
            "arg1=2..<3 in s s s s s out s s heap 80",
            "its atom is creation argument 1, and the `letvalues` entry's is 0".to_string(),
        ),
        (
            "arg0=3..<2 in s out s heap 80",
            "`3..<2` is not a value or a non-empty range (`<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b`, `a<..<=b`) of \
             finite numbers"
                .to_string(),
        ),
        (
            "arg0=8..<9 in s out s heap 80",
            "the range `8..<9` reaches above 8, the last value the generator measures".to_string(),
        ),
        (
            "arg0=1..<3 in s out s heap 80",
            "the range `1..<3` meets the `letvalues` entry's ranges (`arg0=<2`), whose lets are the lines'".to_string(),
        ),
        (
            "arg0=<2 in s out s heap 80",
            "the range `<2` meets the `letvalues` entry's ranges (`arg0=<2`), whose lets are the lines'".to_string(),
        ),
        ("arg0=2..<3 s s out s heap 80", malformed.to_string()),
        ("arg0 in s out s heap 80", malformed.to_string()),
        ("argx=2..<3 in s out s heap 80", malformed.to_string()),
        ("arg0=2..<3 in s s heap 80", malformed.to_string()),
        ("arg0=2..<3 in s out s heap 80 heap 80", malformed.to_string()),
        ("arg0=2..<3 in s out s scalars 0=ctor heap 80", malformed.to_string()),
        (
            "arg0=2..<3 in s x out s heap 80",
            "malformed let `x` (expected `s`, `c` or `c:<selector>`)".to_string(),
        ),
        (
            "arg0=2..<3 in s out s c:list heap 80",
            "malformed list outlet `c:list` (expected `c:list<N>`, N the atoms of every list it sends, 1 to 64)"
                .to_string(),
        ),
        (
            "arg0=2..<3 in c out c:float heap 80",
            "its lets make a control class, and the `inlets` / `outlets` lines (`in s s s out s`) a signal one"
                .to_string(),
        ),
        ("arg0=2..<3 in s s s s s out s s", "has no `heap`".to_string()),
        (
            "arg0=2..<3 in s out s heap x",
            "`heap x`: `x` is not a non-negative integer".to_string(),
        ),
        (
            "arg0=2..<3 in s s s s s out s s heap 80 scalars 7=ctor",
            "`scalars`: `7=ctor`: inlet 7 is past the 5 inlets of the row".to_string(),
        ),
        (
            "arg0=2..<3 in s c s out s heap 80 scalars 1=ctor",
            "`scalars`: `1=ctor`: inlet 1 is not a signal inlet".to_string(),
        ),
        (
            "arg0=2..<3 in s s s s s out s s heap 80 proxies 9=p:float",
            "`proxies`: `9=p:float`: inlet 9 is past the 5 inlets of the row".to_string(),
        ),
        (
            "arg0=2..<3 in s s s s s out s s heap 80 proxies 1=p:float",
            "`proxies`: `1=p:float`: inlet 1 is not a `c` inlet (one that forwards every message)".to_string(),
        ),
        (
            "arg0=2..<3 in s s s s s out s s heap 80 sends signal=none dsp=none",
            "has `sends` entries, and the class has no `sends` line".to_string(),
        ),
    ] {
        assert_eq!(
            refusal(&with_shapes(Some(row))),
            format!("{}`{}`: {}", pre, row, why),
            "{}",
            row
        );
    }
    // a row after the first is checked against the one before it
    for (second, why) in [
        (
            "arg0=2..<4 in s out s heap 80",
            "the range `2..<4` is not above the row before it (`2..<3`)",
        ),
        (
            "arg0=2.5 in s out s heap 80",
            "the range `2.5` is not above the row before it (`2..<3`)",
        ),
    ] {
        assert_eq!(
            refusal(&with_shapes(Some(&format!("{} ; {}", ok, second)))),
            format!("{}`{}`: {}", pre, second, why)
        );
    }
    // the class's other lines
    let lines = |from: &str, to: &str| with_shapes(Some(ok)).replace(from, to);
    for (text, why) in [
        (
            lines("letvalues          arg0=<2\n", ""),
            "the class has no `letvalues` line",
        ),
        (
            lines("arg0=<2\n", "arg0=<2 arg1=<3\n"),
            "the class's `letvalues` line (`arg0=<2 arg1=<3`) has more than one entry, and a row per atom does not \
             give the heap of their values together",
        ),
        (
            lines("variadic           none", "variadic           table [-] in s s s out s ; [1 2] in s out s"),
            "the class has a `variadic table`, which gives its outlets already",
        ),
        (
            format!("{}words              peaks=c:float\n", with_shapes(Some(ok))),
            "the class has a `words` line, which gives its outlets already",
        ),
        (
            lines("setup              pfxshape_tilde_setup", "setup              fiddle_tilde_setup")
                .replace("library            fixture", "library            pd-extra"),
            "the class has a rule of its own over its creation atoms, which gives its outlets already",
        ),
    ] {
        assert_eq!(refusal(&text), format!("{}`{}`: {}", pre, ok, why), "{}", why);
    }
}

/// The `sends` refusals, on a control class: a selector that is no method or proxy method, an outlet past the row's,
/// an inlet that is no proxy of the row, a method with no entry, and a row with no `sends` on a class with the line.
#[test]
fn a_rows_bad_sends_are_refused_naming_the_row() {
    let pre = "descriptor of `pfxshapec`: key `letshapes`: row ";
    let head = "arg0=2..<3 in c c out c:float c:float heap 32";
    let all = "float=0:1 ft1=none ft2=none set=none";
    for (sends, why) in [
        (
            format!("nope=0:1 bang=0:1 {}", all),
            "`sends`: `nope=0:1`: `nope` is not one of the methods of the class",
        ),
        (
            format!("bang=2:1 {}", all),
            "`sends`: `bang=2:1`: outlet 2 is past the 2 outlets of the row",
        ),
        (
            format!("bang=0:1 {} 1:float=0:1", all),
            "`sends`: `1:float=0:1`: inlet 1 is not a proxy inlet",
        ),
        (all.to_string(), "`sends`: method `bang` has no entry"),
    ] {
        let row = format!("{} sends {}", head, sends);
        assert_eq!(
            refusal(&control(&row)),
            format!("{}`{}`: {}", pre, row, why)
        );
    }
    let row = format!(
        "{} proxies 1=pfxp:float sends bang=0:1 {} 1:nope=0:1",
        head, all
    );
    assert_eq!(
        refusal(&control(&row)),
        format!(
            "{}`{}`: `sends`: inlet 1: `nope=0:1`: `nope` is not one of the methods of the class",
            pre, row
        )
    );
    assert_eq!(
        refusal(&control(head)),
        format!(
            "{}`{}`: has no `sends` entries, and the class has a `sends` line",
            pre, head
        )
    );
}
