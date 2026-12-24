//! Tests of the `letshapes` line (docs/DESIGN-externals.md 2.11): the reader's refusals, each with its whole text, the
//! fixture `pfxshape~` (`crates/pdlang-control/testdata/extpath/fixtures/pfxshape~.desc`, shaped as ELSE's `xfade~`) read and loaded,
//! and the lets [`ExtClass::box_lets`] gives a box at a value of a row, outside every row and at a `letvalues` value,
//! and [`ExtClass::check_shape`] building the fixture's row values with their inlet scalars and heap; then the readers
//! of a control class's lets at a row's value (`router 5`, `selector 6`, `shift 2`, their lines as ELSE's descriptors
//! have them) and `check_shape` building such a value.

use super::*;

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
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

/// A control class beside the fixture: `pfxaccum`'s lines (`crates/pdlang-control/testdata/extpath/fixtures/pfxaccum.desc`, written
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
                s.inlet_scalars.iter().map(|x| x.inlet.index()).collect(),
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
            b.inlet_scalars
                .iter()
                .map(|x| x.inlet.index())
                .collect::<Vec<_>>(),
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

/// A unit's row is built: `check_shape` builds a value of a row of the fixture, a signal class, with the row's ctor
/// inlet scalar and heap, and a value of its ranges; a value in no row keeps the `letvalues` text.
#[test]
fn check_shape_builds_a_units_row_value() {
    let c = parse_descriptor(&fixture()).unwrap();
    assert!(c.check_shape(&num(&[1.0])).is_ok());
    for v in [2.0, 2.5, 3.0, 4.0] {
        assert_eq!(c.check_shape(&num(&[v])), Ok(()), "{}", v);
    }
    // the mix inlet's scalar is the constructor's on inlet 4 at 2, inlet 2 on the lines
    assert!(
        c.ctor_scalar(InletIdx::new(4), &num(&[2.0]))
            && !c.ctor_scalar(InletIdx::new(2), &num(&[2.0]))
    );
    assert!(
        c.ctor_scalar(InletIdx::new(6), &num(&[3.5]))
            && !c.ctor_scalar(InletIdx::new(4), &num(&[3.5]))
    );
    assert!(
        c.ctor_scalar(InletIdx::new(2), &num(&[1.0]))
            && !c.ctor_scalar(InletIdx::new(4), &num(&[1.0]))
    );
    assert_eq!(c.inlet_scalar(InletIdx::new(4), &num(&[2.0])), None);
    assert_eq!(c.heap_ctor_bytes(&num(&[2.0])), Ok(80));
    assert_eq!(c.heap_ctor_bytes(&num(&[3.0])), Ok(128));
    assert_eq!(c.heap_ctor_bytes(&num(&[1.0])), Ok(48));
    assert_eq!(
        c.check_shape(&num(&[5.0])).unwrap_err().into_text(),
        "`pfxshape~ 5` has creation argument 0 of 5: the constructor of `pfxshape~` makes other lets for it than its \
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
        [(OutletIdx::new(1), SendCount::Bounded(1))]
    );
    assert_eq!(b.sends.unwrap()[0].total(), Some(2));
    assert_eq!(c.box_lets(&num(&[1.0])).sends.unwrap()[0].total(), Some(1));
    assert!(c.box_lets(&num(&[1.0])).proxies.is_empty());
}

/// A descriptor of the class `class` with the lines `lines` after the common head and tail of ELSE's control classes.
fn else_control(class: &str, lines: &str) -> String {
    format!(
        "format             12\n\
         class              {class}\n\
         setup              {class}_setup\n\
         library            fixture  pdlang unit tests, no C source\n\
         pd                 0.56-5 f009fd8d  extrt 1\n\
         creation           A_DEFFLOAT A_DEFFLOAT\n\
         {lines}\
         heap_msg           0\n\
         clocks             0\n\
         alloc_in_perform   no\n\
         emits_from_perform no\n\
         variadic           none\n"
    )
    .lines()
    .map(|l| format!("{}\n", l.trim_start()))
    .collect()
}

/// ELSE's `router` (pdlang-else's `descriptors/router.desc`: its lines and its rows at 3 and 5).
fn router() -> ExtClass {
    let out = |n: usize| vec!["c:list1"; n].join(" ");
    let sends = |n: usize| {
        (0..n)
            .map(|k| format!("{}:1", k))
            .collect::<Vec<_>>()
            .join(",")
    };
    parse_descriptor(&else_control(
        "router",
        &format!(
            "inlets             c c:float\n\
             outlets            c:list1 c:list1\n\
             methods            anything\n\
             size               64\n\
             heap_ctor          const 16\n\
             sends              anything=0:1,1:1\n\
             letvalues          arg0=<3\n\
             letshapes          arg0=3..<4 in c c:float out {} heap 32 sends anything={} ; arg0=5..<6 in c c:float \
             out {} heap 48 sends anything={}\n",
            out(3),
            sends(3),
            out(5),
            sends(5)
        ),
    ))
    .unwrap()
}

/// ELSE's `selector` (pdlang-else's `descriptors/selector.desc`: its lines and its row at 6, six proxies, the last
/// the control inlet that sends nothing).
fn selector() -> ExtClass {
    let proxies: Vec<String> = (1..=6)
        .map(|k| format!("{}=_selector_proxy:float,anything", k))
        .collect();
    let sends: Vec<String> = (1..=6)
        .map(|k| {
            let s = if k < 6 { "0:1" } else { "none" };
            format!("{k}:float={s} {k}:anything={s}")
        })
        .collect();
    parse_descriptor(&else_control(
        "selector",
        &format!(
            "inlets             c c c\n\
             outlets            c:list1\n\
             methods            anything\n\
             size               64\n\
             heap_ctor          const 176\n\
             proxy_inlets       1=_selector_proxy:float,anything 2=_selector_proxy:float,anything\n\
             sends              anything=0:1 1:float=0:1 1:anything=0:1 2:float=none 2:anything=none\n\
             letvalues          arg0=<3\n\
             letshapes          arg0=6..<7 in c c c c c c c out c:list1 heap 528 proxies {} sends anything=0:1 {}\n",
            proxies.join(" "),
            sends.join(" ")
        ),
    ))
    .unwrap()
}

/// ELSE's `shift` (pdlang-else's `descriptors/shift.desc`: its lines and its row at 2).
fn shift() -> ExtClass {
    parse_descriptor(&else_control(
        "shift",
        "inlets             c\n\
         outlets            c:float\n\
         methods            bang float rev(f) freeze(f) shift() set(f)\n\
         size               64\n\
         heap_ctor          const 32\n\
         sends              bang=0:1 float=0:1 rev=none freeze=none shift=0:1 set=none\n\
         letvalues          arg0=<2\n\
         letshapes          arg0=2..<3 in c out c:float c:float heap 32 sends bang=0:1,1:1 float=0:1,1:1 rev=none \
         freeze=none shift=0:1,1:1 set=none\n",
    ))
    .unwrap()
}

/// The readers of a box's lets at a row's value read the row: the inlet records the runtime's inlet cap counts, the
/// proxies, the bound on the messages of one call and the heap; at a value of the `letvalues` ranges, and with no
/// atom, the class's.
#[test]
fn the_readers_take_a_rows_lets_at_router_5_and_selector_6() {
    let (r, s) = (router(), selector());
    let none: &[Arg] = &[];
    // router: two inlets (one record), its outlets and sends one per outlet
    assert_eq!(r.inlet_records(&num(&[5.0])), 1);
    assert_eq!(r.box_outlets(&num(&[5.0])).len(), 5);
    assert_eq!(r.messages_per_call(&num(&[5.0])), Some(5));
    assert_eq!(r.messages_per_call(&num(&[2.0])), Some(2));
    assert_eq!(r.messages_per_call(none), Some(2));
    assert!(r.proxy(InletIdx::new(1), &num(&[5.0])).is_none());
    assert_eq!(r.box_heap(&num(&[5.0]), &[], MsgHeap::SR).unwrap(), 48);
    assert_eq!(r.box_heap(&num(&[3.0]), &[], MsgHeap::SR).unwrap(), 32);
    assert_eq!(r.box_heap(&num(&[4.0]), &[], MsgHeap::SR).unwrap(), 16);
    assert_eq!(r.heap_ctor_bytes(&num(&[5.5])).unwrap(), 48);
    // selector: seven inlets, six of them proxies (records), the last the control inlet
    let six = num(&[6.0]);
    assert_eq!(s.inlet_records(&six), 6);
    assert_eq!(s.inlet_records(none), 2);
    for k in 1..=6 {
        let p = s.proxy(InletIdx::new(k), &six).expect("a proxy inlet");
        assert_eq!(p.class, "_selector_proxy");
        let sent = p.sends.as_ref().unwrap();
        assert_eq!(sent[0].total(), Some(u32::from(k < 6)), "inlet {}", k);
    }
    assert!(s.proxy(InletIdx::new(3), none).is_none() && s.proxy(InletIdx::new(7), &six).is_none());
    assert_eq!(s.messages_per_call(&six), Some(1));
    assert_eq!(s.box_heap(&six, &[], MsgHeap::SR).unwrap(), 528);
    assert_eq!(s.box_heap(&num(&[2.0]), &[], MsgHeap::SR).unwrap(), 176);
    // a symbol before or at the entry's atom keeps the class's lets
    let sym = vec![Arg::Sym("x".into())];
    assert_eq!(s.inlet_records(&sym), 2);
}

/// `check_shape` builds a value of a row of a class with no signal let (`shift 2`, `router 5`, `selector 6.5`) and
/// refuses a value in no row with its `letvalues` text (`router 9`, past the grid; `router 4`, a value the fixture's
/// rows leave out).
#[test]
fn check_shape_builds_a_control_rows_value() {
    let (r, s, sh) = (router(), selector(), shift());
    assert_eq!(sh.check_shape(&num(&[2.0])), Ok(()));
    assert_eq!(sh.box_outlets(&num(&[2.0])).len(), 2);
    assert_eq!(r.check_shape(&num(&[5.0])), Ok(()));
    assert_eq!(r.check_shape(&num(&[3.5, 1.0])), Ok(()));
    assert_eq!(s.check_shape(&num(&[6.5])), Ok(()));
    for v in [9.0, 4.0] {
        assert_eq!(
            r.check_shape(&num(&[v])).unwrap_err().into_text(),
            format!(
                "`router {}` has creation argument 0 of {}: the constructor of `router` makes other lets for it than \
                 its `inlets` / `outlets` lines (`in c c:float out c:list1 c:list1`), and its descriptor's \
                 `letvalues` line (`arg0=<3`) lists only values below 3 there, so it is not lowered in libpd / pdlang \
                 mode",
                v, v
            )
        );
    }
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

/// The `letshapes` value of ELSE's `listspread` at its rows 1 and 3 (pdlang-else's `descriptors/listspread.desc`),
/// each row's `outshapes` replaced by `o1` and `o3` (none when empty).
fn listspread_rows(o1: &str, o3: &str) -> String {
    let os = |o: &str| {
        if o.is_empty() {
            String::new()
        } else {
            format!(" outshapes {}", o)
        }
    };
    format!(
        "arg0=1..<2 in c out c:anything heap 80 sends list=0:1{} ; arg0=3..<4 in c out c:anything c:anything \
         c:anything heap 96 sends list=0:1,1:1,2:1{}",
        os(o1),
        os(o3)
    )
}

/// ELSE's `listspread` with the `letshapes` value `rows` and the class's `outshapes` value `line` (no line when empty).
fn listspread_text(rows: &str, line: &str) -> String {
    let mut t = else_control(
        "listspread",
        &format!(
            "inlets             c\n\
             outlets            c:anything c:anything\n\
             methods            list\n\
             size               64\n\
             heap_ctor          const 80\n\
             sends              list=0:1,1:1\n\
             letvalues          arg0=<1,2..<3\n\
             letshapes          {}\n",
            rows
        ),
    )
    .replace("format             12", "format             16")
    .replace("A_DEFFLOAT A_DEFFLOAT", "A_DEFFLOAT");
    if !line.is_empty() {
        t.push_str(&format!("outshapes          {}\n", line));
    }
    t
}

/// A row's `outshapes` are the box's at a value of the row (`listspread 3`: a bang or a float from each of its three
/// outlets; `listspread 1`: its one outlet), the class's line at a `letvalues` value and with no atom.
#[test]
fn a_rows_outshapes_are_the_boxs_at_listspread_1_and_3() {
    let three = "0=float:f1,bang:- 1=float:f1,bang:- 2=bang:-,float:f1";
    let c = parse_descriptor(&listspread_text(
        &listspread_rows("0=bang:-,float:f1", three),
        "0=float:f1,bang:- 1=bang:-,float:f1",
    ))
    .unwrap();
    let shapes = |args: &[Arg]| -> Vec<(usize, Vec<String>)> {
        c.box_lets(args)
            .outshapes
            .iter()
            .map(|(o, ss)| {
                let names = ss
                    .iter()
                    .map(|s| format!("{}:{}", s.sel, s.len()))
                    .collect();
                (*o, names)
            })
            .collect()
    };
    let fb = || vec!["float:1".to_string(), "bang:0".to_string()];
    let bf = || vec!["bang:0".to_string(), "float:1".to_string()];
    assert_eq!(shapes(&num(&[3.0])), vec![(0, fb()), (1, fb()), (2, bf())]);
    assert_eq!(shapes(&num(&[3.5])), shapes(&num(&[3.0])));
    assert_eq!(shapes(&num(&[1.0])), vec![(0, bf())]);
    assert_eq!(shapes(&num(&[2.0])), vec![(0, fb()), (1, bf())]);
    assert_eq!(shapes(&[]), shapes(&num(&[2.0])));
    assert_eq!(c.letshapes[1].outshapes, c.box_lets(&num(&[3.0])).outshapes);
}

/// A row's `outshapes` refusals, each naming the row: entries on a class with no `outshapes` line, none on a class
/// with one, an outlet past the row's, and a shape the grammar does not read.
#[test]
fn a_rows_bad_outshapes_are_refused_naming_the_row() {
    let pre = "descriptor of `listspread`: key `letshapes`: row ";
    let one = "arg0=1..<2 in c out c:anything heap 80 sends list=0:1";
    let line = "0=float:f1,bang:- 1=bang:-,float:f1";
    let ok3 = "0=float:f1 1=float:f1 2=float:f1";
    assert_eq!(
        refusal(&listspread_text(&listspread_rows("0=bang:-", ok3), "")),
        format!(
            "{}`{} outshapes 0=bang:-`: has `outshapes` entries, and the class has no `outshapes` line",
            pre, one
        )
    );
    assert_eq!(
        refusal(&listspread_text(&listspread_rows("", ok3), line)),
        format!(
            "{}`{}`: has no `outshapes` entries, and the class has an `outshapes` line",
            pre, one
        )
    );
    assert_eq!(
        refusal(&listspread_text(&listspread_rows("1=bang:-", ok3), line)),
        format!(
            "{}`{} outshapes 1=bang:-`: `outshapes`: `1=bang:-`: outlet 1 is past the class's 1 outlet(s)",
            pre, one
        )
    );
    assert_eq!(
        refusal(&listspread_text(&listspread_rows("0=bang", ok3), line)),
        format!(
            "{}`{} outshapes 0=bang`: `outshapes`: `0=bang`: an entry is `<outlet>=<selector>:<atoms>[,<selector>:\
             <atoms>...]`, the atoms `-` or runs of `f<n>`, `s<n>`, `n<n>` and `c<name>` joined by `+`",
            pre, one
        )
    );
    // `outshapes` before `sends` is out of the row's order
    let swapped = format!(
        "arg0=1..<2 in c out c:anything heap 80 outshapes 0=bang:- sends list=0:1 ; {}",
        listspread_rows("0=bang:-", ok3)
            .split(" ; ")
            .nth(1)
            .unwrap()
    );
    assert!(
        refusal(&listspread_text(&swapped, line)).contains("not `arg<i>=<range> in <inlet tokens>")
    );
}
