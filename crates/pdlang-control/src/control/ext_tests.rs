//! Tests of the external class table: the built-in descriptors, the validator's refusals, the size rules and the
//! creation-argument check. A class of another shape is a fixture descriptor
//! (`crates/pdlang-control/testdata/extpath/fixtures/pfx*.desc`), loaded like a `--ext-path` one: the registry is the
//! process's, and no other test uses the `pfx` names.

use super::*;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

/// The fixture descriptors' directory.
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

/// The text of the descriptor of `class`: a built-in one, or a fixture.
fn text_of(class: &str) -> String {
    if let Some(i) = table().iter().position(|c| c.name == class) {
        return DESCRIPTORS[i].to_string();
    }
    let p = std::path::Path::new(FIXTURES).join(format!("{}.desc", class));
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

/// The class `name`: a built-in one, or the fixture loaded from [`FIXTURES`] (a name with neither is `None`).
fn fx(name: &str) -> Option<&'static ExtClass> {
    if table().iter().all(|c| c.name != name) {
        ExtClass::load_ext_path(&[FIXTURES.to_string()], &[name]).expect("the fixture loads");
    }
    super::ext_class(name)
}

/// The class `name` ([`fx`]), which must exist.
fn class(name: &str) -> &'static ExtClass {
    fx(name).unwrap_or_else(|| panic!("no descriptor of `{}`", name))
}

/// `text` with the line of `key` replaced by `new_line` (removed when `new_line` is empty).
fn with_line(text: &str, key: &str, new_line: &str) -> String {
    let mut out = String::new();
    for l in text.lines() {
        if l.split_whitespace().next() == Some(key) {
            if !new_line.is_empty() {
                out.push_str(new_line);
                out.push('\n');
            }
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

fn refused(class: &str, key: &str, new_line: &str) -> String {
    parse_descriptor(&with_line(&text_of(class), key, new_line))
        .expect_err("a tampered descriptor must be refused")
        .into_text()
}

fn num(n: f64) -> Arg {
    Arg::Num(n)
}

fn sym(s: &str) -> Arg {
    Arg::Sym(s.to_string())
}

fn shape(name: &str) -> (Vec<Let>, Vec<Let>) {
    let c = class(name);
    (c.inlets.clone(), c.outlets.clone())
}

#[test]
fn the_eight_built_in_descriptors_parse() {
    let names: Vec<&str> = table().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["bob~", "bonk~", "choice", "fiddle~", "loop~", "lrshift~", "pique", "sigmund~"]
    );
    // the built-in ones come first among the names, in table order
    assert_eq!(&ext_class_names()[..8], &names[..]);
    assert_eq!(DESCRIPTORS.len(), 8);
    for t in DESCRIPTORS {
        let c = parse_descriptor(t).unwrap();
        assert!(fx(&c.name).is_some());
        assert!(c.size > 0 && !c.setup.is_empty() && !c.library.is_empty());
        assert!(c.kind().is_ok(), "{}", c.name);
    }
    assert!(fx("osc~").is_none());
}

/// A `tables method <selector> atoms <k>...` line (format 14, the generator's measure of `pique` on its probe tables)
/// gives the message's atoms that name the tables, at which a constant symbol is admitted, so the method is not refused;
/// `sigmund~`'s line has none, and its method stays refused. The form is refused below format 14, without a position,
/// and with positions out of order.
#[test]
fn a_tables_method_line_gives_the_atoms_that_name_its_tables() {
    let pique = "format             14\nclass              pique\nsetup              pique_setup\n\
        library            pd-extra f009fd8d  extra/pique/pique.c  sha256 61aea88d80a0c89b9351810efc407fd293dce91e821880148b09870f61762718  licence BSD-3\n\
        pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c\n\
        outlets            c:list5\nmethods            list errthresh(f)\nsize               88\n\
        heap_ctor          const 1600\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
        emits_from_perform no\nvariadic           none\nsends              list=0:unbounded errthresh=none\n\
        heap_args          arg0 upto 10 heap const 192\ntables             method list atoms 1 2\n";
    let c = parse_descriptor(pique).unwrap();
    assert_eq!(c.table_method.as_deref(), Some("list"));
    assert_eq!(c.table_atoms, vec![1, 2]);
    // the names are the message's constants: the method is no longer refused, and its table atoms admit a symbol
    assert_eq!(
        c.message_refusal("list", &[Some(64.0), None, None, Some(10.0)], &[]),
        None
    );
    assert_eq!(c.symbol_atoms("list"), vec![1, 2]);
    assert!(c.symbol_atoms("errthresh").is_empty());
    assert_eq!(c.message_refusal("errthresh", &[Some(0.5)], &[]), None);
    // the built-in descriptor is the generator's, the same line
    let built = ext_class("pique").expect("built in");
    assert_eq!(
        (built.table_method.as_deref(), &built.table_atoms),
        (Some("list"), &vec![1, 2])
    );
    let sigmund = ext_class("sigmund~").unwrap();
    assert!(sigmund.table_atoms.is_empty() && sigmund.symbol_atoms("list").is_empty());
    assert!(sigmund
        .message_refusal("list", &[], &[])
        .is_some_and(|e| e.contains("table named at run time")));
    for (fmt, line) in [
        ("13", "method list atoms 1 2"),
        ("14", "method list atoms"),
        ("14", "method list atoms 2 1"),
        ("14", "method list atoms 1 x"),
        ("14", "method list 1 2"),
    ] {
        let text = pique
            .replace(
                "format             14",
                &format!("format             {}", fmt),
            )
            .replace("method list atoms 1 2", line);
        let e = parse_descriptor(&text).unwrap_err().into_text();
        assert!(e.contains("key `tables`"), "{} {}: {}", fmt, line, e);
    }
}

/// `sigmund~`'s descriptor (format 10): its analysis size is twice its `-npts` (2048 points at the default 1024), measured
/// for 128 to 16384 points, and its constructor heap the flag's `ilog2` rule over the same range; `list` reads a table
/// named at run time and `npts` sets the size at run time, so both messages are refused by name; the creation words
/// choose its outlets, `-t` and `spectrum` refused by name, `peaks` and `tracks` (list outlets) with the lets refusal.
#[test]
fn sigmunds_descriptor_gives_its_fft_size_heap_and_words() {
    let c = ext_class("sigmund~").unwrap();
    assert_eq!(c.table_method.as_deref(), Some("list"));
    assert_eq!(c.fft_points(&[sym("pitch"), sym("env")]), Ok(2048));
    assert_eq!(
        c.fft_points(&[sym("-npts"), num(4096.0), sym("pitch")]),
        Ok(8192)
    );
    assert_eq!(c.fft_points(&[sym("-npts"), num(128.0)]), Ok(2048));
    for bad in [num(100.0), num(32768.0), sym("x")] {
        let e = c
            .fft_points(&[sym("-npts"), bad.clone()])
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("measured for 128 to 16384 only"),
            "{:?}: {}",
            bad,
            e
        );
    }
    assert!(c.fft_points(&[sym("-npts")]).is_err());
    assert_eq!(c.ctor_heap(&[sym("pitch")], 48000), Ok(12368));
    assert_eq!(c.ctor_heap(&[sym("-npts"), num(2048.0)], 48000), Ok(17232));
    assert!(c.ctor_heap(&[sym("-npts"), num(65536.0)], 48000).is_err());
    assert!(c
        .message_refusal("list", &[], &[])
        .unwrap()
        .contains("table named at run time"));
    assert!(c
        .message_refusal("npts", &[Some(512.0)], &[])
        .unwrap()
        .contains("analysis size at run time"));
    for ok in ["hop", "print", "minpower"] {
        assert_eq!(c.message_refusal(ok, &[], &[]), None, "{}", ok);
    }
    assert_eq!(c.words_refusal(&[sym("pitch"), sym("env")]), None);
    assert_eq!(
        c.words_refusal(&[sym("-npts"), num(2048.0), sym("pitch"), sym("env")]),
        None
    );
    // one word gives one outlet, three words three: each lowered with its own outlets
    assert_eq!(c.words_refusal(&[sym("pitch")]), None);
    assert_eq!(
        c.words_refusal(&[sym("pitch"), sym("env"), sym("note")]),
        None
    );
    for w in ["-t", "spectrum"] {
        let e = c.words_refusal(&[sym("pitch"), sym(w)]).expect(w);
        assert!(
            e.contains(&format!("creation word `{}`", w)) && e.contains("refuses"),
            "{}",
            e
        );
    }
    // a list word, whose list length the `words` line does not give, keeps the lets refusal, with other words too
    for args in [
        vec![sym("peaks")],
        vec![sym("tracks")],
        vec![sym("pitch"), sym("peaks")],
    ] {
        let e = c.words_refusal(&args).expect("a list word");
        assert!(
            e.contains("its creation words give `sigmund~` other outlets than its `outlets` line"),
            "{}",
            e
        );
    }
}

/// `sigmund~`'s outlets are its creation words', one per word in order (two float outlets with none); each word past
/// two grows its outlet array by one heap unit past the descriptor's heap, measured with two (its `heap_shape` term).
#[test]
fn sigmunds_outlets_and_heap_follow_its_words() {
    let c = ext_class("sigmund~").unwrap();
    assert_eq!(
        c.heap_shape,
        [ShapeTerm {
            count: ShapeCount::Words,
            mul: 16,
            add: -32
        }]
    );
    let f = || Let::Control(Some("float".to_string()));
    assert_eq!(*c.box_outlets(&[]), [f(), f()]);
    assert_eq!(*c.box_outlets(&[sym("pitch")]), [f()]);
    assert_eq!(
        *c.box_outlets(&[
            sym("-npts"),
            num(2048.0),
            sym("pitch"),
            sym("env"),
            sym("note")
        ]),
        [f(), f(), f()]
    );
    // a refused word: the box is never built, and its outlets are the line's
    assert_eq!(*c.box_outlets(&[sym("pitch"), sym("peaks")]), c.outlets[..]);
    assert_eq!(c.ctor_heap(&[sym("pitch")], 48000), Ok(12368));
    assert_eq!(c.ctor_heap(&[sym("env"), sym("pitch")], 48000), Ok(12368));
    assert_eq!(
        c.ctor_heap(&[sym("pitch"), sym("env"), sym("note")], 48000),
        Ok(12368 + 16)
    );
    assert_eq!(
        c.ctor_heap(
            &[
                sym("-npts"),
                num(2048.0),
                sym("pitch"),
                sym("env"),
                sym("note"),
                sym("quality")
            ],
            48000
        ),
        Ok(17232 + 32)
    );
}

/// `fiddle~`'s descriptor: its analysis size is its first creation atom (1024 points without one), measured for 128 to
/// 8192 points; Pd posts an error and uses 1024 for any other, so a size outside the range or a symbol is refused.
/// `[fiddle]` is its alias.
#[test]
fn fiddles_descriptor_gives_its_fft_size_and_alias() {
    let c = ext_class("fiddle~").unwrap();
    assert!(std::ptr::eq(ext_class("fiddle").unwrap(), c));
    assert!(ext_class_names().contains(&"fiddle"));
    assert_eq!(c.fft_points(&[]), Ok(1024));
    assert_eq!(c.fft_points(&[num(2048.0)]), Ok(2048));
    assert_eq!(c.fft_points(&[num(128.0), num(1.0)]), Ok(128));
    assert_eq!(c.fft_points(&[num(8192.0)]), Ok(8192));
    for bad in [num(100.0), num(127.0), num(8193.0), num(16384.0), sym("x")] {
        let e = c
            .fft_points(std::slice::from_ref(&bad))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("measured for 128 to 8192 only") && e.contains("creation argument 0"),
            "{:?}: {}",
            bad,
            e
        );
    }
}

/// An `npoints` message is lowered when it is a constant within the measured range that sizes a transform no larger
/// than the box's own; a larger one, one outside the range and one set at run time are refused. Other methods are not.
#[test]
fn fiddles_npoints_message_is_held_to_the_boxs_size() {
    let c = ext_class("fiddle~").unwrap();
    assert_eq!(c.message_refusal("npoints", &[Some(512.0)], &[]), None);
    assert_eq!(c.message_refusal("npoints", &[Some(1024.0)], &[]), None);
    assert_eq!(
        c.message_refusal("npoints", &[Some(2048.0)], &[num(2048.0)]),
        None
    );
    let e = c
        .message_refusal("npoints", &[Some(2048.0)], &[])
        .expect("past the box's size");
    assert!(
        e.contains("`npoints 2048`") && e.contains("past the box's own 1024"),
        "{}",
        e
    );
    for atoms in [vec![Some(100.0)], vec![Some(16384.0)], vec![None], vec![]] {
        assert!(
            c.message_refusal("npoints", &atoms, &[num(8192.0)])
                .is_some(),
            "{:?}",
            atoms
        );
    }
    for ok in [
        "auto",
        "amp-range",
        "reattack",
        "vibrato",
        "npartial",
        "print",
    ] {
        assert_eq!(c.message_refusal(ok, &[Some(1.0)], &[]), None, "{}", ok);
    }
}

/// `fiddle~`'s creation atoms choose its outlets (`sigfiddle_doinit`): the descriptor's four (note, attack, one pitch
/// list, envelope) at the default creation, one pitch list per pitch asked for (clipped to 3; one when it analyses
/// peaks and none was asked) and a peaks list when the fourth atom is past 0. Every shape is built; a peaks buffer past
/// one heap unit adds to the box's heap.
#[test]
fn fiddles_outlets_and_heap_follow_its_creation_atoms() {
    let c = ext_class("fiddle~").unwrap();
    let l = |s: &str| Let::Control(Some(s.to_string()));
    let (note, attack, pitch, env, peaks) =
        (l("float"), l("bang"), l("list2"), l("float"), l("list3"));
    let shapes = [
        (vec![], vec![&note, &attack, &pitch, &env]),
        (
            vec![num(1024.0), num(1.0)],
            vec![&note, &attack, &pitch, &env],
        ),
        (
            vec![num(1024.0), num(2.0)],
            vec![&note, &attack, &pitch, &pitch, &env],
        ),
        (
            vec![num(1024.0), num(5.0)],
            vec![&note, &attack, &pitch, &pitch, &pitch, &env],
        ),
        (
            vec![num(1024.0), num(0.0), num(20.0), num(0.0)],
            vec![&note, &attack, &pitch, &env],
        ),
        (
            vec![num(1024.0), num(1.0), num(20.0), num(3.0)],
            vec![&note, &attack, &pitch, &env, &peaks],
        ),
        (
            vec![num(2048.0), num(0.0), num(0.0), num(3.0)],
            vec![&note, &attack, &env, &peaks],
        ),
    ];
    for (args, want) in &shapes {
        assert!(c.check_shape(args).is_ok(), "{:?}", args);
        let got = c.box_outlets(args);
        assert_eq!(got.iter().collect::<Vec<_>>(), *want, "{:?}", args);
    }
    assert_eq!(*c.box_outlets(&[]), c.outlets[..]);
    // the descriptor's `heap_shape` term: 8 bytes a peak out less 8, an upper bound on the 16-byte units the peaks
    // buffer takes past the one of `getbytes(0)` (exact at odd counts); clipped to 100 peaks, truncated
    assert_eq!(
        c.heap_shape,
        [ShapeTerm {
            count: ShapeCount::Arg {
                arg: 3,
                lo: 0,
                hi: 100
            },
            mul: 8,
            add: -8
        }]
    );
    let h = |a: [f64; 4]| c.ctor_heap(&a.map(num), 48000);
    assert_eq!(h([1024.0, 1.0, 20.0, 0.0]), Ok(10336));
    assert_eq!(h([1024.0, 1.0, 20.0, 1.0]), Ok(10336));
    assert_eq!(h([1024.0, 1.0, 20.0, 2.0]), Ok(10336 + 8));
    assert_eq!(h([1024.0, 1.0, 20.0, 3.0]), Ok(10352));
    assert_eq!(h([1024.0, 1.0, 20.0, 3.9]), Ok(10352));
    assert_eq!(h([1024.0, 1.0, 20.0, -3.0]), Ok(10336));
    assert_eq!(h([2048.0, 1.0, 20.0, 3.0]), Ok(20576 + 16));
    assert_eq!(h([1024.0, 1.0, 20.0, 500.0]), Ok(10336 + 792));
    assert_eq!(c.ctor_heap(&[num(1024.0), num(1.0)], 48000), Ok(10336));
}

/// The atoms of a creation text as a box holds them: numbers floats, other words symbols; `-` alone no atom.
fn atoms_of(text: &str) -> Vec<Arg> {
    text.split_whitespace()
        .filter(|_| text != "-")
        .map(|t| t.parse().map_or_else(|_| sym(t), num))
        .collect()
}

/// `bonk~`'s creation atoms choose its signal inlets, its raw lists and its heap ([`bonk_shape`]): at every shape of
/// the generator's table (`ext_descgen.py --shapes`) the rule gives the lets and the bytes the class's C makes, the
/// descriptor's own at the default one. The runtime's tables count the box's lets.
#[test]
fn bonks_creation_atoms_give_the_lets_and_heap_its_c_makes() {
    let c = ext_class("bonk~").unwrap();
    let table = include_str!("../../../../crates/pdlang-control/testdata/extbonk/shapes.tsv");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    assert!(rows.len() >= 14);
    let lets = |tokens: &str, outlet: bool| -> Vec<Let> {
        tokens
            .split(' ')
            .map(|t| parse_let(t, outlet, false).unwrap())
            .collect()
    };
    for row in &rows {
        let [atoms, inlets, outlets, heap] = row[..] else {
            panic!("a row of four fields: {:?}", row)
        };
        let args = atoms_of(atoms);
        assert_eq!(c.symbol_args_refusal(&args), None, "{}", atoms);
        assert!(c.check_shape(&args).is_ok(), "{}", atoms);
        assert_eq!(c.box_lets(&args).inlets, lets(inlets, false), "{}", atoms);
        assert_eq!(*c.box_outlets(&args), lets(outlets, true)[..], "{}", atoms);
        let heap: u64 = heap.parse().unwrap();
        assert_eq!(c.ctor_heap(&args, 48000), Ok(heap), "{}", atoms);
    }
    assert_eq!(rows[0][0], "-");
    assert_eq!(*c.box_outlets(&[]), c.outlets[..]);
    assert_eq!(c.box_lets(&[]).inlets, &c.inlets[..]);
    assert_eq!(c.ctor_heap(&[], 48000), Ok(22464));
    let two = atoms_of("-nsigs 2");
    let n = ExtClass::extrt_counts_with_heap(&[(c, &two)], 33120, ExtrtTarget::Native).unwrap();
    assert_eq!((n.lets, n.sig), (3, 2));
}

/// A kernel of a filter bank is counted a point long when exact arithmetic leaves it within 1e-5 of that point: a build
/// of the class with `-ffast-math` makes such a kernel. The first kernel at 256 points and a minimum bandwidth of 3.84
/// is `256 * 0.75 / 1.92`, 100 points, and a slightly wider band gives 99.
#[test]
fn bonks_kernels_are_counted_to_the_next_point_at_a_boundary() {
    let first = |minbandwidth: f64| {
        let mut b = BonkArgs::read(&[]).unwrap();
        b.minbandwidth = minbandwidth;
        b.kernel_points()[0]
    };
    assert_eq!(first(3.84), 100);
    assert_eq!(first(3.84 * (1.0 + 1e-6)), 100);
    assert_eq!(first(3.84 * (1.0 + 1e-4)), 99);
}

/// The creation atoms `bonk~` is not built with, each refused by name: a flag it lacks, a flag or a float out of place,
/// a flag with no float, and the values its constructor checks and then uses as given.
#[test]
fn bonks_other_creation_atoms_are_refused_by_name() {
    let c = ext_class("bonk~").unwrap();
    for (bad, what) in [
        (
            "-npts 512 -foo 3 -nsigs 2",
            "has the flag `-foo` at creation argument 2, where `bonk~` takes only `-npts` / `-hop` / ",
        ),
        ("-hop 64 5", "has the float 5 at creation argument 2, where"),
        (
            "-hop",
            "has the flag `-hop` with no float after it at creation argument 0,",
        ),
        (
            "-npts 512 -nsigs",
            "has the flag `-nsigs` with no float after it at creation argument 2,",
        ),
        (
            "-npts -nsigs 2",
            "has the flag `-npts` with no float after it at creation argument 0,",
        ),
        ("-npts 63.9", "asks for an analysis of 63 points (`-npts`)"),
        ("-npts 0", "asks for an analysis of 0 points (`-npts`)"),
        ("-nfilters 65", "asks for 65 filters (`-nfilters`)"),
        ("-nfilters 0.9", "asks for 0 filters (`-nfilters`)"),
        ("-hop -8", "asks for a hop of -8 samples"),
        ("-8 2", "asks for a hop of -8 samples"),
    ] {
        let e = c.symbol_args_refusal(&atoms_of(bad)).expect("refused");
        assert!(
            e.starts_with(&format!("`bonk~ {}` {}", bad, what))
                && e.ends_with("so it is not lowered in libpd / pdlang mode"),
            "{}: {}",
            bad,
            e
        );
    }
    // the last of a repeated flag wins, and the old form reads no atom past its second
    for ok in ["-npts 0 -npts 64", "128 2 -foo", "128 foo", "-hop 0"] {
        assert_eq!(c.symbol_args_refusal(&atoms_of(ok)), None, "{}", ok);
    }
    // a class with no rule, and one whose rule refuses nothing, keep their creation atoms
    for other in ["sigmund~", "fiddle~"] {
        let o = ext_class(other).unwrap();
        assert_eq!(o.creation_shape_refusal(&atoms_of("-foo 512")), None);
    }
    let boxes = |name: &str, atoms: &str| {
        let p = desugared(
            name,
            &format!(
                "{}#X obj 10 10 osc~ 440;\n#X obj 10 40 bonk~ {};\n#X obj 10 70 print h;\n\
                 #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 2 2 0;\n",
                H, atoms
            ),
            &[],
        );
        super::super::ext_q::ext_boxes(&p)
            .map(|b| b.len())
            .map_err(|e| e.into_text())
    };
    assert_eq!(boxes("bonk_nsigs2", "-nsigs 2"), Ok(1));
    let e = boxes("bonk_foo", "-nsigs 2 -foo 1").unwrap_err();
    assert!(
        e.contains("`bonk~ -nsigs 2 -foo 1` has the flag `-foo`"),
        "{}",
        e
    );
}

/// `bonk~`'s `read` and `write` reach a file, and its `learn` with any count but a constant 0 grows its heap at every
/// hit: each is refused by name. `learn 0` (or `learn` alone, which Pd passes as 0), `forget` and the threshold
/// methods are lowered.
#[test]
fn bonks_file_and_learn_messages_are_refused_by_name() {
    let c = ext_class("bonk~").unwrap();
    for sel in ["read", "write"] {
        let e = c.undefined_arg_refusal("bonk~", sel).expect("refused");
        assert_eq!(
            e,
            format!(
                "`bonk~`: a `read` / `write` message reads or writes a file, and a compiled patch has no file \
                 system (a `{}` message)",
                sel
            )
        );
        assert!(c.message_refusal(sel, &[], &[]).is_some(), "{}", sel);
    }
    assert_eq!(c.undefined_arg_refusal("bonk~", "learn"), None);
    assert_eq!(c.message_refusal("learn", &[Some(0.0)], &[]), None);
    assert_eq!(c.message_refusal("learn", &[], &[]), None);
    let e = c
        .message_refusal("learn", &[Some(1.0)], &[])
        .expect("refused");
    assert_eq!(
        e,
        "`bonk~`: a `learn` message grows `bonk~`'s heap at every hit, so only a constant `learn 0` is built (a \
         `learn 1` message)"
    );
    let e = c.message_refusal("learn", &[None], &[]).expect("refused");
    assert!(
        e.contains("grows `bonk~`'s heap at every hit")
            && e.contains("only the running patch knows"),
        "{}",
        e
    );
    for ok in [
        "forget",
        "thresh",
        "mask",
        "debounce",
        "minvel",
        "print",
        "debug",
        "spew",
        "attack-frames",
    ] {
        assert_eq!(c.message_refusal(ok, &[Some(1.0)], &[]), None, "{}", ok);
        assert_eq!(c.undefined_arg_refusal("bonk~", ok), None, "{}", ok);
    }
    // the same selectors into another class are not refused
    let f = ext_class("fiddle~").unwrap();
    assert_eq!(f.message_refusal("learn", &[Some(1.0)], &[]), None);
    assert_eq!(f.undefined_arg_refusal("fiddle~", "read"), None);
}

/// A box's outlets count in the runtime's tables as its creation atoms give them: `fiddle~ 1024 2` takes five outlet
/// records and `fiddle~ 1024 3 20 3` seven, the default box four.
#[test]
fn extrt_counts_take_a_boxs_own_outlets() {
    let c = ext_class("fiddle~").unwrap();
    let lets = |args: &[Arg]| {
        ExtClass::extrt_counts_with_heap(&[(c, args)], 0, ExtClass::EXTRT_NATIVE)
            .unwrap()
            .lets
    };
    assert_eq!(lets(&[]), 4);
    assert_eq!(lets(&[num(1024.0), num(2.0)]), 5);
    assert_eq!(lets(&[num(1024.0), num(3.0), num(20.0), num(3.0)]), 7);
}

/// `fiddle~` is refused for thumbv7em only: its analysis keeps its spectra on the stack.
#[test]
fn fiddle_is_refused_for_thumbv7em() {
    let c = ext_class("fiddle~").unwrap();
    assert_eq!(c.target_refusal(ExtrtTarget::Native, &[]), None);
    assert_eq!(c.target_refusal(ExtrtTarget::Wasm32, &[]), None);
    let e = c
        .target_refusal(ExtrtTarget::Thumbv7em, &[])
        .expect("refused");
    assert!(e.contains("thumbv7em") && e.contains("stack"), "{}", e);
    for other in table().iter().filter(|o| o.name != "fiddle~") {
        assert_eq!(
            other.target_refusal(ExtrtTarget::Thumbv7em, &[]),
            None,
            "{}",
            other.name
        );
    }
}

/// `sigmund~` is refused for thumbv7em from an analysis of 4096 points, after Pd's rounding of `-npts` down to a
/// power of two; smaller boxes and the other targets build.
#[test]
fn sigmund_from_4096_points_is_refused_for_thumbv7em() {
    let c = ext_class("sigmund~").unwrap();
    let npts = |n: f64| vec![Arg::Sym("-npts".into()), num(n)];
    for target in [ExtrtTarget::Native, ExtrtTarget::Wasm32] {
        for n in [2048.0, 4096.0, 16384.0] {
            assert_eq!(c.target_refusal(target, &npts(n)), None, "{}", n);
        }
    }
    assert_eq!(c.target_refusal(ExtrtTarget::Thumbv7em, &[]), None);
    for n in [128.0, 2048.0, 3000.0, 4095.0] {
        assert_eq!(
            c.target_refusal(ExtrtTarget::Thumbv7em, &npts(n)),
            None,
            "{}",
            n
        );
    }
    for (n, points, bytes) in [
        (4096.0, 4096, 98336),
        (5000.0, 4096, 98336),
        (16384.0, 16384, 393248),
    ] {
        let e = c
            .target_refusal(ExtrtTarget::Thumbv7em, &npts(n))
            .expect("refused");
        assert_eq!(
            e,
            format!(
                "`sigmund~ -npts {}`: an analysis of {} points takes a buffer of {} bytes on the stack \
                 (`sigmund_getrawpeaks`), more than a Cortex-M device's stack holds (up to 2048 points fit), so it \
                 is not lowered for thumbv7em",
                n, points, bytes
            )
        );
    }
    // a size outside the measured range is left to the `fft_points` refusal
    assert_eq!(
        c.target_refusal(ExtrtTarget::Thumbv7em, &npts(32768.0)),
        None
    );
}

/// A format-9 reader of `sigmund~`'s descriptor refuses each format-10 line by name: `tables method`, the `flags`
/// entry's `ilog2` rule, `fft_points` and `words`.
#[test]
fn sigmunds_format_10_lines_are_refused_at_format_9() {
    let text = DESCRIPTORS
        .iter()
        .find(|t| {
            t.lines()
                .any(|l| l.split_whitespace().eq(["class", "sigmund~"]))
        })
        .expect("sigmund~'s descriptor");
    assert!(parse_descriptor(text).is_ok());
    let nine: String = text
        .lines()
        .filter(|l| l.split_whitespace().next() != Some("heap_shape"))
        .map(|l| {
            if l.split_whitespace().eq(["format", "11"]) {
                "format 9\n".to_string()
            } else {
                format!("{}\n", l)
            }
        })
        .collect();
    assert_ne!(nine, *text);
    let without = |keys: &[&str]| {
        nine.lines()
            .filter(|l| !keys.iter().any(|k| l.split_whitespace().next() == Some(*k)))
            .map(|l| format!("{}\n", l))
            .collect::<String>()
    };
    let e = parse_descriptor(&nine).unwrap_err().into_text();
    assert!(e.contains("format 10"), "{}", e);
    let tables = parse_descriptor(&without(&["fft_points", "words", "flags"]))
        .unwrap_err()
        .into_text();
    assert!(
        tables.contains("`method list`") || tables.contains("(format 10) `method <selector>`"),
        "{}",
        tables
    );
    let flags = parse_descriptor(&without(&["fft_points", "words", "tables"]))
        .unwrap_err()
        .into_text();
    assert!(
        flags.contains("an `ilog2` rule is of format 10"),
        "{}",
        flags
    );
    for key in ["fft_points", "words"] {
        let others: Vec<&str> = ["fft_points", "words", "tables", "flags"]
            .into_iter()
            .filter(|k| *k != key)
            .collect();
        let e = parse_descriptor(&without(&others)).unwrap_err().into_text();
        assert!(
            e.contains(&format!("key `{}`: a key of format 10", key)),
            "{}",
            e
        );
    }
}

/// The text of a core descriptor with its `heap_shape` line's value replaced by `shape` (dropped when `None`) and its
/// `format` line by `format`.
fn with_heap_shape(class: &str, shape: Option<&str>, format: u32) -> String {
    let text = DESCRIPTORS
        .iter()
        .find(|t| t.lines().any(|l| l.split_whitespace().eq(["class", class])))
        .expect("a core descriptor");
    let mut out = String::new();
    for l in text.lines() {
        match l.split_whitespace().next() {
            Some("format") => out += &format!("format {}\n", format),
            Some("heap_shape") => {
                if let Some(s) = shape {
                    out += &format!("heap_shape {}\n", s)
                }
            }
            _ => out += &format!("{}\n", l),
        }
    }
    out
}

/// The `heap_shape` line is of format 11: a descriptor of format 10 that holds it is refused by name, and the same
/// descriptor without it reads (the terms gone: the default shape's heap).
#[test]
fn heap_shape_is_a_key_of_format_11() {
    for class in ["fiddle~", "sigmund~"] {
        let e = parse_descriptor(&with_heap_shape(class, Some("words heap const 16"), 10))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `heap_shape`: a key of format 11, in a descriptor of format 10"),
            "{}",
            e
        );
        let ten = parse_descriptor(&with_heap_shape(class, None, 10)).unwrap();
        assert!(ten.heap_shape.is_empty());
    }
}

/// The parser reads each form of a `heap_shape` term and refuses, naming the class, the key and the entry, a malformed
/// one, a negative slope, an empty clip, terms out of order or listed twice, a `words` term with no `words` line and an
/// `arg` term on an atom that is not one of the constructor's float arguments.
#[test]
fn heap_shape_terms_are_read_and_checked() {
    let read = |class: &str, v: &str| parse_descriptor(&with_heap_shape(class, Some(v), 11));
    let c = read(
        "sigmund~",
        "arg0 clip -2 5 heap const 32 ; arg2 clip 0 9 heap arg2 * 4 ; words heap words * 16 + -32",
    )
    .unwrap();
    assert_eq!(
        c.heap_shape,
        [
            ShapeTerm {
                count: ShapeCount::Arg {
                    arg: 0,
                    lo: -2,
                    hi: 5
                },
                mul: 0,
                add: 32
            },
            ShapeTerm {
                count: ShapeCount::Arg {
                    arg: 2,
                    lo: 0,
                    hi: 9
                },
                mul: 4,
                add: 0
            },
            ShapeTerm {
                count: ShapeCount::Words,
                mul: 16,
                add: -32
            },
        ]
    );
    // the clamp at 0, the clip, a symbol's count of 0, and a refused word's not counted
    let f = read("fiddle~", "arg1 clip 0 3 heap arg1 * 100 + -150").unwrap();
    let base = f.ctor_heap(&[], 48000).unwrap();
    assert_eq!(f.ctor_heap(&[num(1024.0), num(1.0)], 48000), Ok(base));
    assert_eq!(f.ctor_heap(&[num(1024.0), num(2.0)], 48000), Ok(base + 50));
    assert_eq!(f.ctor_heap(&[num(1024.0), num(7.5)], 48000), Ok(base + 150));
    let s = ext_class("sigmund~").unwrap();
    let words = |w: &[&str]| s.ctor_heap(&w.iter().map(|x| sym(x)).collect::<Vec<_>>(), 48000);
    assert_eq!(words(&["pitch", "env", "peaks"]), words(&["pitch", "env"]));
    // a word a flag reads as its value counts too: an upper bound
    assert_eq!(words(&["pitch", "env", "-hop", "env"]), Ok(12368 + 16));
    for (class, v, why) in [
        (
            "fiddle~",
            "arg3 heap arg3 * 8",
            "malformed entry `arg3 heap arg3 * 8`",
        ),
        (
            "fiddle~",
            "arg3 clip 0 100 heap arg2 * 8",
            "malformed entry",
        ),
        (
            "fiddle~",
            "arg3 clip 0 100 heap words * 8",
            "malformed entry",
        ),
        ("fiddle~", "argx clip 0 100 heap const 8", "malformed entry"),
        (
            "fiddle~",
            "arg3 clip 0 1.5 heap const 8",
            "`1.5` is not an integer",
        ),
        (
            "fiddle~",
            "arg3 clip 5 4 heap const 8",
            "the clip's lower bound is above its upper one",
        ),
        (
            "fiddle~",
            "arg3 clip 0 100 heap arg3 * -8",
            "takes less heap as its count grows",
        ),
        (
            "fiddle~",
            "arg3 clip 0 9 heap const 8 ; arg1 clip 0 9 heap const 8",
            "ascend by atom",
        ),
        (
            "fiddle~",
            "arg3 clip 0 9 heap const 8 ; arg3 clip 0 9 heap const 8",
            "ascend by atom",
        ),
        (
            "sigmund~",
            "words heap const 8 ; arg0 clip 0 9 heap const 8",
            "ascend by atom",
        ),
        (
            "fiddle~",
            "words heap words * 16",
            "a `words` term needs a `words` line",
        ),
        (
            "fiddle~",
            "arg4 clip 0 9 heap const 8",
            "creation argument 4 is not one of the constructor's float",
        ),
    ] {
        let e = read(class, v).unwrap_err().into_text();
        assert!(
            e.starts_with(&format!("descriptor of `{}`: key `heap_shape`: ", class))
                && e.contains(why),
            "{}: {}",
            v,
            e
        );
    }
}

#[test]
fn the_fixture_descriptors_parse_and_are_classes_the_lowering_builds() {
    let dir = std::path::Path::new(FIXTURES);
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("desc") {
            continue;
        }
        let stem = p.file_stem().unwrap().to_str().unwrap().to_string();
        let c = parse_descriptor(&std::fs::read_to_string(&p).unwrap())
            .unwrap_or_else(|e| panic!("{}: {}", p.display(), e));
        assert_eq!(c.name, stem);
        assert!(stem.starts_with("pfx"), "{}", stem);
        assert!(c.kind().is_ok(), "{}", stem);
        n += 1;
    }
    assert!(n >= 18, "{} fixtures", n);
}

#[test]
fn a_gimme_constructor_takes_any_atoms_and_none_are_dropped() {
    let c = class("pfxwrap~");
    assert_eq!(c.creation, vec![CreationType::Gimme]);
    assert_eq!(c.check_creation(&[]), Ok(0));
    assert_eq!(c.check_creation(&[num(5.0)]), Ok(0));
    assert_eq!(c.check_creation(&[num(5.0), sym("x"), num(0.0)]), Ok(0));
    assert_eq!(c.heap_ctor_bytes(&[num(5.0)]), Ok(0));
    // a class without creation arguments drops every one
    assert_eq!(class("pfxdelta~").check_creation(&[num(5.0)]), Ok(1));
    assert_eq!(
        class("pfxdelta~").check_creation(&[num(1.0), num(2.0)]),
        Ok(2)
    );
    // A_GIMME stands alone
    assert_eq!(
        refused("pfxwrap~", "creation", "creation           A_GIMME A_FLOAT"),
        "descriptor of `pfxwrap~`: key `creation`: A_GIMME takes the whole argument list, so no other type may be \
         listed with it"
    );
}

#[test]
fn a_class_of_one_signal_inlet_two_signal_outlets_and_an_optional_float() {
    let s = Let::Signal;
    assert_eq!(shape("pfxzerox~"), (vec![s.clone()], vec![s.clone(), s]));
    let c = class("pfxzerox~");
    assert_eq!(c.setup, "pfxzerox_tilde_setup");
    assert_eq!(c.creation, vec![CreationType::DefFloat]);
    assert_eq!(c.methods, vec!["signal", "dsp", "set"]);
    assert_eq!((c.clocks, c.emits_from_perform), (0, false));
    assert_eq!(c.heap_ctor, SizeRule::Const(0));
    // the volume is a field, not an inlet's scalar
    assert!(c.inlet_scalars.is_empty());
    assert_eq!(c.check_creation(&[]), Ok(0));
    assert_eq!(c.check_creation(&[num(0.5)]), Ok(0));
    assert_eq!(c.check_creation(&[num(0.5), num(2.0)]), Ok(1));
}

#[test]
fn the_let_shapes_come_from_the_descriptors() {
    let s = Let::Signal;
    let f = Let::Control(Some("float".to_string()));
    assert_eq!(shape("pfxavg~"), (vec![s.clone()], vec![f.clone()]));
    assert_eq!(
        shape("bob~"),
        (vec![s.clone(), s.clone(), s.clone()], vec![s.clone()])
    );
    assert_eq!(shape("choice"), (vec![Let::Control(None)], vec![f.clone()]));
    assert_eq!(shape("lrshift~"), (vec![s.clone()], vec![s.clone()]));
    assert_eq!(
        shape("loop~"),
        (vec![s.clone(), s.clone()], vec![s.clone(), s.clone()])
    );
    assert_eq!(
        shape("pfxpeakamp~"),
        (
            vec![s.clone(), Let::Control(Some("ft1".to_string()))],
            vec![f]
        )
    );
}

#[test]
fn the_other_fields_come_from_the_descriptors() {
    let p = fx("pfxpeakamp~").unwrap();
    assert_eq!(p.setup, "pfxpeakamp_tilde_setup");
    assert_eq!(p.creation, vec![CreationType::DefFloat]);
    assert_eq!(p.methods, vec!["bang", "signal", "dsp", "ft1"]);
    assert_eq!((p.size, p.heap_msg, p.clocks), (88, 0, 1));
    assert!(!p.emits_from_perform);
    let c = fx("choice").unwrap();
    assert_eq!(c.heap_ctor, SizeRule::Const(16));
    assert_eq!(c.heap_msg, 16384);
    assert_eq!(c.methods, vec!["list", "add", "clear", "print"]);
    assert!(fx("pfxavg~").unwrap().creation.is_empty());
}

#[test]
fn a_missing_repeated_or_unknown_key_is_refused_by_name() {
    assert_eq!(
        refused("pfxavg~", "clocks", ""),
        "descriptor of `pfxavg~`: key `clocks`: missing"
    );
    let rep = format!("{}size 64\n", text_of("pfxavg~"));
    assert_eq!(
        parse_descriptor(&rep).unwrap_err().text(),
        "descriptor of `pfxavg~`: key `size`: repeated"
    );
    let unk = format!("{}frobnicate 1\n", text_of("pfxavg~"));
    assert_eq!(
        parse_descriptor(&unk).unwrap_err().text(),
        "descriptor of `pfxavg~`: key `frobnicate`: unknown key"
    );
    assert_eq!(
        refused("pfxavg~", "size", "size"),
        "descriptor of `pfxavg~`: key `size`: has no value"
    );
    assert_eq!(
        parse_descriptor("size 4\n").unwrap_err().text(),
        "descriptor of `(unnamed)`: key `class`: missing"
    );
}

/// An `inlets` line with no value is a class with no inlet of its own (`CLASS_NOINLET`, ELSE's `closebang`), with no
/// inlet record; an `outlets` line with no value is still refused.
#[test]
fn an_empty_inlets_line_reads_as_a_class_with_no_inlet() {
    for line in ["inlets", "inlets             "] {
        let c = parse_descriptor(&with_line(&text_of("pfxacos"), "inlets", line))
            .unwrap_or_else(|e| panic!("{:?}: {}", line, e.text()));
        assert!(c.inlets.is_empty(), "{:?}", c.inlets);
        assert_eq!(c.inlet_records(&[]), 0);
        assert_eq!(c.outlets.len(), 1);
        assert_eq!(c.methods, vec!["bang", "float"]);
    }
    assert_eq!(
        refused("pfxacos", "outlets", "outlets"),
        "descriptor of `pfxacos`: key `outlets`: has no value"
    );
}

#[test]
fn a_format_line_anywhere_reads_as_the_descriptor_without_it() {
    let plain = parse_descriptor(&text_of("pfxavg~")).expect("pfxavg~ parses");
    let last = format!("{}format 1\n", text_of("pfxavg~"));
    assert_eq!(parse_descriptor(&last).as_ref(), Ok(&plain));
    let first = format!("format   1\n{}", text_of("pfxavg~"));
    assert_eq!(parse_descriptor(&first).as_ref(), Ok(&plain));
    let twice = format!("{}format 1\nformat 1\n", text_of("pfxavg~"));
    assert_eq!(
        parse_descriptor(&twice).unwrap_err().text(),
        "descriptor of `pfxavg~`: key `format`: repeated"
    );
}

#[test]
fn a_format_value_that_is_not_a_positive_integer_is_refused() {
    for bad in ["0", "00", "x", "-1", "1.0", "+1", "1 2", "0x1"] {
        let text = format!("{}format {}\n", text_of("pfxavg~"), bad);
        assert_eq!(
            parse_descriptor(&text).unwrap_err().text(),
            format!(
                "descriptor of `pfxavg~`: key `format`: `{}` is not a positive integer",
                bad
            )
        );
    }
    let empty = format!("{}format\n", text_of("pfxavg~"));
    assert_eq!(
        parse_descriptor(&empty).unwrap_err().text(),
        "descriptor of `pfxavg~`: key `format`: has no value"
    );
}

/// A newer format is refused by its number even when it comes last and the descriptor also holds a key this compiler
/// does not know: the key may be one that format added.
#[test]
fn a_newer_format_is_refused_before_any_key_check() {
    for (v, shown) in [
        ("25", "25"),
        ("0025", "0025"),
        ("99999999999999999999", "99999999999999999999"),
    ] {
        let text = format!("frobnicate 1\n{}format {}\n", text_of("pfxavg~"), v);
        assert_eq!(
            parse_descriptor(&text).unwrap_err().text(),
            format!(
                "descriptor of `pfxavg~`: key `format`: format {} is newer than this pdlang reads (24): a newer pdlang \
                 reads it",
                shown
            )
        );
    }
}

/// A key a later format added is refused in a descriptor that declares an earlier format, pinned on a table of its
/// own (today's `flags` key is pinned in `a_flags_line_reads_heap_refused_and_pair_entries_and_needs_format_2`).
#[test]
fn a_key_of_a_later_format_than_the_descriptor_declares_is_refused() {
    let keys = [("format", 1), ("class", 1), ("later", 2)];
    let vals = [("class", "x"), ("later", "1")];
    assert_eq!(
        check_keys(&vals, 1, &keys),
        Err((
            "later",
            "a key of format 2, in a descriptor of format 1".to_string()
        ))
    );
    assert_eq!(check_keys(&vals, 2, &keys), Ok(()));
    assert!(KEYS
        .iter()
        .all(|(_, since)| (1..=FORMAT_MAX).contains(since)));
}

#[test]
fn a_malformed_let_token_is_refused() {
    for bad in ["x", "c:", "s:float", "c:a:b", "S"] {
        let e = refused("pfxavg~", "inlets", &format!("inlets             {}", bad));
        assert_eq!(
            e,
            format!(
                "descriptor of `pfxavg~`: key `inlets`: malformed let `{}` (expected `s`, `c` or `c:<selector>`)",
                bad
            )
        );
    }
    // An outlet is `s` or `c:<type>`: a bare `c` has no type to give.
    assert_eq!(
        refused("pfxavg~", "outlets", "outlets            c"),
        "descriptor of `pfxavg~`: key `outlets`: malformed let `c` (expected `s`, or `c:<type>`)"
    );
    assert!(parse_descriptor(&with_line(
        &text_of("pfxpeakamp~"),
        "inlets",
        "inlets             s c:ft1 c"
    ))
    .is_ok());
}

/// The reader's bound on a list outlet is the externals runtime's outlet hook buffer: the two constants are the same number.
#[test]
fn the_list_outlet_bound_is_the_runtimes_outlet_hook_buffer() {
    let c = include_str!("../../../../externals/extrt/extrt.c");
    assert!(
        c.contains(&format!(
            "#define PDLANG_EXT_OUTLET_MAX {}\n",
            LIST_OUTLET_MAX
        )),
        "the runtime's PDLANG_EXT_OUTLET_MAX is not {}",
        LIST_OUTLET_MAX
    );
    assert_eq!(LIST_OUTLET_MAX, 64);
}

#[test]
fn a_list_outlet_carries_its_length_one_to_sixty_four() {
    let with_outlet = |tok: &str| {
        parse_descriptor(&with_line(
            &text_of("pfxline"),
            "outlets",
            &format!("outlets            {}", tok),
        ))
    };
    // the fixture's: a list of two floats
    let c = fx("pfxline").unwrap();
    assert_eq!(c.outlets[0].list_len(), Some(2));
    assert_eq!(Let::Control(Some("float".to_string())).list_len(), None);
    assert_eq!(Let::Control(None).list_len(), None);
    assert_eq!(Let::Signal.list_len(), None);
    // both ends of the range parse
    assert_eq!(
        with_outlet("c:list2").unwrap().outlets[0].list_len(),
        Some(2)
    );
    assert_eq!(
        with_outlet("c:list64").unwrap().outlets[0].list_len(),
        Some(64)
    );
    // a list of one is a length too (`pfxscale`'s outlet: what a float or a bang in sends)
    assert_eq!(
        with_outlet("c:list1").unwrap().outlets[0].list_len(),
        Some(1)
    );
    let s = fx("pfxscale").unwrap();
    assert_eq!(s.outlets[0].list_len(), Some(1));
    // a length past the runtime's outlet hook buffer (64), no length, a zero or non-decimal one are refused
    for bad in [
        "c:list65", "c:list0", "c:list", "c:list02", "c:list01", "c:list+2", "c:list2x", "c:listx",
        "c:list-2",
    ] {
        assert_eq!(
            with_outlet(bad).unwrap_err().text(),
            format!(
                "descriptor of `pfxline`: key `outlets`: malformed list outlet `{}` (expected `c:list<N>`, N the atoms of \
                 every list it sends, 1 to 64)",
                bad
            )
        );
    }
    // an inlet token is no outlet type: `c:list` there is a forwarded selector
    assert!(parse_descriptor(&with_line(
        &text_of("pfxline"),
        "inlets",
        "inlets             c c:list"
    ))
    .is_ok());
}

#[test]
fn an_unsupported_alloc_in_perform_variadic_or_pd_line_is_refused() {
    assert_eq!(
        refused("pfxavg~", "alloc_in_perform", "alloc_in_perform   yes"),
        "descriptor of `pfxavg~`: key `alloc_in_perform`: `yes`: an external that allocates in `perform` is not supported"
    );
    assert_eq!(
        refused("pfxavg~", "alloc_in_perform", "alloc_in_perform   maybe"),
        "descriptor of `pfxavg~`: key `alloc_in_perform`: `maybe` is neither `yes` nor `no`"
    );
    assert_eq!(
        refused(
            "pfxavg~",
            "variadic",
            "variadic           outlets = arg0 + 1"
        ),
        "descriptor of `pfxavg~`: key `variadic`: `outlets = arg0 + 1`: only `none` and a `table` of the measured lets are \
         supported"
    );
    assert_eq!(
        refused("pfxavg~", "pd", "pd                 0.56-5 f009fd8d  extrt 2"),
        "descriptor of `pfxavg~`: key `pd`: `0.56-5 f009fd8d extrt 2` is not `0.56-5 f009fd8d extrt 1`: the externals runtime in this \
         compiler is another one"
    );
    assert!(refused(
        "pfxavg~",
        "pd",
        "pd                 0.57-0 f009fd8d  extrt 1"
    )
    .contains("key `pd`"));
}

#[test]
fn the_other_malformed_values_are_refused() {
    assert_eq!(
        refused("pfxavg~", "size", "size               -1"),
        "descriptor of `pfxavg~`: key `size`: `-1` is not a non-negative integer"
    );
    assert_eq!(
        refused("pfxavg~", "size", "size               0"),
        "descriptor of `pfxavg~`: key `size`: is 0"
    );
    assert_eq!(
        refused("pfxavg~", "creation", "creation           A_POINTER"),
        "descriptor of `pfxavg~`: key `creation`: `A_POINTER` is not A_FLOAT, A_DEFFLOAT, A_SYMBOL, A_DEFSYM or A_GIMME"
    );
    assert_eq!(
        refused("pfxavg~", "methods", "methods            bang dsp(!"),
        "descriptor of `pfxavg~`: key `methods`: malformed method `dsp(!`"
    );
    assert_eq!(
        refused("pfxavg~", "heap_ctor", "heap_ctor          arg0 + 4"),
        "descriptor of `pfxavg~`: key `heap_ctor`: `arg0 + 4` is not a size rule (`const N`, `arg<i> * c`, `arg<i> * c + d`, `count * c` or `count * c + d`)"
    );
    assert_eq!(
        refused("pfxavg~", "heap_ctor", "heap_ctor          argx * 4"),
        "descriptor of `pfxavg~`: key `heap_ctor`: `argx` is not an argument reference `arg<i>`"
    );
    assert_eq!(
        refused("pfxavg~", "emits_from_perform", "emits_from_perform 1"),
        "descriptor of `pfxavg~`: key `emits_from_perform`: `1` is neither `yes` nor `no`"
    );
}

#[test]
fn the_size_rule_forms() {
    assert_eq!(SizeRule::parse("const 16").unwrap(), SizeRule::Const(16));
    assert_eq!(
        SizeRule::parse("arg0 * 4").unwrap(),
        SizeRule::Affine {
            arg: 0,
            mul: 4,
            add: 0
        }
    );
    assert_eq!(
        SizeRule::parse("arg1 * 8 + 16").unwrap(),
        SizeRule::Affine {
            arg: 1,
            mul: 8,
            add: 16
        }
    );
    assert_eq!(SizeRule::Const(16).eval(&[]), Ok(16));
    assert_eq!(SizeRule::Const(16).eval(&[sym("x")]), Ok(16));
    let r = SizeRule::parse("arg0 * 4").unwrap();
    assert_eq!(r.eval(&[num(10.0)]), Ok(40));
    assert_eq!(r.eval(&[num(0.0)]), Ok(0));
    let r = SizeRule::parse("arg1 * 8 + 16").unwrap();
    assert_eq!(r.eval(&[num(1.0), num(3.0)]), Ok(40));
    assert_eq!(r.eval(&[sym("a"), num(3.0), num(9.0)]), Ok(40));
    // the number of creation atoms, whatever their types
    let r = SizeRule::parse("count * 16").unwrap();
    assert_eq!(r, SizeRule::Count { mul: 16, add: 0 });
    assert_eq!(r.eval(&[]), Ok(0));
    assert_eq!(r.eval(&[num(5.0), sym("x")]), Ok(32));
    let r = SizeRule::parse("count * 16 + 8").unwrap();
    assert_eq!(r, SizeRule::Count { mul: 16, add: 8 });
    assert_eq!(r.eval(&[num(1.0)]), Ok(24));
}

#[test]
fn the_size_rule_refuses_a_bad_argument_or_size() {
    let r = SizeRule::parse("arg0 * 4 + 8").unwrap();
    assert_eq!(
        r.eval(&[]).map_err(Diag::into_text),
        Err("creation argument 0 is missing".to_string())
    );
    assert_eq!(
        r.eval(&[sym("x")]).map_err(Diag::into_text),
        Err("creation argument 0 (`x`) is a symbol, not a number".to_string())
    );
    assert_eq!(
        r.eval(&[num(-3.0)]).map_err(Diag::into_text),
        Err("creation argument 0 (-3) is negative".to_string())
    );
    assert_eq!(
        r.eval(&[num(f64::NAN)]).map_err(Diag::into_text),
        Err("creation argument 0 (NaN) is not finite".to_string())
    );
    assert!(r.eval(&[num(1e12)]).unwrap_err().text().contains("outside"));
    assert!(SizeRule::Affine {
        arg: 0,
        mul: 1,
        add: -10
    }
    .eval(&[num(2.0)])
    .unwrap_err()
    .text()
    .contains("outside"));
    // The class-level wrapper names the class and the box.
    let mut c = fx("choice").unwrap().clone();
    c.heap_ctor = r;
    assert_eq!(
        c.heap_ctor_bytes(&[sym("x")]).unwrap_err().text(),
        "`choice`: the heap rule `heap_ctor` cannot be evaluated for `choice x`: creation argument 0 (`x`) is a symbol, \
         not a number"
    );
    assert_eq!(c.heap_ctor_bytes(&[num(2.0)]), Ok(16));
}

#[test]
fn the_creation_check_follows_pds_marshalling() {
    let pk = fx("pfxpeakamp~").unwrap();
    assert_eq!(pk.check_creation(&[]), Ok(0));
    assert_eq!(pk.check_creation(&[num(10.0)]), Ok(0));
    assert_eq!(
        pk.check_creation(&[sym("foo")]).unwrap_err().text(),
        "bad arguments for object `pfxpeakamp~ foo`: argument 0 (`foo`) is a symbol, A_DEFFLOAT takes a float; the \
         creation types are (A_DEFFLOAT)"
    );
    // `pd_typedmess` never looks at an argument past the last type: Pd creates the box and drops it.
    assert_eq!(pk.check_creation(&[num(1.0), num(2.0)]), Ok(1));
    assert_eq!(pk.check_creation(&[num(1.0), sym("x"), num(2.0)]), Ok(2));
    // `choice`'s argument is A_DEFFLOAT: none is accepted (0).
    let ch = fx("choice").unwrap();
    assert_eq!(ch.check_creation(&[]), Ok(0));
    assert!(ch.check_creation(&[sym("a")]).is_err());
    // A class with no creation type takes any argument and ignores it.
    assert_eq!(
        fx("pfxavg~").unwrap().check_creation(&[sym("a"), num(1.0)]),
        Ok(2)
    );
}

#[test]
fn required_and_symbol_creation_types() {
    let mut c = fx("pfxpeakamp~").unwrap().clone();
    c.creation = vec![CreationType::Float, CreationType::Symbol];
    assert_eq!(
        c.check_creation(&[]).unwrap_err().text(),
        "bad arguments for object `pfxpeakamp~`: argument 0 is missing, A_FLOAT is required; the creation types are \
         (A_FLOAT A_SYMBOL)"
    );
    assert_eq!(
        c.check_creation(&[num(1.0)]).unwrap_err().text(),
        "bad arguments for object `pfxpeakamp~ 1`: argument 1 is missing, A_SYMBOL is required; the creation types are \
         (A_FLOAT A_SYMBOL)"
    );
    assert_eq!(c.check_creation(&[num(1.0), sym("a")]), Ok(0));
    // An unfilled `$` argument reaches a symbol type as the float 0; any other float does not.
    assert_eq!(c.check_creation(&[num(1.0), num(0.0)]), Ok(0));
    assert_eq!(
        c.check_creation(&[num(1.0), num(2.5)]).unwrap_err().text(),
        "bad arguments for object `pfxpeakamp~ 1 2.5`: argument 1 (`2.5`) is a float, A_SYMBOL takes a symbol; the \
         creation types are (A_FLOAT A_SYMBOL)"
    );
    c.creation = vec![CreationType::DefSym];
    assert_eq!(c.check_creation(&[]), Ok(0));
}

#[test]
fn let_kinds_are_the_letters_the_runtime_compares_an_instance_against() {
    let kinds = |n: &str| {
        let c = fx(n).unwrap();
        (
            ExtClass::let_kinds(&c.inlets),
            ExtClass::let_kinds(&c.outlets),
            ExtClass::signal_lets(&c.inlets),
            ExtClass::signal_lets(&c.outlets),
        )
    };
    assert_eq!(kinds("lrshift~"), ("s".into(), "s".into(), 1, 1));
    assert_eq!(kinds("bob~"), ("sss".into(), "s".into(), 3, 1));
    assert_eq!(kinds("pfxavg~"), ("s".into(), "c".into(), 1, 0));
    assert_eq!(kinds("pfxpeakamp~"), ("sc".into(), "c".into(), 1, 0));
    assert_eq!(kinds("choice"), ("c".into(), "c".into(), 0, 0));
    for n in ["pfxdelta~", "pfxwrap~"] {
        assert_eq!(kinds(n), ("s".into(), "s".into(), 1, 1), "{}", n);
    }
    assert_eq!(kinds("pfxzerox~"), ("s".into(), "ss".into(), 1, 2));
    assert_eq!(kinds("pfxms~"), ("s".into(), "sc".into(), 1, 1));
}

fn scalar(inlet: InletIdx, arg: Option<usize>, default: f64, min: Option<f64>) -> InletScalar {
    InletScalar {
        inlet,
        arg,
        last: false,
        default,
        min,
        ctor: false,
    }
}

#[test]
fn an_arglast_inlet_scalar_is_the_last_creation_argument_or_its_default() {
    // `pfxcdeg~` is `A_GIMME`: the last argument at any position
    let g = parse_descriptor(&with_line(
        &text_of("pfxcdeg~"),
        "inlet_scalars",
        "inlet_scalars      1=arglast:0",
    ))
    .unwrap();
    assert_eq!(
        g.inlet_scalars,
        vec![InletScalar {
            inlet: InletIdx::new(1),
            arg: None,
            last: true,
            default: 0.0,
            min: None,
            ctor: false,
        }]
    );
    assert_eq!(g.inlet_scalar(InletIdx::new(1), &[]), Some(0.0));
    assert_eq!(g.inlet_scalar(InletIdx::new(1), &[num(3.5)]), Some(3.5));
    assert_eq!(
        g.inlet_scalar(InletIdx::new(1), &[num(3.5), num(7.25)]),
        Some(7.25)
    );
    assert_eq!(
        g.inlet_scalar(InletIdx::new(1), &[num(1.0), num(2.0), num(9.0)]),
        Some(9.0)
    );
    // an inlet the line does not list has no record
    assert_eq!(g.inlet_scalar(InletIdx::new(2), &[num(3.5)]), None);
    // with a lower bound, as for `arg<i>`
    let m = parse_descriptor(&with_line(
        &text_of("pfxcdeg~"),
        "inlet_scalars",
        "inlet_scalars      1=arglast:1:min0.5",
    ))
    .unwrap();
    assert_eq!(m.inlet_scalar(InletIdx::new(1), &[]), Some(1.0));
    assert_eq!(
        m.inlet_scalar(InletIdx::new(1), &[num(4.0), num(0.25)]),
        Some(0.5)
    );
    assert_eq!(
        m.inlet_scalar(InletIdx::new(1), &[num(0.25), num(4.0)]),
        Some(4.0)
    );
    // a float-only constructor takes it too
    let f = max_with("inlet_scalars      1=arglast:2").unwrap();
    assert_eq!(f.inlet_scalar(InletIdx::new(1), &[num(6.0)]), Some(6.0));
    assert_eq!(f.inlet_scalar(InletIdx::new(1), &[]), Some(2.0));
}

#[test]
fn an_arglast_inlet_scalar_needs_float_creation_arguments() {
    let sym_creation = with_line(
        &with_line(
            &text_of("pfxmax~"),
            "creation",
            "creation           A_DEFSYM",
        ),
        "inlet_scalars",
        "inlet_scalars      1=arglast:0",
    );
    assert_eq!(
        parse_descriptor(&sym_creation).unwrap_err().text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `1=arglast:0`: the last argument is not always a float (creation types: A_DEFSYM)"
    );
    let none = with_line(
        &with_line(&text_of("pfxmax~"), "creation", "creation           (none)"),
        "inlet_scalars",
        "inlet_scalars      1=arglast:0",
    );
    assert!(parse_descriptor(&none)
        .unwrap_err()
        .text()
        .contains("`1=arglast:0`: the last argument is not always a float (creation types: none)"));
    for bad in ["1=arglast", "1=arglast:0:max1", "1=arglastx:0"] {
        let e = max_with(&format!("inlet_scalars      {}", bad)).unwrap_err();
        assert!(
            e.text().contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            e
        );
    }
}

/// `pfxmax~`'s descriptor with its `inlet_scalars` line replaced.
fn max_with(line: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&with_line(&text_of("pfxmax~"), "inlet_scalars", line))
}

#[test]
fn the_inlet_scalars_lines_parse_into_the_records() {
    let of = |n: &str| fx(n).unwrap().inlet_scalars.clone();
    for n in ["pfxmax~", "pfxdrive~"] {
        assert_eq!(
            of(n),
            vec![scalar(InletIdx::new(1), Some(0), 0.0, None)],
            "{}",
            n
        );
    }
    assert_eq!(
        of("pfxdown~"),
        vec![scalar(InletIdx::new(1), Some(0), 1.0, Some(1.0))]
    );
    assert_eq!(
        of("pfxclip~"),
        vec![
            scalar(InletIdx::new(1), Some(0), 0.0, None),
            scalar(InletIdx::new(2), Some(1), 0.0, None)
        ]
    );
    // defaults other than 0 (an `A_GIMME` constructor's)
    assert_eq!(
        of("pfxcdeg~"),
        vec![
            scalar(InletIdx::new(1), Some(0), 1.0, None),
            scalar(InletIdx::new(2), Some(1), 24.0, None)
        ]
    );
    // a class whose constructor gives no inlet a value has none
    for n in ["pfxdelta~", "bob~", "lrshift~", "pfxwrap~", "pfxavg~"] {
        assert!(of(n).is_empty(), "{}", n);
    }
}

#[test]
fn an_inlet_scalar_is_the_creation_argument_or_its_default() {
    let at = |n: &str, inlet: InletIdx, args: &[Arg]| fx(n).unwrap().inlet_scalar(inlet, args);
    assert_eq!(at("pfxmax~", InletIdx::new(1), &[]), Some(0.0));
    assert_eq!(at("pfxmax~", InletIdx::new(1), &[num(5.0)]), Some(5.0));
    assert_eq!(
        at("pfxmax~", InletIdx::new(1), &[num(-2.5), num(9.0)]),
        Some(-2.5)
    );
    // the main inlet has no record, and neither has a class that records none
    assert_eq!(at("pfxmax~", InletIdx::new(0), &[num(5.0)]), None);
    assert_eq!(at("pfxdelta~", InletIdx::new(0), &[num(5.0)]), None);
    // a symbol is refused elsewhere; the record answers with the default
    assert_eq!(at("pfxmax~", InletIdx::new(1), &[sym("x")]), Some(0.0));
    // `pfxdown~` keeps its factor at 1 or more
    assert_eq!(at("pfxdown~", InletIdx::new(1), &[]), Some(1.0));
    assert_eq!(at("pfxdown~", InletIdx::new(1), &[num(0.5)]), Some(1.0));
    assert_eq!(at("pfxdown~", InletIdx::new(1), &[num(4.0)]), Some(4.0));
    // each inlet takes its own argument; an absent one is its own default
    assert_eq!(at("pfxcdeg~", InletIdx::new(1), &[]), Some(1.0));
    assert_eq!(at("pfxcdeg~", InletIdx::new(2), &[]), Some(24.0));
    assert_eq!(at("pfxcdeg~", InletIdx::new(1), &[num(0.5)]), Some(0.5));
    assert_eq!(at("pfxcdeg~", InletIdx::new(2), &[num(0.5)]), Some(24.0));
    assert_eq!(
        at("pfxcdeg~", InletIdx::new(2), &[num(0.5), num(8.0)]),
        Some(8.0)
    );
    assert_eq!(
        at("pfxclip~", InletIdx::new(1), &[num(-1.0), num(1.0)]),
        Some(-1.0)
    );
    assert_eq!(
        at("pfxclip~", InletIdx::new(2), &[num(-1.0), num(1.0)]),
        Some(1.0)
    );
    assert_eq!(at("pfxclip~", InletIdx::new(2), &[num(-1.0)]), Some(0.0));
}

#[test]
fn a_constant_inlet_scalar_and_the_absent_line_parse() {
    assert!(max_with("").unwrap().inlet_scalars.is_empty());
    let c = max_with("inlet_scalars      1=const:0.5").unwrap();
    assert_eq!(
        c.inlet_scalars,
        vec![scalar(InletIdx::new(1), None, 0.5, None)]
    );
    assert_eq!(c.inlet_scalar(InletIdx::new(1), &[num(9.0)]), Some(0.5));
    // an `A_GIMME` constructor takes an argument at any position
    let g = parse_descriptor(&with_line(
        &text_of("pfxcdeg~"),
        "inlet_scalars",
        "inlet_scalars      1=arg5:2",
    ))
    .unwrap();
    assert_eq!(
        g.inlet_scalars,
        vec![scalar(InletIdx::new(1), Some(5), 2.0, None)]
    );
}

#[test]
fn a_ctor_inlet_scalar_is_the_constructors_own_and_has_no_compile_time_value() {
    let c = max_with("inlet_scalars      1=ctor").unwrap();
    assert_eq!(
        c.inlet_scalars,
        vec![InletScalar {
            ctor: true,
            ..scalar(InletIdx::new(1), None, 0.0, None)
        }]
    );
    assert!(c.ctor_scalar(InletIdx::new(1), &[]));
    assert!(!c.ctor_scalar(InletIdx::new(0), &[]));
    // the value is not computed at compile time: the runtime supplies it
    assert_eq!(c.inlet_scalar(InletIdx::new(1), &[]), None);
    assert_eq!(c.inlet_scalar(InletIdx::new(1), &[num(5.0)]), None);
    // beside the other forms, per inlet
    let g = parse_descriptor(&with_line(
        &text_of("pfxcdeg~"),
        "inlet_scalars",
        "inlet_scalars      1=arg0:1 2=ctor",
    ))
    .unwrap();
    assert_eq!(g.inlet_scalar(InletIdx::new(1), &[num(3.0)]), Some(3.0));
    assert!(!g.ctor_scalar(InletIdx::new(1), &[]) && g.ctor_scalar(InletIdx::new(2), &[]));
    assert_eq!(
        g.inlet_scalar(InletIdx::new(2), &[num(3.0), num(4.0)]),
        None
    );
    // a descriptor without one has no ctor inlet
    assert!(!fx("pfxmax~").unwrap().ctor_scalar(InletIdx::new(1), &[]));
    // the inlet checks hold for it as for the other forms
    assert_eq!(
        max_with("inlet_scalars      2=ctor").unwrap_err().text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `2=ctor`: inlet 2 is past the 2 inlets of the class"
    );
    for bad in ["1=ctor:0", "1=ctorx"] {
        let e = max_with(&format!("inlet_scalars      {}", bad)).unwrap_err();
        assert!(
            e.text().contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            e
        );
    }
}

#[test]
fn a_bad_inlet_scalars_line_is_refused_naming_the_entry() {
    let err = |line: &str| max_with(&format!("inlet_scalars      {}", line)).unwrap_err();
    // an inlet past the lets, and an inlet that is not a signal inlet
    assert_eq!(
        err("2=arg0:0").text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `2=arg0:0`: inlet 2 is past the 2 inlets of the class"
    );
    assert_eq!(
        parse_descriptor(&format!(
            "{}inlet_scalars      1=arg0:0\n",
            text_of("pfxpeakamp~")
        ))
        .unwrap_err().text(),
        "descriptor of `pfxpeakamp~`: key `inlet_scalars`: `1=arg0:0`: inlet 1 is not a signal inlet"
    );
    // an argument past the creation types, and one that is not a float
    assert_eq!(
        err("1=arg1:0").text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `1=arg1:0`: argument 1 is past the creation types (1 listed)"
    );
    let sym_creation = with_line(
        &text_of("pfxmax~"),
        "creation",
        "creation           A_DEFSYM",
    );
    assert_eq!(
        parse_descriptor(&sym_creation).unwrap_err().text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `1=arg0:0`: argument 0 is A_DEFSYM, not a float"
    );
    // a class with no creation type has no argument to bind
    let none = with_line(&text_of("pfxmax~"), "creation", "creation           (none)");
    assert!(parse_descriptor(&none)
        .unwrap_err()
        .text()
        .contains("`1=arg0:0`: argument 0 is past the creation types (0 listed)"));
    // malformed entries and numbers, a repeated inlet
    for bad in [
        "1",
        "x=arg0:0",
        "1=arg0",
        "1=argx:0",
        "1=arg0:0:max3",
        "1=cst:0",
        "1=const:0:min1",
    ] {
        assert!(
            err(bad)
                .text()
                .contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            err(bad)
        );
    }
    assert_eq!(
        err("1=arg0:nan").text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: `nan` in `1=arg0:nan` is not a finite number"
    );
    assert!(err("1=arg0:0:minx")
        .text()
        .contains("`x` in `1=arg0:0:minx` is not a finite number"));
    assert_eq!(
        err("1=arg0:0 1=const:2").text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: inlet 1 is listed twice"
    );
    assert_eq!(
        err("").text(),
        "descriptor of `pfxmax~`: key `inlet_scalars`: has no value"
    );
}

/// Every committed descriptor, read from the repository at test time (not the embedded ones): (class, text), by file name.
/// Parsed only, never registered: a check of the files `externals/build.sh` builds.
fn committed_descriptors() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../externals/descriptors");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {}", dir.display(), e))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("desc"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| {
            let stem = p.file_stem().unwrap().to_str().unwrap().to_string();
            (stem, std::fs::read_to_string(p).unwrap())
        })
        .collect()
}

/// The descriptor of `class` ([`text_of`]) with its `sends` line replaced (removed when `line` is empty).
fn with_sends(class: &str, line: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&with_line(&text_of(class), "sends", line))
}

/// The most messages one call sends, per control class: what `tests/tools/ext_descgen.py` measures (`None`: a count that depends
/// on the state the object holds).
const CONTROL_MESSAGES_PER_CALL: [(&str, Option<u32>); 2] = [("choice", Some(1)), ("pique", None)];

#[test]
fn every_committed_descriptor_parses_and_the_control_classes_state_their_sends() {
    let all = committed_descriptors();
    assert_eq!(all.len(), 8);
    let mut control = Vec::new();
    for (stem, text) in &all {
        let c = parse_descriptor(text).unwrap_or_else(|e| panic!("{}.desc: {}", stem, e));
        assert_eq!(&c.name, stem);
        let signal = ExtClass::signal_lets(&c.inlets) + ExtClass::signal_lets(&c.outlets) > 0;
        // an audio class has no `sends` line; a control class has one entry for each of its methods
        assert_eq!(c.sends.is_some(), !signal, "{}", stem);
        if let Some(s) = &c.sends {
            let selectors: Vec<&str> = s.iter().map(|m| m.selector.as_str()).collect();
            assert_eq!(
                selectors,
                c.methods.iter().map(|m| m.as_str()).collect::<Vec<_>>()
            );
            control.push((stem.as_str(), c.messages_per_call(&[])));
        } else {
            assert_eq!(c.messages_per_call(&[]), None, "{}", stem);
        }
    }
    assert_eq!(control, CONTROL_MESSAGES_PER_CALL.to_vec());
}

#[test]
fn the_sends_of_a_class_are_per_method_and_per_outlet() {
    let sends = |class: &str| parse_descriptor(&text_of(class)).unwrap().sends.unwrap();
    let m = |selector: &str, outlets: &[(OutletIdx, SendCount)]| MethodSends {
        selector: selector.to_string(),
        outlets: outlets.to_vec(),
    };
    let one = SendCount::Bounded(1);
    assert_eq!(
        sends("pfxcpol"),
        vec![
            m(
                "bang",
                &[(OutletIdx::new(0), one), (OutletIdx::new(1), one)]
            ),
            m(
                "float",
                &[(OutletIdx::new(0), one), (OutletIdx::new(1), one)]
            )
        ]
    );
    assert_eq!(
        sends("pfxpeak"),
        vec![
            m("bang", &[(OutletIdx::new(0), one)]),
            m(
                "float",
                &[
                    (OutletIdx::new(0), one),
                    (OutletIdx::new(1), one),
                    (OutletIdx::new(2), one)
                ]
            ),
            m(
                "ft1",
                &[
                    (OutletIdx::new(0), one),
                    (OutletIdx::new(1), one),
                    (OutletIdx::new(2), one)
                ]
            )
        ]
    );
    assert_eq!(
        sends("pfxcnote"),
        vec![
            m("bang", &[(OutletIdx::new(0), SendCount::Bounded(3))]),
            m("float", &[(OutletIdx::new(0), SendCount::Bounded(3))])
        ]
    );
    assert_eq!(
        sends("pfxcflush"),
        vec![
            m(
                "bang",
                &[
                    (OutletIdx::new(0), SendCount::Unbounded),
                    (OutletIdx::new(1), SendCount::Unbounded)
                ]
            ),
            m(
                "float",
                &[(OutletIdx::new(0), one), (OutletIdx::new(1), one)]
            ),
            m("clear", &[])
        ]
    );
    // a method that sends nothing is listed, as `none`
    assert_eq!(sends("pfxaccum")[2], m("ft1", &[]));
    assert_eq!(sends("pfxcflush")[0].total(), None);
    assert_eq!(sends("pfxpeak")[1].total(), Some(3));
}

#[test]
fn a_bad_sends_line_is_refused_naming_the_entry() {
    let err =
        |line: &str| with_sends("pfxmaximum", &format!("sends              {}", line)).unwrap_err();
    let ok = "bang=0:1,1:1 float=0:1,1:1 list=0:1,1:1";
    assert!(with_sends("pfxmaximum", &format!("sends              {}", ok)).is_ok());
    // a selector that is not a method
    assert_eq!(
        err(&format!("{} foo=0:1", ok)).text(),
        "descriptor of `pfxmaximum`: key `sends`: `foo=0:1`: `foo` is not one of the methods of the class"
    );
    // an outlet past the lets, and one that is a signal outlet
    assert_eq!(
        err("bang=2:1 float=0:1 list=0:1").text(),
        "descriptor of `pfxmaximum`: key `sends`: `bang=2:1`: outlet 2 is past the 2 outlets of the class"
    );
    let signal = with_line(&text_of("lrshift~"), "methods", "methods            bang");
    assert_eq!(
        parse_descriptor(&format!("{}sends              bang=0:1\n", signal))
            .unwrap_err()
            .text(),
        "descriptor of `lrshift~`: key `sends`: `bang=0:1`: outlet 0 is a signal outlet"
    );
    // a zero count, and a count that is not a positive integer or `unbounded`
    assert_eq!(
        err("bang=0:0 float=0:1 list=0:1").text(),
        "descriptor of `pfxmaximum`: key `sends`: `bang=0:0`: the count of outlet 0 is 0 (a method that sends nothing from an outlet has no entry for it)"
    );
    for bad in [
        "bang",
        "bang=",
        "bang=0",
        "bang=0:",
        "bang=0:x",
        "bang=x:1",
        "bang=0:-1",
        "bang=0:1.5",
        "bang=0:1,",
        "=0:1",
        "bang=none,0:1",
        "bang=0:Unbounded",
    ] {
        assert!(
            err(bad)
                .text()
                .contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            err(bad)
        );
    }
    // a method listed twice, an outlet listed twice for one method, a method left out
    assert_eq!(
        err(&format!("{} bang=0:1", ok)).text(),
        "descriptor of `pfxmaximum`: key `sends`: method `bang` is listed twice"
    );
    assert_eq!(
        err("bang=0:1,0:2 float=0:1 list=0:1").text(),
        "descriptor of `pfxmaximum`: key `sends`: `bang=0:1,0:2`: outlet 0 is listed twice for `bang`"
    );
    assert_eq!(
        err("bang=0:1 float=0:1").text(),
        "descriptor of `pfxmaximum`: key `sends`: method `list` has no entry"
    );
    assert_eq!(
        err("(none)").text(),
        "descriptor of `pfxmaximum`: key `sends`: method `bang` has no entry"
    );
    assert_eq!(
        err("").text(),
        "descriptor of `pfxmaximum`: key `sends`: has no value"
    );
    // the key may be written once
    let twice = format!("{}sends              bang=none\n", text_of("pfxmaximum"));
    assert_eq!(
        parse_descriptor(&twice).unwrap_err().text(),
        "descriptor of `pfxmaximum`: key `sends`: repeated"
    );
}

#[test]
fn a_class_without_a_sends_line_has_no_bound_and_unbounded_counts_have_none_either() {
    let c = with_sends("pfxmaximum", "").unwrap();
    assert_eq!(c.sends, None);
    assert_eq!(c.messages_per_call(&[]), None);
    let c = with_sends(
        "pfxmaximum",
        "sends              bang=0:unbounded float=none list=1:2",
    )
    .unwrap();
    assert_eq!(c.messages_per_call(&[]), None);
    let c = with_sends(
        "pfxmaximum",
        "sends              bang=none float=none list=1:2,0:1",
    )
    .unwrap();
    assert_eq!(c.messages_per_call(&[]), Some(3));
    // the outlets of an entry may come in any order; the parsed entry is ascending
    assert_eq!(
        c.sends.unwrap()[2].outlets,
        vec![
            (OutletIdx::new(0), SendCount::Bounded(1)),
            (OutletIdx::new(1), SendCount::Bounded(2))
        ]
    );
}

/// `scale`: up to five creation floats set its five `floatinlet_new` inlets, a `list` method scales every float it gets
/// and sends as many (so the outlet is a `list1` and a list of more floats is not lowered), its message heap is the
/// 16 bytes of the new buffer a resize allocates before it frees the old one.
#[test]
fn a_class_with_a_list_method_a_one_atom_outlet_and_five_float_inlets_sends_the_list_it_got() {
    let c = fx("pfxscale").unwrap();
    let float_inlet = Let::Control(Some("float".to_string()));
    assert_eq!(c.creation, vec![CreationType::Gimme]);
    assert_eq!(
        c.inlets,
        vec![
            Let::Control(None),
            float_inlet.clone(),
            float_inlet.clone(),
            float_inlet.clone(),
            float_inlet.clone(),
            float_inlet
        ]
    );
    assert_eq!(c.outlets, vec![Let::Control(Some("list1".to_string()))]);
    assert_eq!(c.methods, vec!["bang", "list", "classic"]);
    assert_eq!((c.heap_ctor, c.heap_msg), (SizeRule::Const(32), 16));
    assert_eq!(c.messages_per_call(&[]), Some(1));
    assert!(c.sends_the_list_it_got(&[]));
    // no other class is one: `pfxline` sends a list of two, `choice` and `pfxmaximum` have a list method and float
    // outlets
    for other in [
        "pfxline",
        "choice",
        "pfxmaximum",
        "pfxmean",
        "pfxpeak",
        "pfxacos",
    ] {
        assert!(!fx(other).unwrap().sends_the_list_it_got(&[]), "{}", other);
    }
    // up to five numbers, any more are read and dropped by the class itself (A_GIMME)
    assert_eq!(c.check_creation(&[]), Ok(0));
    assert_eq!(
        c.check_creation(&[num(0.0), num(10.0), num(0.0), num(100.0), num(2.0)]),
        Ok(0)
    );
}

/// The descriptor-derived counts of a patch's externals block, from its boxes' descriptors: sums for the heap, the object
/// pool, the lets and the clocks, counts for the classes and boxes, the largest class for the method table and the
/// signals; each at least 1 but the heap, which is 0 when no box allocates, a heap rule evaluated for the box's
/// arguments.
#[test]
fn extrt_counts_are_the_sums_and_counts_of_the_boxes() {
    let pools = |boxes: &[(&ExtClass, &[f64])]| {
        let names = [
            "heap_bytes",
            "obj_bytes",
            "classes",
            "methods",
            "inst",
            "lets",
            "sig",
            "clocks",
        ];
        let n = ExtClass::extrt_counts(boxes, ExtClass::EXTRT_NATIVE).unwrap();
        names
            .iter()
            .zip(n.values())
            .map(|(n, v)| format!("{}={}", n, v))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(
        pools(&[]),
        "heap_bytes=0 obj_bytes=16 classes=1 methods=1 inst=1 lets=1 sig=1 clocks=1"
    );
    // `avg~`'s shape: no heap, a 64-byte struct, `signal` and `dsp` in the table, one signal inlet, one control outlet
    let avg = class("pfxavg~");
    assert_eq!(avg.table_methods(), 2);
    assert_eq!(
        pools(&[(avg, &[])]),
        "heap_bytes=0 obj_bytes=64 classes=1 methods=2 inst=1 lets=1 sig=1 clocks=1"
    );
    // two `bob~` (176 B, six table methods, three signal inlets and a signal outlet), `choice 3` (heap 16 + 16384, its
    // `list` a slot) and `pfxpeakamp~ 10` (88 B rounded to 96, an `ft1` inlet, a clock)
    let (bob, choice, peak) = (class("bob~"), class("choice"), class("pfxpeakamp~"));
    assert_eq!(
        (
            bob.table_methods(),
            choice.table_methods(),
            peak.table_methods()
        ),
        (6, 3, 3)
    );
    assert_eq!(
        pools(&[(bob, &[]), (bob, &[]), (choice, &[3.0]), (peak, &[10.0])]),
        "heap_bytes=16400 obj_bytes=512 classes=3 methods=6 inst=4 lets=5 sig=4 clocks=1"
    );
    assert_eq!(choice.instance_heap(&[Arg::Num(3.0)]), Ok(16400));
    // an argument-dependent heap: 3 * 4 + 8 + 16384 = 16404, 16,416 once rounded; without its argument it is an error
    let affine = parse_descriptor(&with_line(
        &text_of("choice"),
        "heap_ctor",
        "heap_ctor arg0 * 4 + 8",
    ))
    .unwrap();
    assert_eq!(affine.instance_heap(&[Arg::Num(3.0)]), Ok(16404));
    assert!(pools(&[(&affine, &[3.0])]).starts_with("heap_bytes=16416 obj_bytes=64 "));
    let e = ExtClass::extrt_counts(&[(&affine, &[])], ExtClass::EXTRT_NATIVE).unwrap_err();
    assert!(e.text().contains("creation argument 0 is missing"), "{}", e);
    // each heap rounded up to 16: 3 * 4 + 8 = 20 and 5 * 4 + 8 = 28, 32 bytes each; 1,023 bytes 1,024 once rounded,
    // as 1,024 are
    let small = parse_descriptor(&with_line(
        &with_line(&text_of("choice"), "heap_ctor", "heap_ctor arg0 * 4 + 8"),
        "heap_msg",
        "heap_msg 0",
    ))
    .unwrap();
    assert!(
        pools(&[(&small, &[3.0]), (&small, &[5.0])]).starts_with("heap_bytes=64 obj_bytes=128 ")
    );
    let bytes = parse_descriptor(&with_line(
        &with_line(&text_of("choice"), "heap_ctor", "heap_ctor arg0 * 1"),
        "heap_msg",
        "heap_msg 0",
    ))
    .unwrap();
    assert_eq!(bytes.instance_heap(&[Arg::Num(1023.0)]), Ok(1023));
    assert_eq!(bytes.instance_heap(&[Arg::Num(1024.0)]), Ok(1024));
    assert!(pools(&[(&bytes, &[1023.0]), (&small, &[3.0])]).starts_with("heap_bytes=1056 "));
    assert!(pools(&[(&bytes, &[1024.0]), (&small, &[3.0])]).starts_with("heap_bytes=1056 "));
}

/// The externals block's counts take the pools and the target library's symbol, character and chain counts, and its
/// size is the runtime's `extrt_block_bytes` of them: `lrshift~` and `bob~` (tests/patches/externals/p250_e_lrshiftbob.pd)
/// on thumbv7em is 4,224 B, the arm runtime's own value for those counts (`make -C tests extlib` reads it from the arm
/// runtime's code); its native and wasm32 sizes are the runtime's of the same counts (`make -C tests extlib` compares
/// all three); an empty table adds no padding past the header, and the block holds no heap.
#[test]
fn the_externals_block_is_the_runtimes_layout_of_the_counts() {
    let boxes: [(&ExtClass, &[f64]); 2] = [(class("lrshift~"), &[]), (class("bob~"), &[])];
    let arm = ExtClass::extrt_counts(&boxes, ExtClass::EXTRT_THUMBV7EM).unwrap();
    assert_eq!(
        arm.values(),
        [0, 240, 2, 6, 2, 2, 4, 1, 128, 1024, 24],
        "no heap, the pools of design 1.3, then the arm library's three"
    );
    assert_eq!(arm.block_bytes(ExtClass::EXTRT_THUMBV7EM), 4224);
    let mut heaped = arm;
    heaped.heap_bytes = 4096;
    assert_eq!(heaped.block_bytes(ExtClass::EXTRT_THUMBV7EM), 4224);
    let native = ExtClass::extrt_counts(&boxes, ExtClass::EXTRT_NATIVE).unwrap();
    assert_eq!(&native.values()[8..], &[256, 4096, 160]);
    assert_eq!(
        ExtClass::extrt_counts(&boxes, ExtClass::EXTRT_WASM32)
            .unwrap()
            .values(),
        native.values()
    );
    assert_eq!(native.block_bytes(ExtClass::EXTRT_NATIVE) % 16, 0);
    assert_eq!(native.block_bytes(ExtClass::EXTRT_WASM32) % 16, 0);
    let zero = ExtrtCounts {
        heap_bytes: 0,
        obj_bytes: 0,
        classes: 0,
        methods: 0,
        inst: 0,
        lets: 0,
        sig: 0,
        clocks: 0,
        syms: 0,
        sym_chars: 0,
        chain_words: 0,
    };
    // the header alone: 208 B on the 32-bit targets (`extrt_refused`), 312 B on LP64, each rounded up to 16
    assert_eq!(zero.block_bytes(ExtClass::EXTRT_THUMBV7EM), 208);
    assert_eq!(zero.block_bytes(ExtClass::EXTRT_NATIVE), 320);
}

/// A selector the descriptor cannot write as it is, empty (`gensym("")`, ELSE's separate) or holding a byte that is
/// no printable token character (`gensym("\f")`, ELSE's sig2float~), is written escaped: `""` and `\xHH`. The lets,
/// the methods and the `sends` entries read it back as the selector itself, each method kept in its place in the
/// runtime's table.
#[test]
fn an_empty_or_unprintable_selector_is_read_from_its_escape() {
    assert_eq!(unescape_selector("ft1").unwrap(), "ft1");
    assert_eq!(unescape_selector("\"\"").unwrap(), "");
    assert_eq!(unescape_selector("\\x0c").unwrap(), "\u{c}");
    assert_eq!(unescape_selector("a\\x20b\\x5C").unwrap(), "a b\\");
    assert_eq!(unescape_selector("\\xc3\\xa9").unwrap(), "\u{e9}");
    for bad in ["\\q", "\\x4", "\\x+4", "a\"b", "\"", "\\xff"] {
        assert!(unescape_selector(bad).is_err(), "{}", bad);
    }
    let text = with_line(
        &with_line(
            &with_line(&text_of("pfxaccum"), "inlets", "inlets c c:\\x0c c:\"\""),
            "methods",
            "methods bang float \\x0c(f) \"\"(f) set(f)",
        ),
        "sends",
        "sends bang=0:1 float=0:1 \\x0c=none \"\"=none set=none",
    );
    let c = parse_descriptor(&text).expect("parses");
    assert_eq!(
        c.inlets,
        vec![
            Let::Control(None),
            Let::Control(Some("\u{c}".to_string())),
            Let::Control(Some(String::new())),
        ]
    );
    assert_eq!(c.methods, vec!["bang", "float", "\u{c}", "", "set"]);
    assert_eq!(c.table_methods(), 3);
    let sends = c.sends.as_ref().expect("sends");
    assert_eq!(sends[2].selector, "\u{c}");
    assert_eq!(sends[3].selector, "");
    // the raw forms stay refused: an empty let, a method with no selector, a bad escape
    assert!(refused("pfxaccum", "inlets", "inlets c c: c:ft2").contains("malformed let `c:`"));
    assert!(refused(
        "pfxaccum",
        "methods",
        "methods bang float (f) ft2(f) set(f)"
    )
    .contains("malformed method `(f)`"));
    let e = refused("pfxaccum", "inlets", "inlets c c:\\q c:ft2");
    assert!(
        e.contains("key `inlets`") && e.contains("starts no"),
        "{}",
        e
    );
}

// ---------------------------------------------------------------------------------------------
// ELSE's `lb` / `loadbanger`, lowered to vanilla boxes by the desugaring (`desugar::extload`).
// ---------------------------------------------------------------------------------------------

use super::super::ext_q::{else_lb_form, else_lb_refusal, ElseLb};
use super::ext_lb_fixture::load_else_lb;
use crate::pdparse::{CompatMode, Node, NodeKind, Patch, SUB_BASE};

fn lb_node(args: Vec<Arg>) -> Node {
    Node {
        index: NodeId::new(0),
        kind: NodeKind::Object,
        name: "lb".to_string(),
        args,
        body: Vec::new(),
    }
}

/// The patch of the root file `main` (with the files `files` beside it, in a fresh scratch folder) as libpd mode
/// loads it, after the desugaring.
fn desugared(tag: &str, main: &str, files: &[(&str, &str)]) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdlang_ext_elselb_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    for (n, t) in files {
        std::fs::write(d.join(n), t).expect("write");
    }
    let path = d.join("main.pd");
    std::fs::write(&path, main).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), main, CompatMode::Libpd)
            .expect("loads");
    p.compat = CompatMode::Libpd;
    super::super::desugar_gui(&p)
}

const H: &str = "#N canvas 0 0 400 300 10;\n";

#[test]
fn lb_creation_arguments_are_read_as_loadbanger_new_reads_them() {
    load_else_lb();
    let f = |a: Vec<Arg>| else_lb_form(&lb_node(a));
    let lb = |outs, init, fin| Ok(ElseLb { outs, init, fin });
    assert_eq!(f(vec![]), lb(1, false, false));
    assert_eq!(f(vec![num(3.0)]), lb(3, false, false));
    assert_eq!(f(vec![num(2.9)]), lb(2, false, false));
    assert_eq!(f(vec![num(0.0)]), lb(1, false, false));
    assert_eq!(f(vec![num(-5.0)]), lb(1, false, false));
    assert_eq!(f(vec![num(100.0)]), lb(64, false, false));
    assert_eq!(f(vec![num(1e300)]), lb(1, false, false));
    assert_eq!(f(vec![sym("-init")]), lb(1, true, false));
    assert_eq!(f(vec![sym("-init"), num(3.0)]), lb(3, true, false));
    assert_eq!(f(vec![sym("-fin"), num(2.0)]), lb(2, false, true));
    // `-init` wins: loadbanger_loadbang tests x_init first
    assert_eq!(f(vec![sym("-fin"), sym("-init")]), lb(1, true, false));
    for bad in [
        vec![num(2.0), sym("-init")],
        vec![sym("x")],
        vec![num(1.0), num(2.0)],
        vec![sym("-init"), sym("-fin"), num(2.0)],
    ] {
        let e = f(bad.clone()).expect_err("improper");
        assert!(e.text().contains("improper args"), "{:?}: {}", bad, e);
    }
}

#[test]
fn lb_with_n_outlets_becomes_a_loadbang_at_its_index_into_a_trigger() {
    load_else_lb();
    let p = desugared(
        "n",
        &format!(
            "{}#X obj 10 10 lb 3;\n#X obj 10 40 print a;\n#X obj 60 40 print b;\n#X obj 110 40 print c;\n\
             #X connect 0 0 1 0;\n#X connect 0 1 2 0;\n#X connect 0 2 3 0;\n",
            H
        ),
        &[],
    );
    assert!(p.nodes.iter().all(|n| n.name != "lb"), "{:?}", p.nodes);
    assert_eq!(
        p.node(NodeId::new(0)).map(|n| n.name.as_str()),
        Some("loadbang")
    );
    let t = p.nodes.iter().find(|n| n.name == "t").expect("the trigger");
    assert_eq!(t.args, vec![sym("b"), sym("b"), sym("b")]);
    for (o, to) in [(0, 1), (1, 2), (2, 3)] {
        assert!(p.edges.iter().any(|e| e.src_node == t.index
            && e.src_outlet == OutletIdx::new(o)
            && e.dst_node == NodeId::from_untyped(to)));
    }
    assert!(p
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(0) && e.dst_node == t.index));
}

#[test]
fn lb_fin_waits_for_a_del_0_and_a_missing_outlet_is_dropped() {
    load_else_lb();
    let (p, w) = super::super::warn::collect(|| {
        desugared(
            "fin",
            &format!(
                "{}#X obj 10 10 loadbanger -fin;\n#X obj 10 40 print a;\n#X obj 60 40 print b;\n\
                 #X connect 0 0 1 0;\n#X connect 0 1 2 0;\n",
                H
            ),
            &[],
        )
    });
    let del = p.nodes.iter().find(|n| n.name == "del").expect("the del 0");
    assert_eq!(del.args, vec![num(0.0)]);
    assert!(p
        .edges
        .iter()
        .any(|e| e.src_node == NodeId::new(0) && e.dst_node == del.index));
    assert!(
        !p.edges.iter().any(|e| e.dst_node == NodeId::new(2)),
        "{:?}",
        p.edges
    );
    assert!(
        w.iter()
            .any(|w| w.name == "dropped-connection" && w.contains("outlet 1")),
        "{:?}",
        w
    );
}

#[test]
fn lb_init_fires_in_pds_init_walk_before_every_loadbang() {
    load_else_lb();
    let abs = format!(
        "{}#X obj 10 10 lb -init;\n#X obj 10 40 print in;\n#X connect 0 0 1 0;\n",
        H
    );
    let p = desugared(
        "init",
        &format!(
            "{}#X obj 10 10 loadbang;\n#X obj 10 40 lb -init;\n#X obj 10 70 pelb_abs;\n",
            H
        ),
        &[("pelb_abs.pd", &abs)],
    );
    let lbs: Vec<NodeId> = p
        .nodes
        .iter()
        .filter(|n| n.name == "loadbang")
        .map(|n| n.index)
        .collect();
    let inits: Vec<NodeId> = lbs
        .iter()
        .copied()
        .filter(|i| {
            p.pd_canvases
                .get(&i.canvas())
                .is_some_and(|c| c.parent == super::super::hvinit::INIT_CANVAS_PARENT)
        })
        .collect();
    assert_eq!(inits.len(), 2, "{:?}", p.nodes);
    let order = super::super::hvinit::pd_init_order(&p.pd_canvases, &lbs, |_| None);
    // the instance's file is read (and its `LB_INIT` sent) before the root's: the instance's first
    assert_eq!(&order[..2], &inits[..]);
    assert_eq!(order[2], NodeId::new(0));
    let into = |l: usize| {
        let t = p
            .edges
            .iter()
            .find(|e| e.src_node == NodeId::from_untyped(l))
            .expect("edge")
            .dst_node;
        p.edges
            .iter()
            .filter(|e| e.src_node == t)
            .map(|e| e.dst_node.untyped() / SUB_BASE)
            .collect::<Vec<_>>()
    };
    assert_ne!(into(inits[0].untyped()), vec![0], "the abstraction's print");
}

#[test]
fn lb_init_reaching_outside_its_abstraction_is_refused() {
    load_else_lb();
    let abs = format!(
        "{}#X obj 10 10 lb -init;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n",
        H
    );
    let p = desugared(
        "out",
        &format!(
            "{}#X obj 10 10 pelb_out;\n#X obj 10 40 print p;\n#X connect 0 0 1 0;\n",
            H
        ),
        &[("pelb_out.pd", &abs)],
    );
    let n = p
        .nodes
        .iter()
        .find(|n| n.name == "lb")
        .expect("left as it is");
    let e = else_lb_refusal(&p, n).expect("refused");
    assert!(
        e.contains("`print`") && e.contains("outside the abstraction"),
        "{}",
        e
    );
    let abs = format!(
        "{}#X obj 10 10 lb -init;\n#X obj 10 40 s pelb_x;\n#X connect 0 0 1 0;\n",
        H
    );
    let p = desugared(
        "send",
        &format!("{}#X obj 10 10 pelb_send;\n#X obj 10 40 r pelb_x;\n", H),
        &[("pelb_send.pd", &abs)],
    );
    let n = p
        .nodes
        .iter()
        .find(|n| n.name == "lb")
        .expect("left as it is");
    let e = else_lb_refusal(&p, n).expect("refused");
    assert!(e.contains("through the send `pelb_x`"), "{}", e);
}

/// A class of ELSE `pack2`'s shape: `CLASS_NOINLET`, both inlets proxies of the class `pfxpk inlet` (a `set` method of
/// its own), sending a list of two floats from any of them but on `set`.
const PROXY_DESC: &str = "class              pfxpk
setup              pfxpk_setup
library            test
pd                 0.56-5 f009fd8d  extrt 1
creation           A_GIMME
inlets             c c
outlets            c:list2
methods            (none)
size               64
heap_ctor          const 96
heap_msg           0
clocks             0
alloc_in_perform   no
emits_from_perform no
variadic           none
proxy_inlets       0=pfxpk\\x20inlet:float,list,set(g) 1=pfxpk\\x20inlet:float,list,set(g)
sends              0:float=0:1 0:list=0:1 0:set=none 1:float=0:1 1:list=0:1 1:set=none
";

/// The `proxy_inlets` key: each proxy inlet's class and methods, and its methods' sends from the `<inlet>:<selector>`
/// entries of `sends`; the runtime's tables count the proxy class and the first inlet's record; a descriptor that names a
/// proxy on an inlet that is not `c`, past the inlets, twice, or a `sends` entry of an inlet that is no proxy, or that
/// leaves a proxy method without its entry, is refused.
#[test]
fn proxy_inlets_name_their_class_methods_and_sends() {
    let c = parse_descriptor(PROXY_DESC).expect("parses");
    assert_eq!(c.proxies.len(), 2);
    let p = c.proxy(InletIdx::new(1), &[]).expect("inlet 1 is a proxy");
    assert_eq!(
        (p.class.as_str(), p.methods.clone()),
        (
            "pfxpk inlet",
            vec!["float".to_string(), "list".into(), "set".into()]
        )
    );
    let sends = p.sends.as_ref().expect("sends");
    assert_eq!(
        sends[0].outlets,
        vec![(OutletIdx::new(0), SendCount::Bounded(1))]
    );
    assert!(sends[2].outlets.is_empty());
    assert_eq!(c.proxy_classes(), vec!["pfxpk inlet"]);
    assert_eq!(
        (
            c.inlet_records(&[]),
            c.table_methods(),
            c.messages_per_call(&[])
        ),
        (2, 1, Some(1))
    );
    assert_eq!(c.kind(), Ok(ExtKind::Control));
    // a class's own descriptor without the key has no proxy
    assert!(
        class("choice").proxies.is_empty()
            && class("choice").proxy(InletIdx::new(0), &[]).is_none()
    );
    // the class and its proxy class are two of the runtime's classes; both inlets are inlet records
    let n = ExtClass::extrt_counts(&[(&c, &[][..]), (&c, &[][..])], ExtrtTarget::Native)
        .expect("counts");
    assert_eq!((n.classes, n.lets, n.methods), (2, 4, 1));
    let bad = |key: &str, line: &str| {
        parse_descriptor(&with_line(PROXY_DESC, key, line)).expect_err("refused")
    };
    let e = bad("inlets", "inlets             c c:float");
    assert!(
        e.text().contains("key `proxy_inlets`") && e.text().contains("inlet 1 is not a `c` inlet"),
        "{}",
        e
    );
    let e = bad("proxy_inlets", "proxy_inlets       0=a:float 2=a:float");
    assert!(e.text().contains("inlet 2 is past the 2 inlets"), "{}", e);
    let e = bad("proxy_inlets", "proxy_inlets       0=a:float 0=a:list");
    assert!(e.text().contains("inlet 0 is listed twice"), "{}", e);
    let e = bad(
        "proxy_inlets",
        "proxy_inlets       0=pfxpk\\x20inlet:float,list,set(g)",
    );
    assert!(
        e.text().contains("key `sends`") && e.text().contains("inlet 1 is not a proxy inlet"),
        "{}",
        e
    );
    let e = bad(
        "sends",
        "sends              0:float=0:1 0:list=0:1 1:float=0:1 1:list=0:1 1:set=none",
    );
    assert!(
        e.text().contains("key `sends`") && e.text().contains("inlet 0: method `set` has no entry"),
        "{}",
        e
    );
}

/// A `variadic table` descriptor is parsed into its rows, the first the `inlets` / `outlets` lines, a `c:list` with no
/// length taken only in a row other than those lines.
#[test]
fn a_variadic_table_is_parsed_row_by_row() {
    let c = class("pfxpak");
    let l = |s: &str| Let::Control(Some(s.to_string()));
    let f = RowAtom::Float;
    let rows: Vec<(Vec<RowAtom>, usize, Vec<Let>)> = c
        .table
        .iter()
        .map(|r| (r.args.clone(), r.inlets.len(), r.outlets.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (vec![], 2, vec![l("list2")]),
            (vec![f, f], 2, vec![l("list2")]),
            (vec![f, f, f], 3, vec![l("list")]),
        ]
    );
    assert!(c
        .table
        .iter()
        .all(|r| r.inlets.iter().all(|i| *i == Let::Control(None))));
    // a class of `variadic none` has no row
    assert!(class("pfxsplit").table.is_empty());
}

/// An instance takes the row of as many creation atoms, floats and symbols where the row has them; its lets are the
/// descriptor's own lines only for a row that holds them.
#[test]
fn a_variadic_table_row_is_matched_by_the_creation_arguments() {
    let c = class("pfxpak");
    assert_eq!(c.table_row(&[]).map(|r| r.inlets.len()), Some(2));
    assert_eq!(
        c.table_row(&[num(5.0), num(-1.0)]).map(|r| r.args.len()),
        Some(2)
    );
    assert_eq!(
        c.table_row(&[num(0.0), num(0.0), num(9.0)])
            .map(|r| r.inlets.len()),
        Some(3)
    );
    assert_eq!(c.check_shape(&[]), Ok(()));
    assert_eq!(c.check_shape(&[num(7.0), num(8.0)]), Ok(()));
    // a symbol where the row has a float matches no row
    assert!(c.table_row(&[sym("f"), num(2.0)]).is_none());
    // a typed constructor is matched by the atoms up to its last type, the ones Pd hands it
    let typed = parse_descriptor(&with_line(
        &with_line(&text_of("pfxsplit"), "variadic", "variadic           table [-] in c c:float c:float out c:float c:float ; [1] in c c:float c:float out c:float c:float"),
        "sends",
        "sends              float=0:1,1:1",
    ))
    .expect("parses");
    assert_eq!(typed.check_shape(&[num(1.0)]), Ok(()));
    assert!(typed.check_shape(&[num(1.0), num(2.0)]).is_err());
    assert!(typed.check_shape(&[num(1.0), num(2.0), num(3.0)]).is_err());
}

/// An instance no row covers is refused naming its argument count and the rows, and so is one whose row has other lets
/// than the descriptor's lines.
#[test]
fn a_variadic_instance_off_the_table_or_off_the_lines_is_refused() {
    let c = class("pfxpak");
    assert_eq!(
        c.check_shape(&[num(1.0)]).map_err(Diag::into_text),
        Err(
            "creation arguments (1) are not covered by the descriptor of `pfxpak`: its `variadic` table has rows of 0, \
             2, 3 argument(s), and an instance no row matches is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
    assert_eq!(
        c.check_shape(&[sym("f"), num(1.0)]).map_err(Diag::into_text),
        Err(
            "creation arguments (2) are not covered by the descriptor of `pfxpak`: its `variadic` table has rows of 0, \
             2, 3 argument(s) (a row matches the floats and symbols, position by position), and an instance no row \
             matches is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
    assert_eq!(
        c.check_shape(&[num(1.0), num(2.0), num(3.0)]).map_err(Diag::into_text),
        Err(
            "creation arguments (3) give `pfxpak 1 2 3` the lets `in c c c out c:list` (a row of its descriptor's \
             `variadic` table): a C external with lets other than its `inlets` / `outlets` lines \
             (`in c c out c:list2`) is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
}

/// The reader refuses a table whose first row is not the `inlets` / `outlets` lines, two rows one instance would match,
/// a malformed row, and an unmeasured `c:list` on the `outlets` line.
#[test]
fn a_malformed_variadic_table_is_refused() {
    let t = text_of("pfxpak");
    let bad = |v: &str| {
        parse_descriptor(&with_line(
            &t,
            "variadic",
            &format!("variadic           {}", v),
        ))
        .expect_err("refused")
    };
    assert_eq!(
        bad("table [1 2 3] in c c c out c:list ; [-] in c c out c:list2").text(),
        "descriptor of `pfxpak`: key `variadic`: the first row's lets (`in c c c out c:list`) are not the `inlets` / \
         `outlets` lines (`in c c out c:list2`)"
    );
    assert_eq!(
        bad("table [-] in c c out c:list2 ; [4 5] in c c out c:list2 ; [1 2] in c c out c:list2").text(),
        "descriptor of `pfxpak`: key `variadic`: two rows take 2 creation argument(s) of the same kinds: an instance \
         would match both"
    );
    assert!(bad("table [] in c c out c:list2")
        .text()
        .contains("malformed table row `[] in c c out c:list2`"));
    assert!(bad("table [-] c c out c:list2")
        .text()
        .contains("malformed table row"));
    assert!(bad("table [-] in c c c:list2")
        .text()
        .contains("malformed table row"));
    assert!(bad("table [-] in c c out c:list0")
        .text()
        .contains("malformed list outlet `c:list0`"));
    assert!(bad("tables [-] in c c out c:list2")
        .text()
        .contains("only `none` and a `table`"));
    let e = parse_descriptor(&with_line(
        &with_line(&t, "outlets", "outlets            c:list"),
        "variadic",
        "variadic           table [-] in c c out c:list",
    ))
    .expect_err("refused");
    assert!(
        e.text()
            .contains("key `outlets`: malformed list outlet `c:list`"),
        "{}",
        e
    );
}

const PFXPAK_ROW: &str = "[* * *] in c c c out c:list3 heap 240 proxies 0=pfxpak-inlet:bang,float \
                          1=pfxpak-inlet:bang,float 2=pfxpak-inlet:bang,float sends 0:bang=0:1 0:float=0:1 \
                          1:bang=0:1 1:float=none 2:bang=0:1 2:float=none";

/// `pfxpak` with the table rows `rows` after its first, under the line `format <fmt>`.
fn pfxpak_rows(fmt: u32, rows: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&format!(
        "format             {}\n{}",
        fmt,
        with_line(
            &text_of("pfxpak"),
            "variadic",
            &format!("variadic           table [-] in c c out c:list2 ; {}", rows),
        )
    ))
}

/// A table row with parts builds a box of its own lets, with the heap, the proxies and the sends of the row; a `*` atom
/// takes a float and a symbol, a digit a float only, and a row without parts keeps the class's own numbers.
#[test]
fn a_table_row_with_parts_gives_a_box_its_lets_heap_and_proxies() {
    let c = pfxpak_rows(24, &format!("[1 2] in c c out c:list2 ; {}", PFXPAK_ROW)).expect("parses");
    assert_eq!(c.table[2].args, vec![RowAtom::Any; 3]);
    assert!(c.table[0].lets.is_none() && c.table[1].lets.is_none());
    for args in [
        [num(1.0), num(2.0), num(3.0)],
        [sym("a"), sym("b"), sym("c")],
        [num(1.0), sym("b"), num(-2.5)],
    ] {
        assert_eq!(c.check_shape(&args), Ok(()));
        let b = c.box_lets(&args);
        assert_eq!((b.inlets.len(), b.outlets.len()), (3, 1));
        assert_eq!(b.outlets[0].list_len(), Some(3));
        assert_eq!(b.proxies.len(), 3);
        assert_eq!(c.heap_ctor_bytes(&args), Ok(240));
        assert!(c.proxy(InletIdx::new(2), &args).is_some());
    }
    let two = [num(1.0), num(2.0)];
    assert_eq!(c.box_lets(&two).inlets.len(), 2);
    assert_eq!(c.heap_ctor_bytes(&two), Ok(160));
    assert!(c.proxy(InletIdx::new(2), &two).is_none());
    assert!(c.check_shape(&[sym("a"), num(2.0)]).is_err());
    assert_eq!(
        c.check_shape(&[num(1.0), num(2.0), num(3.0), num(4.0)])
            .map_err(Diag::into_text),
        Err(
            "creation arguments (4) are not covered by the descriptor of `pfxpak`: its `variadic` table has rows of 0, \
             2, 3 argument(s), and an instance no row matches is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
}

/// The reader refuses a row's parts or a `*` below format 24, two rows one box would match, parts on a row of the
/// class's own lets, and a row whose parts are missing, malformed or of another kind of class.
#[test]
fn a_malformed_table_row_with_parts_is_refused() {
    let bad = |fmt: u32, rows: &str| {
        pfxpak_rows(fmt, rows)
            .expect_err("refused")
            .text()
            .to_string()
    };
    for rows in [
        PFXPAK_ROW.to_string(),
        PFXPAK_ROW.replace("* * *", "1 2 3"),
        "[* *] in c c out c:list2".to_string(),
    ] {
        let e = bad(23, &rows);
        assert!(
            e.contains("is of format 24, and the descriptor declares format 23"),
            "{}",
            e
        );
    }
    let e = bad(24, &format!("{} ; [1 2 3] in c c c out c:list", PFXPAK_ROW));
    assert!(e.contains("two rows take 3 creation argument(s)"), "{}", e);
    for (from, to, want) in [
        (
            "in c c c out c:list3",
            "in c c out c:list2",
            "its lets are the `inlets` / `outlets` lines'",
        ),
        ("heap 240 ", "", "has no `heap`"),
        (
            "heap 240",
            "heap -1",
            "`heap -1`: `-1` is not a non-negative integer",
        ),
        (
            "in c c c out c:list3",
            "in s c c out c:list3",
            "its lets make a",
        ),
        (
            "c:list3 heap",
            "c:list0 heap",
            "malformed list outlet `c:list0`",
        ),
        ("2:bang=0:1 2:float=none", "2:bang=0:1", "`sends`:"),
        ("2:bang=0:1", "2:bang=1:1", "`sends`:"),
    ] {
        let row = PFXPAK_ROW.replace(from, to);
        assert_ne!(row, PFXPAK_ROW, "{}", from);
        let e = bad(24, &row);
        // proxies past the row's inlets are refused before its lets are compared
        let row_error =
            e.contains(want) || (to == "in c c out c:list2" && e.contains("`proxies`:"));
        assert!(row_error, "{} -> {}: {}", from, to, e);
    }
    let e = bad(
        24,
        "[1 2] in c c out c:list2 heap 160 proxies 0=pfxpak-inlet:bang 1=pfxpak-inlet:bang sends 0:bang=0:1 1:bang=0:1",
    );
    assert!(e.contains("whose heap is the class's"), "{}", e);
}

#[test]
fn a_multiout_line_parses_into_its_shapes() {
    let c = class("pfxmulti~");
    assert_eq!(
        c.multiout,
        Some(MultiOut {
            unconnected: Some(1),
            vunconnected: None,
            args: Some(1),
            methods: vec![("time".to_string(), 1)],
            arg_values: Vec::new(),
            values: Vec::new(),
            flag_atoms: Vec::new(),
        })
    );
    assert_eq!(class("pfxctor~").multiout, None);
    let mo = |v: &str| {
        parse_descriptor(&with_line(
            &text_of("pfxmulti~"),
            "multiout",
            &format!("multiout           {}", v),
        ))
        .map(|c| c.multiout)
    };
    assert_eq!(
        mo("m:time=0"),
        Ok(Some(MultiOut {
            unconnected: None,
            vunconnected: None,
            args: None,
            methods: vec![("time".to_string(), 0)],
            arg_values: Vec::new(),
            values: Vec::new(),
            flag_atoms: Vec::new(),
        }))
    );
    assert_eq!(
        mo("args=2"),
        Ok(Some(MultiOut {
            unconnected: None,
            vunconnected: None,
            args: Some(2),
            methods: Vec::new(),
            arg_values: Vec::new(),
            values: Vec::new(),
            flag_atoms: Vec::new(),
        }))
    );
}

#[test]
fn a_multiout_value_entry_parses_into_its_shapes() {
    let mo = |v: &str| {
        parse_descriptor(&with_line(
            &text_of("pfxmulti~"),
            "multiout",
            &format!("multiout           {}", v),
        ))
        .map(|c| c.multiout)
    };
    assert_eq!(
        mo("unconnected=1 args=1 arg0=1 arg2=3 m:time=1 v:time=1 v:set=2"),
        Ok(Some(MultiOut {
            unconnected: Some(1),
            vunconnected: None,
            args: Some(1),
            methods: vec![("time".to_string(), 1)],
            arg_values: vec![(0, 1), (2, 3)],
            values: vec![("time".to_string(), 1), ("set".to_string(), 2)],
            flag_atoms: Vec::new(),
        }))
    );
    assert_eq!(
        mo("v:time=1"),
        Ok(Some(MultiOut {
            unconnected: None,
            vunconnected: None,
            args: None,
            methods: Vec::new(),
            arg_values: Vec::new(),
            values: vec![("time".to_string(), 1)],
            flag_atoms: Vec::new(),
        }))
    );
    assert_eq!(
        mo("arg0=1"),
        Ok(Some(MultiOut {
            unconnected: None,
            vunconnected: None,
            args: None,
            methods: Vec::new(),
            arg_values: vec![(0, 1)],
            values: Vec::new(),
            flag_atoms: Vec::new(),
        }))
    );
}

#[test]
fn a_bad_multiout_value_entry_is_refused_naming_it() {
    for (v, want) in [
        ("arg0=x", "`arg0=x`: `x` is not a non-negative integer"),
        ("arg0=1 arg0=2", "`arg0=2`: `arg0` given twice"),
        (
            "argx=1",
            "`argx=1` is not `unconnected=<k>`, `vunconnected=<k>`, `args=<n>`, `arg<i>=<n>`",
        ),
        (
            "vunconnected=2 v:set=1",
            "`vunconnected=2`: want it first or after `unconnected`, naming a signal inlet",
        ),
        (
            "v:set=1 vunconnected=1",
            "`vunconnected=1`: want it first or after `unconnected`",
        ),
        (
            "vunconnected=1 unconnected=1 v:set=1",
            "`unconnected=1`: want it first",
        ),
        ("arg=1", "`arg=1` is not `unconnected=<k>`"),
        (
            "v:nosuch=1",
            "`v:nosuch=1`: `nosuch` is not a method of the class",
        ),
        (
            "v:time=1 v:time=2",
            "`v:time=2`: `time` is not a method of the class, or is listed twice",
        ),
        (
            "v:time=-1",
            "`v:time=-1`: `-1` is not a non-negative integer",
        ),
        (
            "unconnected=1",
            "no `args=<n>`, `arg<i>=<n>`, `m:<selector>=<n>` or `v:<selector>=<n>` entry",
        ),
    ] {
        let e = refused(
            "pfxmulti~",
            "multiout",
            &format!("multiout           {}", v),
        );
        assert!(
            e.contains("descriptor of `pfxmulti~`: key `multiout`") && e.contains(want),
            "{}: {}",
            v,
            e
        );
    }
}

#[test]
fn the_multiout_value_refusals_name_the_class_the_value_and_the_line() {
    let c = parse_descriptor(&with_line(
        &text_of("pfxmulti~"),
        "multiout",
        "multiout           arg0=1 v:set=1",
    ))
    .expect("a value line");
    let free = |_: usize| false;
    // a creation value of 1, a symbol or none is one channel; one above the bound is refused, before truncation
    assert_eq!(c.multiout_args_refusal(&[], &free), None);
    assert_eq!(c.multiout_args_refusal(&[num(1.0)], &free), None);
    assert_eq!(
        c.multiout_args_refusal(&[sym("-ch"), num(4.0)], &free),
        None
    );
    let e = c
        .multiout_args_refusal(&[num(4.0)], &free)
        .expect("four channels");
    assert!(
        e.contains(
            "`pfxmulti~ 4` has creation argument 0 of 4: Pd's `dsp` makes the output of `pfxmulti~` multichannel \
             for a value above 1 (its descriptor's `multiout` line), and pdlang's signals have one channel"
        ),
        "{}",
        e
    );
    assert!(c.multiout_args_refusal(&[num(1.5)], &free).is_some());
    // a method's first atom: a constant of 1 builds, one above is refused, a run-time one is refused
    assert_eq!(
        c.multiout_msg_refusal("set", &[Some(1.0)], &[], &free),
        None
    );
    assert_eq!(c.multiout_msg_refusal("set", &[], &[], &free), None);
    assert_eq!(
        c.multiout_msg_refusal("time", &[Some(4.0)], &[], &free),
        None
    );
    let e = c
        .multiout_msg_refusal("set", &[Some(2.0)], &[], &free)
        .expect("two channels");
    assert!(
        e.contains(
            "a `set` message of first atom 2 into `pfxmulti~`: Pd's `dsp` makes the output of `pfxmulti~` \
             multichannel after one whose first atom is above 1 (its descriptor's `multiout` line)"
        ),
        "{}",
        e
    );
    let e = c
        .multiout_msg_refusal("set", &[None], &[], &free)
        .expect("a run-time value");
    assert!(
        e.contains(
            "a `set` message whose first atom is a run-time value pdlang does not bound into `pfxmulti~`: Pd's \
             `dsp` makes the output of `pfxmulti~` multichannel after one whose first atom is above 1"
        ),
        "{}",
        e
    );
    // `unconnected` holds for the atom-count entries, `vunconnected` for the value ones
    let u = parse_descriptor(&with_line(
        &text_of("pfxmulti~"),
        "multiout",
        "multiout           unconnected=1 args=1 arg0=1 m:time=1 v:set=1",
    ))
    .expect("a value line");
    let into1 = |k: usize| k == 1;
    assert!(u
        .multiout_args_refusal(&[num(4.0), num(1.0)], &into1)
        .is_some_and(
            |e| e.contains("has creation argument 0 of 4") && e.contains("value above 1 (its")
        ));
    assert_eq!(
        u.multiout_msg_refusal("time", &[Some(1.0), Some(2.0)], &[], &into1),
        None
    );
    assert!(u
        .multiout_msg_refusal("set", &[None], &[], &into1)
        .is_some());
    let u = parse_descriptor(&with_line(
        &text_of("pfxmulti~"),
        "multiout",
        "multiout           unconnected=1 vunconnected=1 arg0=1 m:time=1 v:set=1",
    ))
    .expect("a value line");
    assert_eq!(
        u.multiout,
        Some(MultiOut {
            unconnected: Some(1),
            vunconnected: Some(1),
            args: None,
            methods: vec![("time".to_string(), 1)],
            arg_values: vec![(0, 1)],
            values: vec![("set".to_string(), 1)],
            flag_atoms: Vec::new(),
        })
    );
    assert_eq!(u.multiout_args_refusal(&[num(4.0)], &into1), None);
    assert_eq!(u.multiout_msg_refusal("set", &[None], &[], &into1), None);
    assert!(u
        .multiout_msg_refusal("set", &[None], &[], &free)
        .is_some_and(|e| e.contains("above 1 while no signal reaches its inlet 1")));
}

#[test]
fn a_bad_multiout_line_is_refused_naming_the_entry() {
    let bad = |v: &str| {
        refused(
            "pfxmulti~",
            "multiout",
            &format!("multiout           {}", v),
        )
    };
    for (v, want) in [
        ("args=x", "`args=x`: `x` is not a non-negative integer"),
        ("args=1 unconnected=1", "`unconnected=1`: want it first"),
        (
            "unconnected=2 args=1",
            "`unconnected=2`: want it first, naming a signal inlet",
        ),
        ("m:nosuch=1", "`nosuch` is not a method of the class"),
        (
            "m:time=1 m:time=2",
            "`time` is not a method of the class, or is listed twice",
        ),
        ("args=1 args=2", "`args` given twice"),
        (
            "unconnected=1",
            "no `args=<n>`, `arg<i>=<n>`, `m:<selector>=<n>`",
        ),
        (
            "chans=2",
            "`chans=2` is not `unconnected=<k>`, `vunconnected=<k>`, `args=<n>`",
        ),
        (
            "args",
            "`args` is not `unconnected=<k>`, `vunconnected=<k>`, `args=<n>`",
        ),
    ] {
        let e = bad(v);
        assert!(
            e.contains("descriptor of `pfxmulti~`: key `multiout`") && e.contains(want),
            "{}: {}",
            v,
            e
        );
    }
    let e = parse_descriptor(&format!(
        "{}multiout           args=1\n",
        text_of("pfxacos")
    ))
    .expect_err("a control class has no channels");
    assert!(
        e.text()
            .contains("key `multiout`: a class with no signal outlet"),
        "{}",
        e
    );
}

#[test]
fn the_multiout_refusals_name_the_class_the_shape_and_the_inlet() {
    let c = class("pfxmulti~");
    let free = |_: usize| false;
    let into1 = |k: usize| k == 1;
    let into0 = |k: usize| k == 0;
    assert_eq!(c.multiout_args_refusal(&[], &free), None);
    assert_eq!(c.multiout_args_refusal(&[num(10.0)], &free), None);
    assert_eq!(
        c.multiout_args_refusal(&[sym("-samps"), num(10.0)], &free),
        None
    );
    let e = c
        .multiout_args_refusal(&[num(10.0), num(20.0)], &free)
        .expect("two delay times");
    assert!(
        e.contains(
            "`pfxmulti~ 10 20` has 2 float creation arguments: Pd's `dsp` makes the output of `pfxmulti~` \
             multichannel for more than 1 while no signal reaches its inlet 1 (its descriptor's `multiout` line)"
        ),
        "{}",
        e
    );
    assert!(c
        .multiout_args_refusal(&[num(10.0), num(20.0)], &into0)
        .is_some());
    assert_eq!(
        c.multiout_args_refusal(&[num(10.0), num(20.0)], &into1),
        None
    );
    // a flag's value is a float atom too
    assert!(c
        .multiout_args_refusal(&[sym("-size"), num(100.0), num(10.0)], &free)
        .is_some());
    let k = |n: usize| vec![Some(10.0f32); n];
    assert_eq!(
        c.multiout_msg_refusal("time", &k(1), &[num(10.0)], &free),
        None
    );
    assert_eq!(
        c.multiout_msg_refusal("set", &k(2), &[num(10.0)], &free),
        None
    );
    // a run-time atom counts as one as well
    assert!(c
        .multiout_msg_refusal("time", &[None, None], &[num(10.0)], &free)
        .is_some());
    let e = c
        .multiout_msg_refusal("time", &k(3), &[num(10.0)], &free)
        .expect("three delay times");
    assert!(
        e.contains(
            "a `time` message of 3 atoms into `pfxmulti~ 10`: Pd's `dsp` makes the output of `pfxmulti~` \
             multichannel after one of more than 1 while no signal reaches its inlet 1"
        ),
        "{}",
        e
    );
    assert_eq!(
        c.multiout_msg_refusal("time", &k(3), &[num(10.0)], &into1),
        None
    );
    // a class without the line
    assert_eq!(
        class("pfxctor~").multiout_args_refusal(&[num(1.0), num(2.0)], &free),
        None
    );
}

#[test]
fn a_letvalues_line_parses_into_its_entries() {
    let c = class("pfxlets~");
    let below = |b: f64| LetRange {
        lo: None,
        hi: (b, false),
    };
    assert_eq!(
        c.letvalues,
        vec![
            LetValues {
                arg: 0,
                ranges: vec![below(2.0)]
            },
            LetValues {
                arg: 2,
                ranges: vec![
                    below(1.0),
                    LetRange {
                        lo: Some((2.0, true)),
                        hi: (3.0, false)
                    }
                ]
            }
        ]
    );
    assert!(class("pfxmulti~").letvalues.is_empty());
}

/// A flag `-<sel>` of a `v:<sel>` entry sets what the method does: one followed by a float above the entry's bound, or
/// by no float, is refused naming the entry; one of 1, another flag and a flag of no entry build.
#[test]
fn a_creation_flag_of_a_multiout_value_entry_is_refused_above_its_bound() {
    let c = parse_descriptor(&with_line(
        &text_of("pfxmulti~"),
        "multiout",
        "multiout           v:size=1",
    ))
    .expect("a value line");
    let free = |_: usize| false;
    for ok in [
        vec![sym("-size"), num(1.0)],
        vec![sym("-seed"), num(4.0)],
        vec![num(4.0), sym("-size"), num(0.5)],
        vec![sym("size"), num(4.0)],
    ] {
        assert_eq!(c.multiout_args_refusal(&ok, &free), None, "{:?}", ok);
    }
    let e = c
        .multiout_args_refusal(&[sym("-seed"), num(3.0), sym("-size"), num(2.0)], &free)
        .expect("two channels");
    assert!(
        e.contains(
            "`pfxmulti~ -seed 3 -size 2` has the flag `-size` with 2 after it at creation argument 2: it sets what a \
             `size` message does, and Pd's `dsp` makes the output of `pfxmulti~` multichannel after one whose first \
             atom is above 1 (its descriptor's `multiout` line, its `v:size` entry)"
        ),
        "{}",
        e
    );
    for bad in [
        vec![sym("-size")],
        vec![sym("-size"), sym("-seed"), num(1.0)],
    ] {
        let e = c.multiout_args_refusal(&bad, &free).expect("refused");
        assert!(e.contains("with no float after it"), "{}", e);
    }
}

/// A symbol at or before an atom a positional rule reads as a float is refused naming the rule; one past every such
/// atom, and any symbol of a class with no such rule, builds.
#[test]
fn a_symbol_where_a_positional_rule_reads_a_float_is_refused_naming_the_rule() {
    // `pfxlets~`: `letvalues` entries of atoms 0 and 2
    let lets = class("pfxlets~");
    assert_eq!(
        lets.symbol_args_refusal(&[num(1.0), num(0.0), num(1.0), sym("x")]),
        None
    );
    let e = lets
        .symbol_args_refusal(&[num(1.0), sym("x"), num(1.0)])
        .expect("refused");
    assert!(
        e.contains(
            "`pfxlets~ 1 x 1` has the symbol `x` at creation argument 1: its descriptor's `letvalues` entry `arg2` \
             reads a creation argument at or after it as a float, measured with float arguments only"
        ),
        "{}",
        e
    );
    // `pfxudeg~`: `inlet_scalars 1=arg0:1 2=arg1:24`
    let udeg = class("pfxudeg~");
    assert_eq!(
        udeg.symbol_args_refusal(&[num(1.0), num(2.0), sym("x")]),
        None
    );
    let e = udeg
        .symbol_args_refusal(&[sym("-x"), num(2.0)])
        .expect("refused");
    assert!(
        e.contains("`inlet_scalars` entry of inlet 1 (`arg0`)"),
        "{}",
        e
    );
    // `arglast`: a symbol anywhere
    let last = parse_descriptor(&with_line(
        &text_of("pfxudeg~"),
        "inlet_scalars",
        "inlet_scalars      1=arglast:0",
    ))
    .expect("an arglast line");
    let e = last
        .symbol_args_refusal(&[num(1.0), num(2.0), num(3.0), sym("x")])
        .expect("refused");
    assert!(
        e.contains("at creation argument 3") && e.contains("(`arglast`)"),
        "{}",
        e
    );
    // a `multiout` `arg<i>` entry
    let mo = parse_descriptor(&with_line(
        &text_of("pfxmulti~"),
        "multiout",
        "multiout           arg1=1",
    ))
    .expect("a value line");
    assert_eq!(
        mo.symbol_args_refusal(&[num(1.0), num(1.0), sym("x")]),
        None
    );
    let e = mo
        .symbol_args_refusal(&[sym("-x"), num(2.0)])
        .expect("refused");
    assert!(e.contains("`multiout` entry `arg1`"), "{}", e);
    // no positional rule: any symbol
    assert_eq!(
        class("pfxscale").symbol_args_refusal(&[sym("@classic"), num(1.0)]),
        None
    );
}

/// Every range form of a `letvalues` entry parses, is written back as the line wrote it and holds exactly its values.
#[test]
fn a_letvalues_range_holds_its_values() {
    let typed = |v: &str| format!("{}letvalues          {}\n", text_of("pfxaccum"), v);
    for (text, inside, outside) in [
        ("1", &[1.0][..], &[0.99, 1.01][..]),
        ("<2", &[-1e9, 0.0, 1.99][..], &[2.0, 2.5][..]),
        ("<=2", &[-5.0, 2.0][..], &[2.001, 3.0][..]),
        ("2..<3", &[2.0, 2.5, 2.99][..], &[1.99, 3.0][..]),
        ("2..<=3", &[2.0, 3.0][..], &[1.99, 3.01][..]),
        ("-1<..<3", &[-0.99, 2.99][..], &[-1.0, 3.0][..]),
        ("0.5<..<=1.5", &[0.51, 1.5][..], &[0.5, 1.51][..]),
        ("3..<=3", &[3.0][..], &[2.99, 3.01][..]),
    ] {
        let c = parse_descriptor(&typed(&format!("arg0={}", text)))
            .unwrap_or_else(|e| panic!("{}: {}", text, e));
        let r = &c.letvalues[0].ranges;
        assert_eq!(r.len(), 1, "{}", text);
        for x in inside {
            assert!(r[0].contains(*x), "{}: {}", text, x);
        }
        for x in outside {
            assert!(!r[0].contains(*x), "{}: {}", text, x);
        }
        let back = if text == "3..<=3" { "3" } else { text };
        assert_eq!(letvalues_text(&c.letvalues), format!("arg0={}", back));
    }
    let c = parse_descriptor(&typed("arg0=<1,1,2..<3,3<..<=4")).expect("four ranges");
    assert_eq!(c.letvalues[0].ranges.len(), 4);
    assert_eq!(
        ranges_words(&c.letvalues[0].ranges),
        "below 1, 1, from 2 to below 3 or above 3 and at most 4"
    );
}

#[test]
fn a_bad_letvalues_entry_is_refused_naming_it() {
    let not_range = |e: &str, r: &str| {
        format!(
            "`{}`: `{}` is not a value or a non-empty range (`<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b`, `a<..<=b`) \
             of finite numbers",
            e, r
        )
    };
    let mut cases: Vec<(&str, String)> = vec![
        (
            "argx=1",
            "`argx=1` is not `arg<i>=<range>[,<range>...]`".into(),
        ),
        ("arg0", "`arg0` is not `arg<i>=<range>[,<range>...]`".into()),
        (
            "args=1",
            "`args=1` is not `arg<i>=<range>[,<range>...]`".into(),
        ),
        (
            "arg1=1 arg0=1",
            "`arg0=1`: the entries are not ascending by argument, or one is listed twice".into(),
        ),
        (
            "arg0=1 arg0=2",
            "`arg0=2`: the entries are not ascending by argument, or one is listed twice".into(),
        ),
        (
            "arg0=1,1",
            "`arg0=1,1`: the range `1` is not above the one before it".into(),
        ),
        (
            "arg0=<2,1..<3",
            "`arg0=<2,1..<3`: the range `1..<3` is not above the one before it".into(),
        ),
        (
            "arg0=<=2,2..<3",
            "`arg0=<=2,2..<3`: the range `2..<3` is not above the one before it".into(),
        ),
        (
            "arg0=2..<3,<5",
            "`arg0=2..<3,<5`: the range `<5` is not above the one before it".into(),
        ),
    ];
    for (e, r) in [
        ("arg0=x", "x"),
        ("arg0=1,inf", "inf"),
        ("arg0=", ""),
        ("arg0=<", "<"),
        ("arg0=<=x", "<=x"),
        ("arg0=2..", "2.."),
        ("arg0=..<3", "..<3"),
        ("arg0=2..3", "2..3"),
        ("arg0=2..<inf", "2..<inf"),
        ("arg0=3..<2", "3..<2"),
        ("arg0=2..<2", "2..<2"),
        ("arg0=2<..<=2", "2<..<=2"),
        ("arg0=>2", ">2"),
    ] {
        cases.push((e, not_range(e, r)));
    }
    for (v, want) in &cases {
        let e = refused(
            "pfxlets~",
            "letvalues",
            &format!("letvalues          {}", v),
        );
        assert!(
            e.contains("descriptor of `pfxlets~`: key `letvalues`") && e.contains(want),
            "{}: {}",
            v,
            e
        );
    }
    let e = refused("pfxlets~", "letvalues", "letvalues");
    assert!(e.contains("key `letvalues`: has no value"), "{}", e);
    // a typed constructor: the entry names a float type it is handed
    let typed = format!("{}letvalues          arg1=1\n", text_of("pfxaccum"));
    let e = parse_descriptor(&typed).expect_err("past the types");
    assert!(
        e.text().contains("key `letvalues`: `arg1=1`: creation argument 1 is not a float the constructor is handed"),
        "{}",
        e
    );
    let typed = format!("{}letvalues          arg0=1\n", text_of("pfxaccum"));
    assert!(parse_descriptor(&typed).is_ok());
}

#[test]
fn a_creation_value_outside_a_letvalues_entry_is_refused_naming_it() {
    let c = class("pfxlets~");
    // no atom, a value in a range (Pd clips or truncates it to the lines' lets), an atom of no entry and a symbol at
    // or before an entry's atom (refused elsewhere: the ranges were measured with floats before it) pass
    for args in [
        vec![],
        vec![num(1.0)],
        vec![num(0.0)],
        vec![num(1.5)],
        vec![num(-3.0)],
        vec![num(1.0), num(7.0)],
        vec![num(1.0), num(7.0), num(2.0)],
        vec![num(1.0), num(7.0), num(2.5)],
        vec![num(1.0), num(7.0), num(0.5)],
        vec![num(1.0), num(7.0), num(-1.0)],
        vec![sym("-lin")],
        vec![sym("-lin"), num(4.0)],
        vec![num(1.0), sym("x"), num(4.0)],
        vec![num(1.0), num(0.5), sym("x")],
        // 1.99999999 is 2 as a 32-bit float (Pd's box), 1.9999999 not
        vec![num(1.9999999)],
    ] {
        assert_eq!(c.check_shape(&args), Ok(()), "{:?}", args);
    }
    let e = c.check_shape(&[num(2.0)]).expect_err("two channels");
    assert_eq!(
        e.text(),
        "`pfxlets~ 2` has creation argument 0 of 2: the constructor of `pfxlets~` makes other lets for it than its \
         `inlets` / `outlets` lines (`in s s s out s`), and its descriptor's `letvalues` line \
         (`arg0=<2 arg2=<1,2..<3`) lists only values below 2 there, so it is not lowered in libpd / pdlang mode"
    );
    // a value outside every range of its entry is refused; the first such entry is named
    for (args, want) in [
        (vec![num(2.5)], "creation argument 0 of 2.5"),
        (vec![num(1.99999999)], "creation argument 0 of 1.99999999"),
        (
            vec![num(1.0), num(1.0), num(3.0)],
            "creation argument 2 of 3: the constructor of `pfxlets~`",
        ),
        (
            vec![num(1.0), num(1.0), num(1.5)],
            "creation argument 2 of 1.5: the constructor of `pfxlets~`",
        ),
        (
            vec![num(4.0), num(1.0), num(3.0)],
            "creation argument 0 of 4",
        ),
    ] {
        let e = c
            .check_shape(&args)
            .expect_err("a value outside the ranges");
        assert!(e.text().contains(want), "{:?}: {}", args, e);
    }
    let e = c
        .check_shape(&[num(1.0), num(1.0), num(3.0)])
        .expect_err("three");
    assert!(
        e.text()
            .contains("lists only values below 1 or from 2 to below 3 there"),
        "{}",
        e
    );
}

/// `pfxmulti~` (methods `signal dsp clear size freeze set time`) with a `msgheap` line of `value` appended.
fn with_msgheap(value: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&format!(
        "{}msgheap            {}\n",
        text_of("pfxmulti~"),
        value
    ))
}

#[test]
fn a_msgheap_line_reads_each_kind_and_rule_form_in_the_order_of_the_methods() {
    let m = |selector: &str, rule: SizeRule, kind: MsgHeapKind, sr: bool| MsgHeap {
        selector: selector.to_string(),
        rule,
        kind,
        per_sample_rate: sr,
    };
    let c = with_msgheap(
        "set const 4112 each ; size arg0 * 768 + 1136 peak sr ; time count * 16 + 16 peak ; freeze arg1 * 8 each",
    )
    .unwrap();
    assert_eq!(
        c.msgheap,
        vec![
            m(
                "size",
                SizeRule::Affine {
                    arg: 0,
                    mul: 768,
                    add: 1136
                },
                MsgHeapKind::Peak,
                true
            ),
            m(
                "freeze",
                SizeRule::Affine {
                    arg: 1,
                    mul: 8,
                    add: 0
                },
                MsgHeapKind::Each,
                false
            ),
            m("set", SizeRule::Const(4112), MsgHeapKind::Each, false),
            m(
                "time",
                SizeRule::Count { mul: 16, add: 16 },
                MsgHeapKind::Peak,
                false
            ),
        ]
    );
    // the line changes nothing else: the box's heap is still the constructor's and `heap_msg`
    let plain = parse_descriptor(&text_of("pfxmulti~")).unwrap();
    assert!(plain.msgheap.is_empty());
    assert_eq!(
        c.instance_heap(&[]).unwrap(),
        plain.instance_heap(&[]).unwrap()
    );
    assert_eq!(
        ExtClass {
            msgheap: Vec::new(),
            ..c
        },
        plain
    );
}

#[test]
fn a_bad_msgheap_line_is_refused_naming_the_class_and_the_key() {
    let err = |value: &str| with_msgheap(value).unwrap_err().into_text();
    let pre = "descriptor of `pfxmulti~`: key `msgheap`: ";
    for (value, why) in [
        (
            "foo const 16 peak",
            "`foo const 16 peak`: `foo` is not one of the methods of the class",
        ),
        (
            "size const 16 peak ; size arg0 * 8 peak",
            "method `size` is listed twice",
        ),
        (
            "size arg0 * 8 + 64 grow",
            "`size arg0 * 8 + 64 grow`: the kind `grow` is not `peak` or `each`",
        ),
        (
            "size arg0 * 8 + 64",
            "`size arg0 * 8 + 64`: the kind `64` is not `peak` or `each`",
        ),
        (
            "size argx * 8 peak",
            "`size argx * 8 peak`: `argx` is not an argument reference `arg<i>`",
        ),
        (
            "size const 1.5 peak",
            "`size const 1.5 peak`: `1.5` is not an integer",
        ),
        (
            "size arg0 / 8 peak",
            "`size arg0 / 8 peak`: `arg0 / 8` is not a size rule (`const N`, `arg<i> * c`, `arg<i> * c + d`, `count * c` or `count * c + d`)",
        ),
        (
            "set const 4112 each sr",
            "`set const 4112 each sr`: `sr` scales an argument, and the rule has none",
        ),
        (
            "size peak",
            "malformed entry `size peak` (expected `<selector> <rule> peak|each [sr]`)",
        ),
        (
            "size const 16 peak ;",
            "malformed entry `` (expected `<selector> <rule> peak|each [sr]`)",
        ),
    ] {
        assert_eq!(err(value), format!("{}{}", pre, why), "{}", value);
    }
    // the key may not repeat
    let twice = format!(
        "{}msgheap            size const 16 peak\nmsgheap            set const 16 each\n",
        text_of("pfxmulti~")
    );
    assert_eq!(
        parse_descriptor(&twice).unwrap_err().into_text(),
        format!("{}repeated", pre)
    );
}

/// `pfxmulti~` with the heap rules `heap_ctor const <ctor>`, `heap_msg <msg>` and the `msgheap` line `value`.
fn heap_rules(ctor: u32, msg: u32, value: &str) -> ExtClass {
    let text = with_line(
        &with_line(
            &text_of("pfxmulti~"),
            "heap_ctor",
            &format!("heap_ctor          const {}", ctor),
        ),
        "heap_msg",
        &format!("heap_msg           {}", msg),
    );
    parse_descriptor(&format!("{}msgheap            {}\n", text, value)).unwrap()
}

/// A constant call of `selector` with the atoms `atoms`; `once`: it runs once (an `each` rule counts it).
fn call<'a>(selector: &'a str, atoms: &'a [f32], once: bool) -> MsgCall<'a> {
    MsgCall {
        selector,
        atoms,
        once,
    }
}

#[test]
fn a_peak_rule_gives_the_box_its_largest_message_and_never_less_than_the_constructor() {
    // `mov.avg~`'s rules: 864 from the constructor, `size n` 8 n + 64 bytes in all
    let c = heap_rules(864, 0, "size arg0 * 8 + 64 peak");
    let h = |calls: &[MsgCall]| c.box_heap(&[], calls, 96000).unwrap();
    assert_eq!(h(&[]), 864);
    assert_eq!(h(&[]), c.instance_heap(&[]).unwrap());
    // a shrinking size takes nothing past the constructor's heap
    assert_eq!(h(&[call("size", &[50.0], true)]), 864);
    assert_eq!(h(&[call("size", &[400.0], true)]), 3264);
    // the largest of every call, wherever it runs: a peak needs no count of the calls
    assert_eq!(
        h(&[
            call("size", &[400.0], false),
            call("size", &[1000.0], false),
            call("size", &[50.0], true)
        ]),
        8064
    );
    // an argument is rounded up, as the class's buffer of `(unsigned)f` samples is bounded by the next integer
    assert_eq!(h(&[call("size", &[399.2], true)]), 3264);
    // an argument the message lacks, a negative one or one not finite gives no size; another method adds nothing
    for atoms in [&[][..], &[-400.0], &[f32::NAN]] {
        assert_eq!(h(&[call("size", atoms, true)]), 864, "{:?}", atoms);
    }
    assert_eq!(h(&[call("freeze", &[1e6], true)]), 864);
    // `heap_msg` is added on top
    let m = heap_rules(864, 100, "size arg0 * 8 + 64 peak");
    assert_eq!(
        m.box_heap(&[], &[call("size", &[400.0], true)], 96000)
            .unwrap(),
        3364
    );
    // a size past 32 bits is an error naming the class, the method and the message
    let e = c
        .box_heap(&[], &[call("size", &[1e9], true)], 96000)
        .unwrap_err()
        .into_text();
    assert_eq!(
        e,
        "`pfxmulti~`: the heap rule `msgheap` of `size` cannot be evaluated for `size 1000000000`: the size 8000000064 is outside 0..=4294967295"
    );
}

#[test]
fn an_each_rule_counts_every_call_that_runs_once_and_no_other() {
    // `sequencer~`'s: every `set` keeps 4112 more bytes
    let c = heap_rules(4112, 0, "set const 4112 each");
    let h = |calls: &[MsgCall]| c.box_heap(&[], calls, 96000).unwrap();
    assert_eq!(h(&[call("set", &[5.0, 6.0, 7.0], true)]), 8224);
    assert_eq!(
        h(&[call("set", &[1.0], true), call("set", &[], true)]),
        12336
    );
    // a call whose number of runs is not known (a metro's) adds nothing
    assert_eq!(h(&[call("set", &[1.0], false)]), 4112);
    assert_eq!(
        h(&[call("set", &[1.0], false), call("set", &[1.0], true)]),
        8224
    );
}

#[test]
fn a_count_rule_reads_the_number_of_atoms() {
    // `limit`'s `list` rule, on a method of the fixture's: n atoms are 16 n + 16 bytes, past the 528 of its constructor,
    // with its 1024 of `heap_msg`
    let c = heap_rules(528, 1024, "time count * 16 + 16 peak");
    let h = |calls: &[MsgCall]| c.box_heap(&[], calls, 96000).unwrap();
    assert_eq!(h(&[call("time", &[0.0; 40], true)]), 1680);
    assert_eq!(h(&[call("time", &[0.5], true)]), 1552);
    assert_eq!(h(&[]), 1552);
}

#[test]
fn an_sr_rule_is_evaluated_at_the_maximum_sample_rate() {
    // `allpass.rev~`'s: `size <ms>` is two buffers of `ceil(ms * sr / 1000)` samples, measured at 48 kHz
    let c = heap_rules(1072, 0, "size arg0 * 768 + 1136 peak sr");
    let h = |ms: f32, sr: u32| c.box_heap(&[], &[call("size", &[ms], true)], sr).unwrap();
    assert_eq!(h(30.0, 48000), 24176);
    // at 96 kHz the argument is ceil(30 * 96000 / 48000) = 60: twice the samples
    assert_eq!(h(30.0, 96000), 47216);
    // at 44.1 kHz ceil(30 * 44100 / 48000) = 28
    assert_eq!(h(30.0, 44100), 28 * 768 + 1136);
    // the argument is rounded up before it is scaled
    assert_eq!(h(29.5, 48000), 24176);
    assert_eq!(h(0.5, 48000), 768 + 1136);
    assert_eq!(h(0.0, 48000), 1136);
}

/// The count `heap_bytes` is the heap the boxes need, given whole: by their arguments each box's heap rounded up to 16
/// and added, or the minimum passed in; 0 when none allocates.
#[test]
fn the_heap_count_is_the_box_heaps_rounded_to_16_added() {
    let c = heap_rules(864, 0, "size arg0 * 8 + 64 peak");
    let by_args = ExtClass::extrt_counts(&[(&c, &[]), (&c, &[])], ExtClass::EXTRT_NATIVE).unwrap();
    let by_heap =
        ExtClass::extrt_counts_with_heap(&[(&c, &[]), (&c, &[])], 2 * 864, ExtClass::EXTRT_NATIVE)
            .unwrap();
    assert_eq!(by_args, by_heap);
    assert_eq!(by_args.heap_bytes, 1728);
    let odd = heap_rules(872, 0, "size arg0 * 8 + 64 peak");
    let n = ExtClass::extrt_counts(&[(&odd, &[]), (&c, &[])], ExtClass::EXTRT_NATIVE).unwrap();
    assert_eq!(n.heap_bytes, 880 + 864);
    let none = ExtClass::extrt_counts_with_heap(&[(&c, &[])], 0, ExtClass::EXTRT_NATIVE).unwrap();
    assert_eq!(none.heap_bytes, 0);
}

/// `pfxmulti~` as a format-2 descriptor with `heap_ctor const <ctor>` and the `flags` line `value`.
fn with_flags(ctor: u32, value: &str) -> Result<ExtClass, Diag> {
    let text = with_line(
        &text_of("pfxmulti~"),
        "heap_ctor",
        &format!("heap_ctor          const {}", ctor),
    );
    parse_descriptor(&format!("format 2\n{}flags              {}\n", text, value))
}

#[test]
fn a_flags_line_reads_heap_refused_and_pair_entries_and_needs_format_2() {
    let c = with_flags(
        1024,
        "-size heap arg0 * 8 ; -eq heap arg0 * 512 + 1024 ; -n refused ; -dur heap arg0 * 384 + 80 sr ; \
         -size -eq pair 4 8 0 0",
    )
    .unwrap();
    let heap = |rule: SizeRule, sr: bool| FlagRule::Heap {
        rule,
        per_sample_rate: sr,
    };
    let flag = |f: &str, rule: FlagRule| CtorFlag {
        flag: f.to_string(),
        rule,
    };
    assert_eq!(
        c.flags,
        vec![
            flag(
                "-size",
                heap(
                    SizeRule::Affine {
                        arg: 0,
                        mul: 8,
                        add: 0
                    },
                    false
                )
            ),
            flag(
                "-eq",
                heap(
                    SizeRule::Affine {
                        arg: 0,
                        mul: 512,
                        add: 1024
                    },
                    false
                )
            ),
            flag("-n", FlagRule::Refused),
            flag(
                "-dur",
                heap(
                    SizeRule::Affine {
                        arg: 0,
                        mul: 384,
                        add: 80
                    },
                    true
                )
            ),
        ]
    );
    assert_eq!(
        c.flag_pairs,
        vec![FlagPair {
            flags: ["-size".to_string(), "-eq".to_string()],
            coef: [4, 8, 0, 0]
        }]
    );
    // the key is of format 2: a descriptor of format 1 (no `format` line) is refused
    let one = format!("{}flags              -n refused\n", text_of("pfxmulti~"));
    assert_eq!(
        parse_descriptor(&one).unwrap_err().into_text(),
        "descriptor of `pfxmulti~`: key `flags`: a key of format 2, in a descriptor of format 1"
    );
    // the line changes nothing else
    let plain = parse_descriptor(&text_of("pfxmulti~")).unwrap();
    assert!(plain.flags.is_empty() && plain.flag_pairs.is_empty());
}

#[test]
fn a_bad_flags_line_is_refused_naming_the_class_and_the_key() {
    let pre = "descriptor of `pfxmulti~`: key `flags`: ";
    for (value, why) in [
        (
            "size heap const 16",
            "`size heap const 16`: `size` is not a flag `-<word>`",
        ),
        (
            "- refused",
            "`- refused`: `-` is not a flag `-<word>`",
        ),
        ("-n refused ; -n refused", "flag `-n` is listed twice"),
        (
            "-n grows",
            "malformed entry `-n grows` (expected `<flag> heap <rule> [sr]`, `<flag> refused` or `<flag> <flag> pair A \
             B C D`)",
        ),
        (
            "-n heap",
            "malformed entry `-n heap` (expected `<flag> heap <rule> [sr]`, `<flag> refused` or `<flag> <flag> pair A \
             B C D`)",
        ),
        (
            "-n heap arg1 * 8",
            "`-n heap arg1 * 8`: a flag's rule is `const N` or reads `arg0`, the float after the flag",
        ),
        (
            "-n heap count * 8",
            "`-n heap count * 8`: a flag's rule is `const N` or reads `arg0`, the float after the flag",
        ),
        (
            "-n heap const 8 sr",
            "`-n heap const 8 sr`: `sr` scales an argument, and the rule has none",
        ),
        (
            "-a heap arg0 * 8 ; -a -b pair 1 2 3 4",
            "`-a -b pair 1 2 3 4`: `-b` has no `heap` entry before the pair",
        ),
        (
            "-a heap arg0 * 8 ; -b heap arg0 * 8 ; -a -b pair 1 2 x 4",
            "`-a -b pair 1 2 x 4`: `x` is not an integer",
        ),
        (
            "-a heap arg0 * 8 ; -b heap arg0 * 8 ; -a -b pair 1 2 3",
            "malformed entry `-a -b pair 1 2 3` (expected `<flag> heap <rule> [sr]`, `<flag> refused` or `<flag> \
             <flag> pair A B C D`)",
        ),
        (
            "-a heap arg0 * 8 ; -b heap arg0 * 8 ; -a -b pair 1 2 3 4 ; -b -a pair 1 2 3 4",
            "the pair `-b -a` is listed twice",
        ),
    ] {
        assert_eq!(
            with_flags(0, value).unwrap_err().into_text(),
            format!("{}{}", pre, why),
            "{}",
            value
        );
    }
}

#[test]
fn a_heap_flag_sizes_the_constructors_heap_by_its_float_and_a_float_only_box_keeps_heap_ctor() {
    let c = with_flags(1024, "-size heap arg0 * 8 ; -dur heap arg0 * 384 + 80 sr").unwrap();
    let h = |args: &[Arg], sr: u32| c.ctor_heap(args, sr).unwrap();
    // no flag, or floats only: `heap_ctor`, at any rate
    assert_eq!(h(&[], 96000), 1024);
    assert_eq!(h(&[num(1000.0), num(5.0)], 96000), 1024);
    // the flag's float, rounded up, never below `heap_ctor`
    assert_eq!(h(&[sym("-size"), num(1000.0)], 48000), 8000);
    assert_eq!(h(&[sym("-size"), num(999.5)], 48000), 8000);
    assert_eq!(h(&[sym("-size"), num(10.0)], 48000), 1024);
    assert_eq!(
        h(
            &[sym("-seed"), num(1.0), sym("-size"), num(1000.0), num(3.0)],
            48000
        ),
        8000
    );
    // a negative float reads no size: the class clamps it to its least, which `heap_ctor` holds
    assert_eq!(h(&[sym("-size"), num(-5.0)], 48000), 1024);
    // given twice, the larger float
    assert_eq!(
        h(
            &[sym("-size"), num(200.0), sym("-size"), num(1000.0)],
            48000
        ),
        8000
    );
    // `sr`: the duration's samples grow with the rate
    assert_eq!(h(&[sym("-dur"), num(1000.0)], 48000), 384080);
    assert_eq!(h(&[sym("-dur"), num(1000.0)], 96000), 768080);
    // the box's heap counts it, `heap_msg` added, at the build's rate
    assert_eq!(
        c.box_heap(&[sym("-dur"), num(1000.0)], &[], 96000).unwrap(),
        768080
    );
    assert_eq!(c.instance_heap(&[sym("-size"), num(1000.0)]).unwrap(), 8000);
    assert_eq!(
        c.heap_ctor_bytes(&[sym("-dur"), num(1000.0)]).unwrap(),
        384080
    );
    // a flag with no float after it is a form the generator did not measure
    for args in [vec![sym("-size")], vec![sym("-size"), sym("-eq"), num(1.0)]] {
        assert_eq!(
            c.ctor_heap(&args, 48000).unwrap_err().into_text(),
            format!(
                "`pfxmulti~ {}` has the flag `-size` with no float after it at creation argument 0: the heap of \
                 `pfxmulti~` was measured with `-size <float>` only (its descriptor's `flags` line), so it is not \
                 lowered in libpd / pdlang mode",
                if args.len() == 1 { "-size" } else { "-size -eq 1" }
            )
        );
    }
    assert_eq!(
        c.ctor_heap(&[sym("-size"), num(1e10)], 48000)
            .unwrap_err()
            .into_text(),
        "`pfxmulti~`: the heap rule of the flag `-size` (its descriptor's `flags` line) cannot be evaluated for \
         `pfxmulti~ -size 10000000000`: the size 80000000000 is outside 0..=4294967295"
    );
}

#[test]
fn two_heap_flags_take_their_pair_rule_and_without_one_are_refused() {
    let c = with_flags(
        1024,
        "-size heap arg0 * 8 ; -eq heap arg0 * 512 + 1024 ; -u heap arg0 * 2 ; -size -eq pair 4 8 0 0",
    )
    .unwrap();
    let args =
        |a: &[(&str, f64)]| -> Vec<Arg> { a.iter().flat_map(|(f, v)| [sym(f), num(*v)]).collect() };
    // `rand.hist -seed 1 -size 1000 -eq 1`: 4 * 1000 * 1 + 8 * 1000
    assert_eq!(
        c.ctor_heap(
            &args(&[("-seed", 1.0), ("-size", 1000.0), ("-eq", 1.0)]),
            48000
        ),
        Ok(12000)
    );
    // either order; a single flag keeps its own rule, which also bounds the pair (`-eq 2` alone, at the default size,
    // takes 2048 bytes, more than the pair's 1600 at size 100)
    assert_eq!(
        c.ctor_heap(&args(&[("-eq", 1.0), ("-size", 300.0)]), 48000),
        Ok(3600)
    );
    assert_eq!(
        c.ctor_heap(&args(&[("-eq", 2.0), ("-size", 100.0)]), 48000),
        Ok(2048)
    );
    assert_eq!(c.ctor_heap(&args(&[("-eq", 1.0)]), 48000), Ok(1536));
    // never below a single flag's rule or `heap_ctor`
    assert_eq!(
        c.ctor_heap(&args(&[("-size", 10.0), ("-eq", 1.0)]), 48000),
        Ok(1536)
    );
    let refused = |a: &[(&str, f64)]| c.ctor_heap(&args(a), 48000).unwrap_err().into_text();
    assert_eq!(
        refused(&[("-size", 100.0), ("-u", 1.0)]),
        "`pfxmulti~ -size 100 -u 1` has the flags `-size` and `-u`, which each size the heap of `pfxmulti~`, and its \
         descriptor's `flags` line measured them one at a time, so it is not lowered in libpd / pdlang mode"
    );
    assert_eq!(
        refused(&[("-size", 100.0), ("-eq", 1.0), ("-u", 1.0)]),
        "`pfxmulti~ -size 100 -eq 1 -u 1` has the flags `-size`, `-eq` and `-u`, which each size the heap of \
         `pfxmulti~`, and its descriptor's `flags` line measured at most two together, so it is not lowered in libpd / \
         pdlang mode"
    );
}

#[test]
fn a_refused_flag_is_refused_by_name_wherever_it_is_and_a_sizing_flag_is_not() {
    let c = with_flags(0, "-n refused ; -size heap arg0 * 8").unwrap();
    assert_eq!(
        c.symbol_args_refusal(&[sym("-seed"), num(1.0), sym("-n"), num(3.0), num(0.0), num(10.0)]),
        Some(
            "`pfxmulti~ -seed 1 -n 3 0 10` has the flag `-n` at creation argument 2: with it the constructor of \
             `pfxmulti~` makes other lets, or its outlets send other messages, than its descriptor's `inlets` / \
             `outlets` lines hold (its `flags` line), so it is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
    assert!(c.symbol_args_refusal(&[sym("-n")]).is_some());
    assert_eq!(c.symbol_args_refusal(&[sym("-size"), num(3.0)]), None);
    assert_eq!(c.symbol_args_refusal(&[sym("-seed"), num(3.0)]), None);
}

/// `pfxmulti~` as a format-3 descriptor with `heap_ctor const <ctor>`, the `heap_args` line `value` and, when `flags`
/// is not empty, that `flags` line.
fn with_heap_args(ctor: u32, value: &str, flags: &str) -> Result<ExtClass, Diag> {
    let text = with_line(
        &text_of("pfxmulti~"),
        "heap_ctor",
        &format!("heap_ctor          const {}", ctor),
    );
    let flags = if flags.is_empty() {
        String::new()
    } else {
        format!("flags              {}\n", flags)
    };
    parse_descriptor(&format!(
        "format 3\n{}{}heap_args          {}\n",
        text, flags, value
    ))
}

#[test]
fn a_heap_args_line_reads_its_entries_and_needs_format_3() {
    let c = with_heap_args(
        864,
        "arg0 heap arg0 * 8 + 72 ; arg1 upto 5000 heap const 10288 ; arg2 heap arg2 * 768 + 96 sr",
        "",
    )
    .unwrap();
    assert_eq!(
        c.heap_args,
        vec![
            ArgHeap {
                arg: 0,
                upto: None,
                rule: SizeRule::Affine {
                    arg: 0,
                    mul: 8,
                    add: 72
                },
                per_sample_rate: false
            },
            ArgHeap {
                arg: 1,
                upto: Some(5000),
                rule: SizeRule::Const(10288),
                per_sample_rate: false
            },
            ArgHeap {
                arg: 2,
                upto: None,
                rule: SizeRule::Affine {
                    arg: 2,
                    mul: 768,
                    add: 96
                },
                per_sample_rate: true
            },
        ]
    );
    // the key is of format 3: a descriptor of format 2 is refused
    let two = format!(
        "format 2\n{}heap_args          arg0 heap const 16\n",
        text_of("pfxmulti~")
    );
    assert_eq!(
        parse_descriptor(&two).unwrap_err().into_text(),
        "descriptor of `pfxmulti~`: key `heap_args`: a key of format 3, in a descriptor of format 2"
    );
    // the line changes nothing else
    assert!(parse_descriptor(&text_of("pfxmulti~"))
        .unwrap()
        .heap_args
        .is_empty());
}

#[test]
fn a_bad_heap_args_line_is_refused_naming_the_class_and_the_key() {
    let pre = "descriptor of `pfxmulti~`: key `heap_args`: ";
    let shape = "(expected `arg<i> [upto V] heap <rule> [sr]`)";
    for (value, why) in [
        ("x heap const 16", format!("malformed entry `x heap const 16` {}", shape)),
        ("arg0 const 16", format!("malformed entry `arg0 const 16` {}", shape)),
        ("arg0 heap", format!("malformed entry `arg0 heap` {}", shape)),
        (
            "arg0 upto heap const 1",
            "`arg0 upto heap const 1`: `heap` is not a non-negative integer".to_string(),
        ),
        (
            "arg0 upto -3 heap const 1",
            "`arg0 upto -3 heap const 1`: `-3` is not a non-negative integer".to_string(),
        ),
        (
            "arg0 heap const 16 sr",
            "`arg0 heap const 16 sr`: `sr` scales an argument, and the rule has none".to_string(),
        ),
        (
            "arg1 heap arg0 * 8",
            "`arg1 heap arg0 * 8`: the rule is `const N` or reads `arg1`, the entry's atom, with a slope of 0 or more"
                .to_string(),
        ),
        (
            "arg0 heap arg0 * -8 + 100",
            "`arg0 heap arg0 * -8 + 100`: the rule is `const N` or reads `arg0`, the entry's atom, with a slope of 0 \
             or more"
                .to_string(),
        ),
        (
            "arg0 heap count * 8",
            "`arg0 heap count * 8`: the rule is `const N` or reads `arg0`, the entry's atom, with a slope of 0 or more"
                .to_string(),
        ),
        (
            "arg1 heap const 8 ; arg0 heap const 16",
            "`arg0 heap const 16`: the entries are ascending by atom, each atom once".to_string(),
        ),
        (
            "arg0 heap const 8 ; arg0 heap const 16",
            "`arg0 heap const 16`: the entries are ascending by atom, each atom once".to_string(),
        ),
    ] {
        assert_eq!(
            with_heap_args(0, value, "").unwrap_err().into_text(),
            format!("{}{}", pre, why),
            "{}",
            value
        );
    }
}

#[test]
fn a_sizing_creation_atom_takes_its_rule_at_its_largest_float_and_past_upto_is_refused() {
    let c = with_heap_args(864, "arg0 heap arg0 * 8 + 72", "-size heap arg0 * 8 + 64").unwrap();
    let h = |args: &[Arg], sr: u32| c.ctor_heap(args, sr).unwrap();
    // no atom, a small one or a negative one: `heap_ctor`
    assert_eq!(h(&[], 96000), 864);
    assert_eq!(h(&[num(10.0)], 48000), 864);
    assert_eq!(h(&[num(-5000.0)], 48000), 864);
    // the atom sizes the heap, rounded up, at any rate (no `sr`)
    assert_eq!(h(&[num(5000.0)], 48000), 40072);
    assert_eq!(h(&[num(4999.5)], 96000), 40072);
    // the largest float from the entry's atom on: a later float the class takes as the size, or one after a flag
    assert_eq!(h(&[num(10.0), num(5000.0)], 48000), 40072);
    assert_eq!(h(&[sym("-size"), num(2000.0), num(5000.0)], 48000), 40072);
    assert_eq!(h(&[sym("-size"), num(6000.0), num(50.0)], 48000), 48072);
    // the box's heap counts it
    assert_eq!(c.instance_heap(&[num(5000.0)]).unwrap(), 40072);
    assert_eq!(c.heap_ctor_bytes(&[num(5000.0)]).unwrap(), 40072);
    // `sr`: the duration's samples grow with the rate; an entry past atom 0 reads from its own position on
    let d = with_heap_args(768080, "arg1 heap arg1 * 768 + 96 sr", "").unwrap();
    assert_eq!(d.ctor_heap(&[num(0.0), num(2000.0)], 48000), Ok(1536096));
    assert_eq!(d.ctor_heap(&[num(0.0), num(2000.0)], 96000), Ok(3072096));
    assert_eq!(d.ctor_heap(&[num(3000.0), num(10.0)], 48000), Ok(768080));
    // `upto`: a larger atom is refused by name
    let u = with_heap_args(8304, "arg0 upto 100000 heap const 10288", "").unwrap();
    assert_eq!(u.ctor_heap(&[num(100000.0)], 48000), Ok(10288));
    assert_eq!(u.ctor_heap(&[], 48000), Ok(8304));
    assert_eq!(
        u.ctor_heap(&[num(3.0), num(100001.0)], 48000)
            .unwrap_err()
            .into_text(),
        "`pfxmulti~ 3 100001`: creation argument 1 (100001) sizes the heap of `pfxmulti~`, which its descriptor's \
         `heap_args` line measured from 0 to 100000 at creation argument 0 on, so it is not lowered in libpd / pdlang \
         mode"
    );
    // a size past 32 bits is refused naming the line
    assert_eq!(
        c.ctor_heap(&[num(1e10)], 48000).unwrap_err().into_text(),
        "`pfxmulti~`: the heap rule of creation argument 0 (its descriptor's `heap_args` line) cannot be evaluated \
         for `pfxmulti~ 10000000000`: the size 80000000072 is outside 0..=4294967295"
    );
}

/// `pfxmulti~` as a format-4 descriptor with `heap_ctor const <ctor>`, the `heap_sr` line `value` and, when `heap_args`
/// is not empty, that `heap_args` line.
fn with_heap_sr(ctor: u32, value: &str, heap_args: &str) -> Result<ExtClass, Diag> {
    let text = with_line(
        &text_of("pfxmulti~"),
        "heap_ctor",
        &format!("heap_ctor          const {}", ctor),
    );
    let heap_args = if heap_args.is_empty() {
        String::new()
    } else {
        format!("heap_args          {}\n", heap_args)
    };
    parse_descriptor(&format!(
        "format 4\n{}{}heap_sr            {}\n",
        text, heap_args, value
    ))
}

#[test]
fn a_heap_sr_line_grows_the_constructors_heap_with_the_rate_above_48_khz() {
    let c = with_heap_sr(768080, "768000", "").unwrap();
    assert_eq!(c.heap_sr, 768000);
    let h = |args: &[Arg], sr: u32| c.ctor_heap(args, sr).unwrap();
    assert_eq!(h(&[], 48000), 768080);
    assert_eq!(h(&[], 96000), 1536080);
    assert_eq!(h(&[], 192000), 3072080);
    // below the measured rate the 48 kHz heap is kept, an upper bound
    assert_eq!(h(&[], 44100), 768080);
    // rounded up: 768000 * 1 / 48000 bytes per Hz
    assert_eq!(h(&[], 48001), 768096);
    assert_eq!(c.heap_ctor_bytes(&[]).unwrap(), 768080);
    assert_eq!(
        c.instance_heap_at(&[], 96000).unwrap(),
        1536080 + u64::from(c.heap_msg)
    );
    // a sizing atom's rule still wins where it is larger, and the grown `heap_ctor` where that is
    let d = with_heap_sr(768080, "768000", "arg1 heap arg1 * 768 + 96 sr").unwrap();
    assert_eq!(d.ctor_heap(&[num(0.0), num(2000.0)], 96000), Ok(3072096));
    assert_eq!(d.ctor_heap(&[num(0.0), num(2000.0)], 48000), Ok(1536096));
    assert_eq!(d.ctor_heap(&[num(0.0), num(10.0)], 96000), Ok(1536080));
    // no line: the heap does not move with the rate
    let n = parse_descriptor(&text_of("pfxmulti~")).unwrap();
    assert_eq!(n.heap_sr, 0);
    assert_eq!(n.ctor_heap(&[], 192000), n.ctor_heap(&[], 48000));
}

#[test]
fn a_heap_sr_line_needs_format_4_and_a_non_negative_integer() {
    let pre = "descriptor of `pfxmulti~`: key `heap_sr`: ";
    for (value, why) in [
        ("1.5", "`1.5` is not a non-negative integer"),
        ("-16", "`-16` is not a non-negative integer"),
        ("sr", "`sr` is not a non-negative integer"),
    ] {
        assert_eq!(
            with_heap_sr(16, value, "").unwrap_err().into_text(),
            format!("{}{}", pre, why),
            "{}",
            value
        );
    }
    let three = format!(
        "format 3\n{}heap_sr            768000\n",
        text_of("pfxmulti~")
    );
    assert_eq!(
        parse_descriptor(&three).unwrap_err().into_text(),
        format!("{}a key of format 4, in a descriptor of format 3", pre)
    );
    // a heap past 32 bits at the rate is refused naming the key
    let big = with_heap_sr(16, "4294967295", "").unwrap();
    assert_eq!(
        big.ctor_heap(&[], 96000).unwrap_err().into_text(),
        "`pfxmulti~`: the heap rule `heap_ctor` with `heap_sr` gives 4294967311 bytes for `pfxmulti~` at 96000 Hz, \
         outside 0..=4294967295"
    );
}

// ---------------------------------------------------------------------------------------------
// A class that reads a Pd table it names at creation (the `tables` line).
// ---------------------------------------------------------------------------------------------

/// Load the descriptor of `pfxtabr~` (ELSE's `tabreader~` shape: one signal inlet and outlet, a `set` and a `channel`
/// method, `tables creation`), once per process.
fn load_tabr() -> &'static ExtClass {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_tabr_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = format!(
            "format             5\nclass              pfxtabr~\nsetup              pfxtabr_tilde_setup\n\
             library            else 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             s\n\
             outlets            s\nmethods            signal dsp(!) set(s) channel(f) none()\n\
             size               96\nheap_ctor          const 96\nheap_msg           0\nclocks             0\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\ntables             creation ch\n",
            sha = "0".repeat(64)
        );
        std::fs::write(d.join("pfxtabr~.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxtabr~"]).expect("loads");
    });
    class("pfxtabr~")
}

/// A `tables` class of channel 0 shaped as ELSE's `wavetable~`: a float after the name is its frequency, `table` and
/// `set` (a list of two floats) its symbol and list methods, and `-mc` a flag of frequencies.
fn load_wt() -> &'static ExtClass {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_wt_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = format!(
            "format             5\nclass              pfxwt~\nsetup              pfxwt_tilde_setup\n\
             library            else 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             s s\n\
             outlets            s\nmethods            list signal dsp(!) set(g) table(s) n(f) lin()\n\
             size               96\nheap_ctor          const 96\nheap_msg           0\nclocks             0\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
             multiout           unconnected=0 m:list=1 f:-mc=1\ntables             creation\n",
            sha = "0".repeat(64)
        );
        std::fs::write(d.join("pfxwt~.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxwt~"]).expect("loads");
    });
    class("pfxwt~")
}

#[test]
fn a_channel_0_class_reads_its_name_alone_and_a_float_after_it_is_no_channel() {
    let c = load_wt();
    assert!(c.tables && !c.table_channel);
    assert!(load_tabr().table_channel);
    let n = |a: Vec<Arg>| c.table_names(&a);
    let v = |s: &[&str]| Some(s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(n(vec![]), None);
    assert_eq!(n(vec![num(220.0)]), None);
    assert_eq!(n(vec![sym("t")]), v(&["t", "0-t"]));
    // `wavetable~ t 220 0.25`: its frequency and phase, not channel 220
    assert_eq!(n(vec![sym("t"), num(220.0), num(0.25)]), v(&["t", "0-t"]));
    // a flag and its float before the name (`-n 4 t`), and `-ch`, which this class does not take
    assert_eq!(n(vec![sym("-n"), num(4.0), sym("t")]), v(&["t", "0-t"]));
    assert_eq!(n(vec![sym("-ch"), num(3.0), sym("t")]), v(&["t", "0-t"]));
    assert_eq!(n(vec![sym("-lin"), sym("t"), num(2.0)]), v(&["t", "0-t"]));
}

#[test]
fn the_messages_that_rename_a_table_are_its_symbol_methods_and_channel_with_ch() {
    let w = load_wt();
    assert!(w.renames_table("table"));
    assert!(!w.renames_table("set"));
    assert!(!w.renames_table("channel"));
    assert!(!w.renames_table("n"));
    assert!(!w.renames_table("lin"));
    let t = load_tabr();
    assert!(t.renames_table("set"));
    assert!(t.renames_table("channel"));
    assert!(!t.renames_table("none"));
    assert!(!class("pfxmulti~").renames_table("set"));
}

#[test]
fn a_method_whose_c_function_reads_an_argument_pd_does_not_pass_is_refused_by_class_and_selector() {
    let mut c = load_wt().clone();
    assert_eq!(c.undefined_arg_refusal("pfxwt~", "n"), None);
    c.setup = "wt2d_tilde_setup".to_string();
    let why = c.undefined_arg_refusal("wt2d~", "n").expect("refused");
    assert!(
        why.starts_with("a `n` message into `wt2d~` calls a C function that reads two floats"),
        "{}",
        why
    );
    assert_eq!(c.undefined_arg_refusal("wt2d~", "lin"), None);
    c.library = c.library.replacen("else", "cyclone", 1);
    assert_eq!(c.undefined_arg_refusal("wt2d~", "n"), None);
}

#[test]
fn a_flag_of_floats_past_its_multiout_entry_is_refused_naming_it() {
    let c = load_wt();
    assert_eq!(
        c.multiout.as_ref().map(|m| m.flag_atoms.clone()),
        Some(vec![("-mc".to_string(), 1)])
    );
    let free = |_: usize| false;
    let into0 = |k: usize| k == 0;
    let args = |a: &[&str]| {
        a.iter()
            .map(|s| s.parse::<f64>().map_or_else(|_| sym(s), num))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        c.multiout_args_refusal(&args(&["t", "-mc", "220"]), &free),
        None
    );
    assert_eq!(
        c.multiout_args_refusal(&args(&["t", "220", "0.5"]), &free),
        None
    );
    let e = c
        .multiout_args_refusal(&args(&["-mc", "220", "330", "t"]), &free)
        .expect("two channels");
    assert!(
        e.contains(
            "`pfxwt~ -mc 220 330 t` has the flag `-mc` with 2 floats after it at creation argument 0: Pd's `dsp` \
             makes the output of `pfxwt~` multichannel for more than 1 while no signal reaches its inlet 0 (its \
             descriptor's `multiout` line, its `f:-mc` entry)"
        ),
        "{}",
        e
    );
    assert_eq!(
        c.multiout_args_refusal(&args(&["-mc", "220", "330", "t"]), &into0),
        None
    );
    let bad = |v: &str| {
        parse_descriptor(&with_line(
            &text_of("pfxmulti~"),
            "multiout",
            &format!("multiout           {}", v),
        ))
        .unwrap_err()
        .into_text()
    };
    assert!(bad("f:mc=1").contains("is not a flag"), "{}", bad("f:mc=1"));
    assert!(
        bad("f:-mc=1 f:-mc=2").contains("listed twice"),
        "{}",
        bad("f:-mc=1 f:-mc=2")
    );
}

#[test]
fn a_tables_line_is_creation_or_refused_and_only_from_format_5() {
    let c = load_tabr();
    assert!(c.tables);
    assert!(!class("pfxmulti~").tables);
    let text = text_of("pfxmulti~").replace("variadic", "tables             creation\nvariadic");
    let five = format!("format 5\n{}", text);
    assert!(parse_descriptor(&five).expect("format 5 parses").tables);
    let ch = parse_descriptor(&five.replace(
        "tables             creation",
        "tables             creation ch",
    ))
    .expect("`creation ch` parses");
    assert!(ch.tables && ch.table_channel);
    assert!(parse_descriptor(&five.replace(
        "tables             creation",
        "tables             creation chan"
    ))
    .is_err());
    let bad =
        parse_descriptor(&five.replace("tables             creation", "tables             always"))
            .unwrap_err()
            .into_text();
    assert!(bad.contains("tables"), "{}", bad);
    let four = parse_descriptor(&format!("format 4\n{}", text))
        .unwrap_err()
        .into_text();
    assert!(four.contains("a key of format 5"), "{}", four);
}

#[test]
fn the_table_names_are_buffer_cs_name_and_channel() {
    let c = load_tabr();
    let n = |a: Vec<Arg>| c.table_names(&a);
    let v = |s: &[&str]| Some(s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(n(vec![]), None);
    assert_eq!(n(vec![sym("-none")]), None);
    assert_eq!(n(vec![sym("t")]), v(&["t", "0-t"]));
    assert_eq!(n(vec![sym("-cubic"), sym("t")]), v(&["t", "0-t"]));
    assert_eq!(n(vec![sym("-ch"), num(3.0), sym("t")]), v(&["2-t"]));
    assert_eq!(n(vec![sym("t"), num(2.0)]), v(&["1-t"]));
    assert_eq!(n(vec![sym("t"), num(0.0)]), v(&["t", "0-t"]));
    assert_eq!(n(vec![sym("t"), num(1e9)]), v(&["4095-t"]));
    // a symbol after the name is not a second name
    assert_eq!(n(vec![sym("t"), sym("u")]), v(&["t", "0-t"]));
    assert_eq!(class("pfxmulti~").table_names(&[sym("t")]), None);
}

#[test]
fn the_table_pool_bytes_are_the_record_and_on_64_bit_a_word_copy() {
    assert_eq!(ExtClass::table_obj_bytes(&[], ExtrtTarget::Native), 0);
    assert_eq!(
        ExtClass::table_obj_bytes(&[16], ExtrtTarget::Native),
        32 + 128
    );
    assert_eq!(
        ExtClass::table_obj_bytes(&[3, 1], ExtrtTarget::Native),
        32 + 32 + 32 + 16
    );
    assert_eq!(
        ExtClass::table_obj_bytes(&[16, 1000], ExtrtTarget::Wasm32),
        32
    );
    assert_eq!(ExtClass::table_obj_bytes(&[16], ExtrtTarget::Thumbv7em), 16);
}

/// The tables of the patch `body` (after the canvas line) as [`ExtClass::patch_tables`] reads them, or its refusal.
fn tables_of(tag: &str, body: &str) -> Result<Vec<(String, Vec<f32>)>, String> {
    Ok(table_order(tag, body, &[])?
        .into_iter()
        .map(|t| (t.name, t.points))
        .collect())
}

/// [`ExtClass::patch_tables`] of the patch `body` (after the canvas line) beside the abstraction files `files`.
fn table_order(
    tag: &str,
    body: &str,
    files: &[(&str, &str)],
) -> Result<Vec<super::ExtTable>, String> {
    load_tabr();
    let p = desugared(&format!("tabr_{}", tag), &format!("{}{}", H, body), files);
    let boxes = super::super::ext_q::ext_boxes(&p).map_err(|e| e.into_text())?;
    ExtClass::patch_tables(&p, &boxes).map_err(|e| e.into_text())
}

const ARR: &str = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tb 4 float 3;\n#A 0 1 2 3 4;\n\
                   #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 10 10 graph;\n";

#[test]
fn a_reader_of_a_table_of_the_patch_gets_its_saved_points() {
    let t = tables_of(
        "ok",
        &format!(
            "{}#X obj 10 200 pfxtabr~ tb;\n#X obj 10 230 pfxtabr~ -none tb;\n",
            ARR
        ),
    )
    .expect("builds");
    assert_eq!(t, vec![("tb".to_string(), vec![1.0, 2.0, 3.0, 4.0])]);
    let none = tables_of("none", "#X obj 10 200 pfxtabr~ -none;\n").expect("builds");
    assert!(none.is_empty());
}

#[test]
fn a_table_the_patch_lacks_or_writes_is_refused_by_name() {
    let e = tables_of("missing", "#X obj 10 200 pfxtabr~ nope;\n").unwrap_err();
    assert!(e.contains(PD_EXT_TABLE_REFUSAL), "{}", e);
    assert!(
        e.contains("names `nope` or `0-nope`, which no table of the patch is"),
        "{}",
        e
    );
    let ch = tables_of("ch", &format!("{}#X obj 10 200 pfxtabr~ -ch 2 tb;\n", ARR)).unwrap_err();
    assert!(ch.contains("names `1-tb`, which no table"), "{}", ch);
    for (tag, writer, why) in [
        ("tw", "#X obj 10 260 tabwrite tb;\n", "it writes the table"),
        ("tws", "#X obj 10 260 tabwrite~ tb;\n", "it writes the table"),
        ("twr", "#X obj 10 260 tabwrite;\n", "it names its table at run time"),
        (
            "sf",
            "#X obj 10 260 loadbang;\n#X msg 10 290 read -resize x.wav tb;\n#X obj 10 320 soundfiler;\n\
             #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
            "`soundfiler` may load any table",
        ),
        ("snd", "#X obj 10 260 s tb;\n", "it sends messages to the table"),
        ("msg", "#X msg 10 260 \\; tb 0 1;\n", "it sends messages to the table"),
    ] {
        let e = tables_of(tag, &format!("{}#X obj 10 200 pfxtabr~ tb;\n{}", ARR, writer))
            .err()
            .unwrap_or_else(|| panic!("{}: builds", tag));
        assert!(e.contains("reads the table `tb`, which"), "{}: {}", tag, e);
        assert!(e.contains(why), "{}: {}", tag, e);
    }
    // a reader of the table is not a writer
    assert!(tables_of(
        "rd",
        &format!(
            "{}#X obj 10 200 pfxtabr~ tb;\n#X obj 10 260 tabread tb;\n",
            ARR
        )
    )
    .is_ok());
}

#[test]
fn a_dollar_the_loader_left_in_a_table_name_is_refused() {
    load_tabr();
    let p = desugared(
        "tabr_dollar",
        &format!("{}{}#X obj 10 200 pfxtabr~ tb;\n", H, ARR),
        &[],
    );
    let mut boxes = super::super::ext_q::ext_boxes(&p).expect("builds");
    boxes[0].creation = vec![sym("$1-tb")];
    let e = ExtClass::patch_tables(&p, &boxes).unwrap_err().into_text();
    assert!(
        e.contains("names the table `$1-tb`, a dollar argument the loader could not realise"),
        "{}",
        e
    );
}

#[test]
fn a_set_or_channel_message_into_a_tables_class_is_refused() {
    load_tabr();
    for (tag, sel) in [("set", "set tb"), ("chan", "channel 2")] {
        let p = desugared(
            &format!("tabr_{}", tag),
            &format!(
                "{}{}#X obj 10 140 loadbang;\n#X msg 10 170 {};\n#X obj 10 200 pfxtabr~ tb;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
                H, ARR, sel
            ),
            &[],
        );
        let e = super::super::build_queue(&p)
            .err()
            .unwrap_or_else(|| panic!("{}: the queue builds", tag))
            .into_text();
        let s = sel.split(' ').next().unwrap();
        assert!(
            e.contains(&table_message_refusal("pfxtabr~", s)),
            "{}: {}",
            tag,
            e
        );
    }
}

/// Load the descriptor of `pfxidx~` (cyclone's `index~` shape: a signal inlet and a control inlet of its channel,
/// `tables creation`), once per process.
fn load_idx() -> &'static ExtClass {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let d = std::env::temp_dir().join(format!("pdlang_ext_idx_{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp dir");
        let text = format!(
            "format             5\nclass              pfxidx~\nsetup              pfxidx_tilde_setup\n\
             library            cyclone 0000000  fixture.c  sha256 {sha}  licence BSD-3\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFSYM A_DEFFLOAT\n\
             inlets             s c:ft1\noutlets            s\nmethods            float dsp(!) set(s) ft1(f)\n\
             size               80\nheap_ctor          const 96\nheap_msg           0\nclocks             0\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\ntables             creation\n",
            sha = "0".repeat(64)
        );
        std::fs::write(d.join("pfxidx~.desc"), text).expect("write");
        ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["pfxidx~"]).expect("loads");
    });
    class("pfxidx~")
}

#[test]
fn a_message_into_a_control_inlet_past_the_first_of_a_tables_class_is_refused() {
    load_idx();
    let queue = |tag: &str, inlet: usize| {
        let p = desugared(
            &format!("idx_{}", tag),
            &format!(
                "{}{}#X obj 10 140 loadbang;\n#X msg 10 170 2;\n#X obj 10 200 pfxidx~ tb;\n\
                 #X obj 10 230 dac~;\n#X connect 1 0 2 0;\n#X connect 2 0 3 {};\n#X connect 3 0 4 0;\n",
                H, ARR, inlet
            ),
            &[],
        );
        super::super::build_queue(&p)
            .map(|_| ())
            .map_err(|e| e.into_text())
    };
    let e = queue("ft1", 1).expect_err("a channel message into inlet 1 builds");
    assert!(e.contains(&table_inlet_refusal("pfxidx~", 1)), "{}", e);
    // a float into the signal inlet sets its scalar and names no table
    queue("left", 0).expect("a float into inlet 0 is refused");
}

/// Each table's place to register, by name: the box before whose constructor it goes (the number of boxes: after
/// the last).
fn befores(t: &[super::ExtTable]) -> Vec<(&str, usize)> {
    t.iter().map(|t| (t.name.as_str(), t.before)).collect()
}

#[test]
fn a_table_is_registered_before_the_first_reader_pd_makes_after_it() {
    // first: before the first reader's constructor
    let t = table_order(
        "first",
        &format!(
            "{}#X obj 10 200 pfxtabr~ tb;\n#X obj 10 230 pfxtabr~ tb;\n",
            ARR
        ),
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tb", 0)]);
    // between the readers: the first misses it in its constructor, the second finds it
    let t = table_order(
        "between",
        &format!(
            "#X obj 10 200 osc~;\n#X obj 10 200 pfxtabr~ tb;\n{}#X obj 10 230 pfxtabr~ tb;\n",
            ARR
        ),
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tb", 1)]);
    // last: after every constructor
    let t =
        table_order("last", &format!("#X obj 10 200 pfxtabr~ tb;\n{}", ARR), &[]).expect("builds");
    assert_eq!(befores(&t), vec![("tb", 1)]);
    // a `table` box: Pd makes its table in its constructor
    let t = table_order(
        "tablebox",
        "#X obj 10 200 pfxtabr~ tt;\n#X obj 10 230 table tt 4;\n#X obj 10 260 pfxtabr~ tt;\n",
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tt", 1)]);
    // a sub-patch's boxes where its canvas stands: its reader before the root's later box
    let t = table_order(
        "sub",
        &format!(
            "{}#N canvas 0 0 450 300 sub 0;\n#X obj 1 1 pfxtabr~ tb;\n#X restore 1 1 pd sub;\n\
             #X obj 10 230 pfxtabr~ tb;\n",
            ARR
        ),
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tb", 0)]);
}

#[test]
fn an_abstractions_reader_before_its_own_table_misses_it_in_each_instance() {
    let abs = "#N canvas 0 0 400 300 10;\n#X obj 10 10 pfxtabr~ \\$0-a;\n\
               #N canvas 0 0 450 300 (subpatch) 0;\n#X array \\$0-a 4 float 3;\n#A 0 1 2 3 4;\n\
               #X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 10 40 graph;\n#X obj 10 90 outlet~;\n\
               #X connect 0 0 2 0;\n";
    let t = table_order(
        "abs",
        "#X obj 10 200 pzabs;\n#X obj 10 200 pzabs;\n#X obj 10 200 dac~;\n#X connect 0 0 2 0;\n\
         #X connect 1 0 2 1;\n",
        &[("pzabs.pd", abs)],
    )
    .expect("builds");
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|t| t.before == 2), "{:?}", t);
}

#[test]
fn an_order_the_module_cannot_give_is_refused() {
    // the sub-patch's reader is made before the table, the root's after it; the module makes the root's first
    let e = table_order(
        "subfirst",
        &format!(
            "#N canvas 0 0 450 300 sub 0;\n#X obj 1 1 pfxtabr~ tb;\n#X restore 1 1 pd sub;\n{}\
             #X obj 10 230 pfxtabr~ tb;\n",
            ARR
        ),
        &[],
    )
    .unwrap_err();
    assert!(e.contains(PD_EXT_TABLE_REFUSAL), "{}", e);
    assert!(
        e.contains("finds no table when Pd makes it but not when the module does"),
        "{}",
        e
    );
}

#[test]
fn the_arrays_of_one_graph_and_a_graph_beside_an_empty_sub_patch_keep_pds_order() {
    // two arrays in one graph: a reader of the second before the graph misses it, the readers after find both
    let two = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array tb 4 float 3;\n#A 0 1 2 3 4;\n\
               #X array tc 2 float 3;\n#A 0 5 6;\n#X coords 0 1 4 -1 200 140 1 0 0;\n#X restore 10 10 graph;\n";
    let t = table_order(
        "two",
        &format!(
            "#X obj 10 170 pfxtabr~ tc;\n{}#X obj 10 200 pfxtabr~ tb;\n#X obj 10 230 pfxtabr~ tc;\n",
            two
        ),
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tc", 2), ("tb", 1)]);
    // an empty sub-patch before the graph holds no array and moves nothing
    let t = table_order(
        "empty",
        &format!(
            "#N canvas 0 0 450 300 e 0;\n#X restore 10 10 pd e;\n{}#X obj 10 200 pfxtabr~ tb;\n\
             #X obj 10 230 pfxtabr~ tb;\n",
            ARR
        ),
        &[],
    )
    .expect("builds");
    assert_eq!(befores(&t), vec![("tb", 0)]);
}

/// A `close_sends` line (format 6) is the `sends` entry of the `loadbang` call with `LB_CLOSE`; it needs a `loadbang`
/// method and a call that sends, and an older format refuses it by name.
#[test]
fn a_close_sends_line_is_the_loadbang_calls_entry_and_only_from_format_6() {
    let base = with_line(
        &text_of("pfxacos"),
        "methods",
        "methods            loadbang(F)",
    );
    let base = with_line(&base, "sends", "sends              loadbang=none");
    assert_eq!(parse_descriptor(&base).expect("parses").close_sends, None);
    let six = format!("format 6\n{}close_sends        loadbang=0:1\n", base);
    let c = parse_descriptor(&six).unwrap_or_else(|e| panic!("{}", e.text()));
    assert_eq!(
        c.close_sends,
        Some(MethodSends {
            selector: "loadbang".to_string(),
            outlets: vec![(OutletIdx::new(0), SendCount::Bounded(1))],
        })
    );
    let bad = |v: &str| {
        parse_descriptor(&six.replace("loadbang=0:1", v))
            .unwrap_err()
            .into_text()
    };
    assert!(
        bad("loadbang=none").contains("sends nothing has no line"),
        "{}",
        bad("loadbang=none")
    );
    assert!(
        bad("loadbang=1:1").contains("outlet 1 is past"),
        "{}",
        bad("loadbang=1:1")
    );
    assert!(
        bad("bang=0:1").contains("close_sends"),
        "{}",
        bad("bang=0:1")
    );
    let no_method = parse_descriptor(&format!(
        "format 6\n{}close_sends        loadbang=0:1\n",
        text_of("pfxacos")
    ))
    .unwrap_err()
    .into_text();
    assert!(
        no_method.contains("has no `loadbang` method"),
        "{}",
        no_method
    );
    let five = parse_descriptor(&six.replace("format 6", "format 5"))
        .unwrap_err()
        .into_text();
    assert!(five.contains("a key of format 6"), "{}", five);
}

/// `pfxmulti~` as a format-7 descriptor with the `leaks` line `value`.
fn with_leaks(value: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&format!(
        "format 7\n{}leaks              {}\n",
        text_of("pfxmulti~"),
        value
    ))
}

/// A `leaks` line (format 7) holds a flag entry and a method entry, each `<trigger> <call>`; an older format refuses it
/// by name, and so does a trigger or a call that is no method, a malformed entry and a trigger listed twice.
#[test]
fn a_leaks_line_reads_flag_and_method_triggers_and_only_from_format_7() {
    let c = with_leaks("-hold clear ; freeze clear").unwrap_or_else(|e| panic!("{}", e.text()));
    assert_eq!(
        c.leaks,
        vec![
            Leak {
                trigger: "-hold".to_string(),
                call: "clear".to_string()
            },
            Leak {
                trigger: "freeze".to_string(),
                call: "clear".to_string()
            },
        ]
    );
    assert!(c.leaks[0].is_flag() && !c.leaks[1].is_flag());
    assert!(parse_descriptor(&text_of("pfxmulti~"))
        .expect("parses")
        .leaks
        .is_empty());
    let six = parse_descriptor(&format!(
        "format 6\n{}leaks              -hold clear\n",
        text_of("pfxmulti~")
    ))
    .unwrap_err()
    .into_text();
    assert!(six.contains("key `leaks`: a key of format 7"), "{}", six);
    for (v, why) in [
        (
            "nosuch clear",
            "`nosuch` is neither a flag `-<word>` nor one of the methods",
        ),
        ("-2 clear", "`-2` is neither a flag"),
        (
            "-hold nosuch",
            "`nosuch` is not one of the methods of the class",
        ),
        (
            "-hold",
            "malformed entry `-hold` (expected `<trigger> <call>`)",
        ),
        (
            "-hold clear ; -hold size",
            "trigger `-hold` is listed twice",
        ),
    ] {
        let e = with_leaks(v).unwrap_err().into_text();
        assert!(
            e.starts_with("descriptor of `pfxmulti~`: key `leaks`: ") && e.contains(why),
            "{}: {}",
            v,
            e
        );
    }
}

/// A box with a `leaks` flag is refused by name unless the float 0 follows the flag, wherever the flag is; a message of
/// a `leaks` method is refused whatever its value, and a method that is no trigger is not.
#[test]
fn a_leak_flag_other_than_0_and_a_leak_method_are_refused_by_name() {
    let c = with_leaks("-hold clear ; freeze clear").expect("parses");
    assert_eq!(
        c.leak_flag_refusal(&[num(5.0), sym("-hold"), num(2.0)]),
        Some(
            "`pfxmulti~ 5 -hold 2` has the flag `-hold` with 2 after it at creation argument 1: a value other than 0 \
             turns on a heap leak of `pfxmulti~`, where each `clear` keeps a block the C external never frees (its \
             descriptor's `leaks` line), which the instance's fixed heap runs out of, so it is not lowered in libpd / \
             pdlang mode"
                .to_string()
        )
    );
    for args in [
        vec![sym("-hold")],
        vec![sym("-hold"), sym("x")],
        vec![sym("-hold"), num(-1.0)],
        vec![sym("-hold"), num(0.5)],
    ] {
        assert!(c.leak_flag_refusal(&args).is_some(), "{:?}", args);
    }
    assert_eq!(c.leak_flag_refusal(&[sym("-hold"), num(0.0)]), None);
    assert_eq!(c.leak_flag_refusal(&[num(2.0)]), None);
    assert_eq!(
        c.leak_flag_refusal(&[sym("freeze"), num(2.0)]),
        None,
        "a method trigger is no flag"
    );
    assert_eq!(
        c.leak_msg_refusal("freeze"),
        Some(
            "a `freeze` message into `pfxmulti~` turns on a heap leak, where each `clear` keeps a block the C external \
             never frees (its descriptor's `leaks` line), which the instance's fixed heap runs out of, so it is not \
             lowered in libpd / pdlang mode"
                .to_string()
        )
    );
    assert_eq!(c.leak_msg_refusal("clear"), None);
    assert_eq!(
        c.leak_msg_refusal("-hold"),
        None,
        "a flag trigger is no method"
    );
}

/// `pfxmulti~` as a format-8 descriptor with the `needs` line `value`.
fn with_needs(value: &str) -> Result<ExtClass, Diag> {
    parse_descriptor(&format!(
        "format 8\n{}needs              {}\n",
        text_of("pfxmulti~"),
        value
    ))
}

/// A `needs` line (format 8) reads the function and its maker classes; an older format, a function that is no C name
/// and a line with no class are refused by name. The box is refused, naming the class, the function and the first
/// makers, unless a box of a maker is among the patch's classes.
#[test]
fn a_needs_line_reads_from_format_8_and_refuses_a_patch_with_no_maker() {
    let c = with_needs("init_sine_table fm~ pm~ sine~ xfade~")
        .unwrap_or_else(|e| panic!("{}", e.text()));
    assert_eq!(
        c.needs,
        Some(Needs {
            function: "init_sine_table".to_string(),
            makers: ["fm~", "pm~", "sine~", "xfade~"]
                .map(str::to_string)
                .to_vec()
        })
    );
    assert_eq!(
        parse_descriptor(&text_of("pfxmulti~"))
            .expect("parses")
            .needs,
        None
    );
    let seven = parse_descriptor(&format!(
        "format 7\n{}needs              init_sine_table fm~\n",
        text_of("pfxmulti~")
    ))
    .unwrap_err()
    .into_text();
    assert!(
        seven.contains("key `needs`: a key of format 8"),
        "{}",
        seven
    );
    for v in ["init_sine_table", "2init fm~", "init-table fm~"] {
        let e = with_needs(v).unwrap_err().into_text();
        assert!(
            e.starts_with("descriptor of `pfxmulti~`: key `needs`: ")
                && e.contains("want `<function> <class>...`"),
            "{}: {}",
            v,
            e
        );
    }
    assert_eq!(
        c.needs_refusal(&["pfxmulti~", "osc~"]),
        Some(
            "`pfxmulti~` reads the table `init_sine_table` makes (its descriptor's `needs` line), which its own code \
             never makes, and no box of the patch is of one of the 4 classes that make it (`fm~`, `pm~`, `sine~`, \
             ...), so the C external would read a missing table; it is not lowered in libpd / pdlang mode"
                .to_string()
        )
    );
    assert_eq!(c.needs_refusal(&["pfxmulti~", "xfade~"]), None);
    let one = with_needs("init_sine_table fm~").expect("parses");
    assert!(one
        .needs_refusal(&[])
        .is_some_and(|t| t.contains("one of the 1 classes that make it (`fm~`), so")));
}

/// `fdn.rev~`'s measured `heap_pow2` line: 4 x 2^n bytes for `-size n` (default 23, clipped to 16..30) and 28 x m for
/// `-max m` (default 1024, raised to 4), plus 112, measured in the runtime's 8 MiB heap.
const FDN_POW2: &str =
    "-size pow2 4 default 23 clip 16 30 ; -max line 28 default 1024 min 4 ; const 112 ; upto 8388608";

/// `pfxmulti~` as a format-9 descriptor with `heap_ctor const <ctor>`, the `heap_pow2` line `value` and, unless empty,
/// the `flags` line `flags`.
fn with_pow2(ctor: u64, value: &str, flags: &str) -> Result<ExtClass, Diag> {
    let text = with_line(
        &text_of("pfxmulti~"),
        "heap_ctor",
        &format!("heap_ctor          const {}", ctor),
    );
    let flags = if flags.is_empty() {
        String::new()
    } else {
        format!("flags              {}\n", flags)
    };
    parse_descriptor(&format!(
        "format 9\n{}{}heap_pow2          {}\n",
        text, flags, value
    ))
}

/// The line's sum is the box's constructor heap in place of `heap_ctor`: each term at its flag's float truncated, at its
/// default when the flag is absent, clipped to its bounds, a flag given twice at its larger float.
#[test]
fn a_heap_pow2_line_sums_a_power_of_two_and_a_line_over_two_flags() {
    let bare = 4 * (1u64 << 23) + 28 * 1024 + 112;
    let c = with_pow2(bare, FDN_POW2, "").expect("parses");
    let h = c.heap_pow2.as_ref().unwrap();
    assert_eq!((h.terms.len(), h.add, h.upto), (2, 112, 8388608));
    assert_eq!(
        h.terms[0],
        FlagTerm {
            flag: "-size".to_string(),
            pow2: true,
            mul: 4,
            default: 23,
            lo: 16,
            hi: Some(30),
        }
    );
    assert_eq!(
        (h.terms[1].pow2, h.terms[1].lo, h.terms[1].hi),
        (false, 4, None)
    );
    let heap = |args: &[Arg]| c.heap_ctor_bytes(args).map(u64::from);
    let size = |n: f64| vec![sym("-size"), num(n)];
    // the measured points: 28784 + 4 x 2^n at the default `-max`
    for n in [16u32, 17, 18, 20] {
        assert_eq!(
            heap(&size(f64::from(n))).unwrap(),
            28784 + 4 * (1u64 << n),
            "{}",
            n
        );
    }
    // truncated as `(int)` reads it, and clipped below to 16
    assert_eq!(heap(&size(16.9)).unwrap(), heap(&size(16.0)).unwrap());
    assert_eq!(heap(&size(3.0)).unwrap(), heap(&size(16.0)).unwrap());
    assert_eq!(heap(&size(-40.0)).unwrap(), heap(&size(16.0)).unwrap());
    // the second flag's line, its own lower bound 4, and the larger of a flag given twice
    let both = |n: f64, m: f64| vec![sym("-size"), num(n), sym("-max"), num(m)];
    assert_eq!(heap(&both(16.0, 16.0)).unwrap(), 262144 + 28 * 16 + 112);
    assert_eq!(heap(&both(16.0, 256.0)).unwrap(), 262144 + 28 * 256 + 112);
    assert_eq!(heap(&both(16.0, 1.0)).unwrap(), 262144 + 28 * 4 + 112);
    let twice = [
        sym("-size"),
        num(17.0),
        sym("-size"),
        num(16.0),
        sym("-time"),
        num(3.0),
    ];
    assert_eq!(heap(&twice).unwrap(), heap(&size(17.0)).unwrap());
    // a float before the flags and the flags in either order
    let order = [num(5.0), sym("-max"), num(16.0), sym("-size"), num(16.0)];
    assert_eq!(heap(&order).unwrap(), heap(&both(16.0, 16.0)).unwrap());
}

/// A box whose sum passes the line's `upto` is refused by name, the bare box too, with the code `class-not-lowered`; a
/// flag of a term with no float after it, and a `hangs` flag wherever it stands, are refused by name.
#[test]
fn a_heap_pow2_box_past_upto_and_a_hanging_flag_are_refused_by_name() {
    let bare = 4 * (1u64 << 23) + 28 * 1024 + 112;
    let c = with_pow2(bare, FDN_POW2, "-exp hangs").expect("parses");
    let err = |args: &[Arg]| c.heap_ctor_bytes(args).unwrap_err();
    let e = err(&[]);
    assert_eq!(e.code, Some(Code::ClassNotLowered));
    assert_eq!(
        e.text(),
        "`pfxmulti~`: its descriptor's `heap_pow2` line gives 33583216 bytes of heap, past the 8388608 the externals \
         runtime measured the line in, so it is not lowered in libpd / pdlang mode"
    );
    let e = err(&[sym("-size"), num(21.0)]);
    assert!(
        e.text()
            .contains("gives 8417392 bytes of heap, past the 8388608"),
        "{}",
        e.text()
    );
    let e = err(&[sym("-size"), num(20.0), sym("-max"), num(200000.0)]);
    assert!(e.text().contains("past the 8388608"), "{}", e.text());
    let e = err(&[sym("-size"), num(16.0), sym("-max")]);
    assert_eq!(e.code, Some(Code::BadArgument));
    assert!(
        e.text()
            .contains("has the flag `-max` with no float after it at creation argument 2"),
        "{}",
        e.text()
    );
    for args in [
        vec![sym("-exp")],
        vec![sym("-size"), num(16.0), sym("-exp")],
    ] {
        let e = err(&args);
        assert_eq!(e.code, Some(Code::ClassNotLowered));
        assert!(
            e.text()
                .contains("has the flag `-exp` at creation argument")
                && e.text().contains("never returns"),
            "{}",
            e.text()
        );
    }
    assert!(c.heap_ctor_bytes(&[sym("-size"), num(20.0)]).is_ok());
}

/// The line is of format 9 and so is a `hangs` entry; `heap_ctor` must be the line's bare-box sum; a malformed entry is
/// refused naming the class and the key.
#[test]
fn a_heap_pow2_line_and_a_hangs_entry_need_format_9_and_a_matching_heap_ctor() {
    let bare = 4 * (1u64 << 23) + 28 * 1024 + 112;
    let eight = parse_descriptor(&format!(
        "format 8\n{}heap_pow2          {}\n",
        with_line(
            &text_of("pfxmulti~"),
            "heap_ctor",
            &format!("heap_ctor const {}", bare)
        ),
        FDN_POW2
    ))
    .unwrap_err()
    .into_text();
    assert!(
        eight.contains("key `heap_pow2`: a key of format 9"),
        "{}",
        eight
    );
    let hangs8 = parse_descriptor(&format!(
        "format 8\n{}flags              -exp hangs\n",
        text_of("pfxmulti~")
    ))
    .unwrap_err()
    .into_text();
    assert!(
        hangs8.contains("a `hangs` entry is of format 9"),
        "{}",
        hangs8
    );
    let ctor = with_pow2(1024, FDN_POW2, "").unwrap_err().into_text();
    assert!(
        ctor.contains("key `heap_ctor`: is not `const 33583216`, the `heap_pow2` line's heap"),
        "{}",
        ctor
    );
    let pre = "descriptor of `pfxmulti~`: key `heap_pow2`: ";
    for (value, why) in [
        (
            "-size pow2 4 default 23 clip 16 30 ; upto 8",
            "`-size pow2 4 default 23 clip 16 30 ; upto 8`: want",
        ),
        (
            "-size pow2 4 default 23 min 16 ; const 0 ; upto 8",
            "a `pow2` term clips its exponent to at most 62",
        ),
        (
            "-size pow2 4 default 23 clip 16 70 ; const 0 ; upto 8",
            "a `pow2` term clips its exponent",
        ),
        (
            "-size pow2 4 default 3 clip 16 30 ; const 0 ; upto 8",
            "the default lies within the bounds",
        ),
        (
            "-size line -4 default 23 min 1 ; const 0 ; upto 8",
            "the factor and the lower bound are not negative",
        ),
        (
            "size pow2 4 default 23 clip 16 30 ; const 0 ; upto 8",
            "`size` is not a flag `-<word>`",
        ),
        (
            "-a line 1 default 1 min 0 ; -a line 1 default 1 min 0 ; const 0 ; upto 8",
            "flag `-a` is listed twice",
        ),
        (
            "-a cube 1 default 1 min 0 ; const 0 ; upto 8",
            "malformed entry `-a cube 1 default 1 min 0`",
        ),
        (
            "-a line 1 default 1 min 0 ; upto 8 ; const 0",
            "want `const K` before `upto`",
        ),
        (
            "-a line 1 default 1 min 0 ; const 0 ; upto -8",
            "`-8` is not a non-negative integer",
        ),
    ] {
        let e = with_pow2(1, value, "").unwrap_err().into_text();
        assert!(e.starts_with(pre) && e.contains(why), "{}: {}", value, e);
    }
}

/// cyclone's `onebang` descriptor with the `symatoms` line `line` (format 15).
fn onebang_text(line: &str) -> String {
    format!(
        "format             15\nclass              onebang\nsetup              onebang_setup\n\
         library            cyclone 9bc7fd1  cyclone_objects/binaries/control/onebang.c  sha256 60aee966d220a5a282fa9df5fb0f4446440276715ba910223b1c9a7171c58ff0  licence BSD-3\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c c\n\
         outlets            c:bang c:bang\nmethods            bang float symbol list anything bang1() stop()\n\
         size               88\nheap_ctor          const 0\nheap_msg           0\nclocks             0\n\
         alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
         proxy_inlets       1=onebang_proxy:anything\n\
         sends              bang=1:1 float=1:1 symbol=1:1 list=1:1 anything=1:1 bang1=none stop=none 1:anything=none\n\
         symatoms           {}\n",
        line
    )
}

/// A `symatoms` line (format 15) gives, per method, the atoms a constant name may take (`onebang`'s `symbol` slot its
/// name, its `anything` slot the selector), which `symbol_atoms` answers with the union of the `tables method` line's
/// atoms; a descriptor without it is the same class with no symbol admitted. The line is refused below format 15, and
/// a malformed entry is refused naming the key.
#[test]
fn a_symatoms_line_gives_the_atoms_a_constant_name_may_take() {
    let c = parse_descriptor(&onebang_text("symbol=0 anything=0")).unwrap();
    assert_eq!(
        c.symatoms,
        vec![
            ("symbol".to_string(), vec![0]),
            ("anything".to_string(), vec![0])
        ]
    );
    assert_eq!(c.symbol_atoms("symbol"), vec![0]);
    assert_eq!(c.symbol_atoms("anything"), vec![0]);
    assert!(c.symbol_atoms("bang").is_empty() && c.symbol_atoms("list").is_empty());
    let plain = parse_descriptor(
        &onebang_text("x")
            .replace("format             15\n", "")
            .replace("symatoms           x\n", ""),
    )
    .unwrap();
    assert!(plain.symbol_atoms("symbol").is_empty() && plain.symbol_atoms("anything").is_empty());
    assert_eq!(
        ExtClass {
            symatoms: Vec::new(),
            ..c
        },
        plain
    );
    let wide = parse_descriptor(&onebang_text("anything=0,2,3")).unwrap();
    assert_eq!(wide.symbol_atoms("anything"), vec![0, 2, 3]);
    // the union with a `tables method` line's table atoms
    let mut t = wide.clone();
    t.table_method = Some("anything".to_string());
    t.table_atoms = vec![1, 2];
    assert_eq!(t.symbol_atoms("anything"), vec![0, 1, 2, 3]);
    let e = parse_descriptor(
        &onebang_text("symbol=0").replace("format             15", "format             14"),
    )
    .unwrap_err()
    .into_text();
    assert!(e.contains("key `symatoms`"), "{}", e);
    for (line, why) in [
        ("symbol", "an entry is `<selector>=<atom>[,<atom>...]`"),
        ("symbol=", "an entry is"),
        ("symbol=1,0", "an entry is"),
        ("symbol=0,0", "an entry is"),
        ("symbol=x", "an entry is"),
        ("symbol=01", "an entry is"),
        ("nosuch=0", "`nosuch` is not a method of the class"),
        ("symbol=0 symbol=1", "the method `symbol` is given twice"),
    ] {
        let e = parse_descriptor(&onebang_text(line))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `symatoms`") && e.contains(why),
            "{}: {}",
            line,
            e
        );
    }
}

/// A `symatoms` entry `<slot>=*` (format 18) admits a name at every atom one call carries, 0 to 255, beside another
/// slot's plain atoms; it is refused in a descriptor of format 17, and `*` mixed with indices is malformed.
#[test]
fn a_symatoms_star_entry_admits_every_atom_of_the_slot_at_format_18() {
    let at18 =
        |line: &str| onebang_text(line).replace("format             15", "format             18");
    let c = parse_descriptor(&at18("symbol=0 list=* anything=*")).unwrap();
    let all: Vec<usize> = (0..256).collect();
    assert_eq!(c.symbol_atoms("symbol"), vec![0]);
    assert_eq!(c.symbol_atoms("list"), all);
    assert_eq!(c.symbol_atoms("anything"), all);
    assert!(c.symbol_atoms("float").is_empty());
    let e = parse_descriptor(
        &onebang_text("symbol=0 list=*").replace("format             15", "format             17"),
    )
    .unwrap_err()
    .into_text();
    assert!(
        e.contains("key `symatoms`")
            && e.contains(
                "a `<slot>=*` entry is of format 18, and the descriptor declares format 17"
            ),
        "{}",
        e
    );
    for line in ["list=*,3", "list=0,*", "list=**", "list=*0"] {
        let e = parse_descriptor(&at18(line)).unwrap_err().into_text();
        assert!(
            e.contains("key `symatoms`") && e.contains("an entry is"),
            "{}: {}",
            line,
            e
        );
    }
}

/// ELSE's `float2bits` descriptor with the `outshapes` line `line` (format 16).
fn float2bits_text(line: &str) -> String {
    format!(
        "format             16\nclass              float2bits\nsetup              float2bits_setup\n\
         library            else ea4610c  Source/Control/float2bits.c  sha256 a1935352c60132199a07218c34b9b01b723d3bc940f8f203d6c2e1ce1195ad01  licence WTFPL\n\
         pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c c:float\n\
         outlets            c:anything\nmethods            bang float split() set(F)\n\
         size               80\nheap_ctor          const 0\nheap_msg           0\nclocks             0\n\
         alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
         sends              bang=0:1 float=0:1 split=0:3 set=none\n\
         outshapes          {}\n",
        line
    )
}

/// An `outshapes` line (format 16) gives each outlet's messages by selector and atoms (`float2bits`' `list` of 32
/// floats and its three `split` parts), in the line's order; a descriptor without it is the same class with no shape.
/// The line is refused below format 16, and a malformed shape, an outlet past the class's, an outlet or
/// a shape given twice and a shape past the outlet hook's atoms are refused naming the key.
#[test]
fn an_outshapes_line_gives_each_outlets_messages() {
    let c = parse_descriptor(&float2bits_text(
        "0=list:f32,mantissa:f23,exponent:f8,sign:f1",
    ))
    .unwrap();
    let shape = |sel: &str, n: usize| OutShape {
        sel: OutSel::Const(sel.to_string()),
        atoms: vec![OutAtom::Floats(n)],
    };
    assert_eq!(
        c.outshapes,
        vec![(
            0,
            vec![
                shape("list", 32),
                shape("mantissa", 23),
                shape("exponent", 8),
                shape("sign", 1)
            ]
        )]
    );
    assert_eq!(c.outshapes[0].1[1].floats(), Some(23));
    let plain = parse_descriptor(
        &float2bits_text("x")
            .replace("format             16\n", "")
            .replace("outshapes          x\n", ""),
    )
    .unwrap();
    assert_eq!(
        ExtClass {
            outshapes: Vec::new(),
            ..c
        },
        plain
    );
    // the other atom runs, and a shape of no atom
    let t = parse_descriptor(&float2bits_text("0=bang:-,tag:s1+ck+f2,made:n1")).unwrap();
    let s = &t.outshapes[0].1;
    assert_eq!(
        s[1].atoms,
        vec![
            OutAtom::Given(1),
            OutAtom::Const("k".to_string()),
            OutAtom::Floats(2)
        ]
    );
    assert!(s[0].is_empty() && s[0].floats() == Some(0));
    assert_eq!(
        (s[1].len(), s[1].floats(), s[1].makes_symbol()),
        (4, None, false)
    );
    assert!(s[2].makes_symbol());
    let e = parse_descriptor(
        &float2bits_text("0=list:f32").replace("format             16", "format             15"),
    )
    .unwrap_err()
    .into_text();
    assert!(e.contains("key `outshapes`"), "{}", e);
    for (line, why) in [
        ("0", "an entry is `<outlet>=<selector>:<atoms>"),
        ("0=list", "an entry is"),
        ("0=:f1", "an entry is"),
        ("0=list:", "an entry is"),
        ("0=list:f0", "an entry is"),
        ("0=list:f01", "an entry is"),
        ("0=list:x3", "an entry is"),
        ("0=list:c", "an entry is"),
        ("0=a:b:f1", "an entry is"),
        ("x=list:f1", "an entry is"),
        ("1=list:f1", "outlet 1 is past the class's 1 outlet(s)"),
        ("0=list:f1 0=sign:f1", "outlet 0 is given twice"),
        ("0=list:f1,list:f1", "the shape `list:f1` is given twice"),
        (
            "0=list:f65",
            "the shape `list:f65` has 65 atoms, past the 64 of one",
        ),
    ] {
        let e = parse_descriptor(&float2bits_text(line))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `outshapes`") && e.contains(why),
            "{}: {}",
            line,
            e
        );
    }
    let many = (0..33)
        .map(|k| format!("s{}:f1", k))
        .collect::<Vec<_>>()
        .join(",");
    let e = parse_descriptor(&float2bits_text(&format!("0={}", many)))
        .unwrap_err()
        .into_text();
    assert!(
        e.contains("outlet 0 has 33 shapes, past the 32 of one outlet"),
        "{}",
        e
    );
}

/// The format-17 selector classes of an `outshapes` shape: `(s)` the name the class was given (symbol2any's echo),
/// `(n)` one it makes (a shape that makes a symbol); any other selector holding `(` or `)` is refused, and so is a
/// class in a descriptor below format 17, on its `outshapes` line or a `letshapes` row's.
#[test]
fn an_outshapes_selector_class_is_of_format_17() {
    let f17 = |line: &str| {
        float2bits_text(line).replace("format             16", "format             17")
    };
    let c = parse_descriptor(&f17("0=bang:-,(s):-,(n):f1")).unwrap();
    let s = &c.outshapes[0].1;
    assert_eq!(
        s.iter().map(|x| x.sel.clone()).collect::<Vec<_>>(),
        vec![
            OutSel::Const("bang".to_string()),
            OutSel::Given,
            OutSel::Made
        ]
    );
    assert_eq!(
        s.iter()
            .map(|x| (x.given_sel(), x.makes_symbol()))
            .collect::<Vec<_>>(),
        vec![(false, false), (true, false), (false, true)]
    );
    for line in ["0=(x):-", "0=(s:-", "0=a(s):-", "0=(s)):-"] {
        let e = parse_descriptor(&f17(line)).unwrap_err().into_text();
        assert!(
            e.contains("key `outshapes`") && e.contains("an entry is"),
            "{}: {}",
            line,
            e
        );
    }
    for line in ["0=(s):-", "0=(n):-"] {
        let e = parse_descriptor(&float2bits_text(line))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `outshapes`")
                && e.contains("is of format 17, and the descriptor declares format 16"),
            "{}: {}",
            line,
            e
        );
    }
}

/// An `echoparts` line (format 19) gives the outlets that send parts of a call's message, ascending; a descriptor
/// without it is the same class with none. The line is refused naming the key below format 19, for an entry that is no
/// plain index, an outlet past the class's, one given twice and one with an `outshapes` entry too.
#[test]
fn an_echoparts_line_gives_the_outlets_that_send_parts_of_the_message() {
    let text = |format: u32, lines: &str| {
        format!(
            "format             {}\nclass              break\nsetup              break_setup\nlibrary            test\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFSYM\ninlets             c\n\
             outlets            c:list1 c:list1\nmethods            float symbol anything\nsize               64\n\
             heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
             emits_from_perform no\nvariadic           none\n\
             sends              float=0:1 symbol=0:1 anything=0:1\nsymatoms           symbol=0 anything=*\n{}",
            format, lines
        )
    };
    let c = parse_descriptor(&text(19, "echoparts          0\n")).unwrap();
    assert_eq!(c.echoparts, vec![0]);
    let both = parse_descriptor(&text(19, "echoparts          1 0\n")).unwrap();
    assert_eq!(both.echoparts, vec![0, 1]);
    let plain = parse_descriptor(&text(18, "")).unwrap();
    assert_eq!(
        ExtClass {
            echoparts: Vec::new(),
            ..c
        },
        plain
    );
    for (format, lines, why) in [
        (
            18,
            "echoparts          0\n",
            "a key of format 19, in a descriptor of format 18",
        ),
        (
            19,
            "echoparts          2\n",
            "outlet 2 is past the class's 2 outlet(s)",
        ),
        (19, "echoparts          0 0\n", "outlet 0 is given twice"),
        (
            19,
            "outshapes          0=list:f2\nechoparts          0\n",
            "outlet 0 has an `outshapes` entry too",
        ),
        (
            19,
            "echoparts          0=*\n",
            "an entry is an outlet's index",
        ),
        (
            19,
            "echoparts          00\n",
            "an entry is an outlet's index",
        ),
    ] {
        let e = parse_descriptor(&text(format, lines))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `echoparts`") && e.contains(why),
            "{}: {}",
            lines,
            e
        );
    }
}

/// An `echoparts` line beside a `listsends` entry of the `list` method (format 23; `routeall`): every outlet, `whole`. In a
/// descriptor of an earlier format, or with a part or an outlet left out, it is refused naming the key. A `listsends`
/// line of another method alone leaves the line as it was.
#[test]
fn an_echoparts_line_beside_a_list_rule_is_every_outlet_whole_at_format_23() {
    let text = |format: u32, listsends: &str, echoparts: &str| {
        format!(
            "format             {}\nclass              routeall\nsetup              routeall_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\n\
             inlets             c c:float\noutlets            c:list1 c:list1\n\
             methods            float list anything\nsize               96\nheap_ctor          const 32\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nsends              float=0:1,1:1 list=0:1,1:1 anything=0:1,1:1\n\
             listsends          {}\nsymatoms           list=* anything=*\nechoparts          {}\n",
            format, listsends, echoparts
        )
    };
    let rule = "list=one:0|1";
    for line in ["0 1 whole", "* whole"] {
        let c =
            parse_descriptor(&text(23, rule, line)).unwrap_or_else(|e| panic!("{}: {}", line, e));
        assert_eq!((c.echoparts, c.echowhole), (vec![0, 1], true), "{}", line);
        assert_eq!(c.listsends.len(), 1, "{}", line);
    }
    let every =
        "beside a `listsends` entry of the `list` method the line gives every outlet, `whole`";
    for (format, line, why) in [
        (
            22,
            "0 1 whole",
            "the line beside a `listsends` entry of the `list` method is of format 23, and the descriptor declares \
             format 22",
        ),
        (23, "0 1", every),
        (23, "0 whole", every),
        (23, "1 whole", every),
    ] {
        let e = parse_descriptor(&text(format, rule, line))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `echoparts`") && e.contains(why),
            "{}: {}",
            line,
            e
        );
    }
    assert!(parse_descriptor(&text(22, "float=each:0", "1 whole")).is_ok());
}

/// The `stored` line (format 20): when the kept message goes out, the outlets and inlets, and what a bang, `set` and an
/// inlet that kept nothing do; `*=*` gives every outlet the inlet of its number. The line's refusals, each naming the
/// key and the part.
#[test]
fn a_stored_line_gives_the_outlets_that_send_what_an_inlet_kept() {
    let text = |format: u32, clocks: u32, methods: &str, lines: &str| {
        format!(
            "format             {}\nclass              hot\nsetup              hot_setup\nlibrary            test\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\ninlets             c c:float\n\
             outlets            c:list1 c:list1\nmethods            {}\nsize               80\n\
             heap_ctor          const 0\nheap_msg           0\nclocks             {}\nalloc_in_perform   no\n\
             emits_from_perform no\nvariadic           none\n{}",
            format, methods, clocks, lines
        )
    };
    let all = "list anything set(g)";
    let of = |clocks: u32, line: &str| {
        parse_descriptor(&text(20, clocks, all, line))
            .unwrap_or_else(|e| panic!("{}: {}", line, e))
            .stored
            .expect("the line")
    };
    let hot = of(0, "stored             call *=* set zero\n");
    assert_eq!(
        hot,
        Stored {
            clock: false,
            on_bang: false,
            args: false,
            map: None,
            bang: false,
            set: true,
            zero: true
        }
    );
    assert_eq!((hot.inlet_of(0), hot.inlet_of(5)), (Some(0), Some(5)));
    let limit = of(1, "stored             clock 1=0 bang\n");
    assert_eq!(
        limit,
        Stored {
            clock: true,
            on_bang: false,
            args: false,
            map: Some(vec![(1, 0)]),
            bang: true,
            set: false,
            zero: false
        }
    );
    assert_eq!((limit.inlet_of(0), limit.inlet_of(1)), (None, Some(0)));
    assert_eq!(
        parse_descriptor(&text(19, 0, all, "")).unwrap().stored,
        None
    );
    for (format, methods, lines, why) in [
        (
            19,
            all,
            "stored             call *=*\n",
            "a key of format 20, in a descriptor of format 19",
        ),
        (
            20,
            all,
            "stored             later *=*\n",
            "the line starts with `call`, `clock` or `bang`",
        ),
        (
            20,
            all,
            "stored             clock *=*\n",
            "the class has no clock",
        ),
        (
            20,
            all,
            "stored             call\n",
            "no `<outlet>=<inlet>` map",
        ),
        (
            20,
            all,
            "stored             call 0:0\n",
            "the map is `*=*` or `<outlet>=<inlet>` entries",
        ),
        (
            20,
            all,
            "stored             call 2=0\n",
            "past the class's 2 outlet(s) and 2 inlet(s)",
        ),
        (
            20,
            all,
            "stored             call 0=2\n",
            "past the class's 2 outlet(s) and 2 inlet(s)",
        ),
        (
            20,
            all,
            "stored             call 0=0,0=1\n",
            "outlet 0 is given twice",
        ),
        (
            20,
            all,
            "stored             call *=* zero set\n",
            "in that order",
        ),
        (
            20,
            all,
            "stored             call *=* bang bang\n",
            "at most once",
        ),
        (
            20,
            "list anything",
            "stored             call *=* set\n",
            "the class has no `set` method",
        ),
        (
            20,
            all,
            "echoparts          1\nstored             call *=*\n",
            "outlet 1 has an entry of `echoparts` too",
        ),
    ] {
        let e = parse_descriptor(&text(format, 0, methods, lines))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains("key `stored`") && e.contains(why),
            "{}: {}",
            lines,
            e
        );
    }
}

/// Format 22: a `symatoms` entry of the `list` or `anything` slot beside a `listsends` rule that says which atom each
/// atom sent is. The `anything` slot it admits has the list's rule, the selector atom 0; without the entry the slot has
/// none, nor has it beside a rule that makes its atoms. Refused naming the key in a descriptor of format 21; a rule that
/// makes its atoms (`each`) beside such an entry, and a `symbol` entry, are of the earlier formats.
#[test]
fn format_22_admits_names_beside_a_rule_that_places_the_atoms() {
    let text = |format: u32, rule: &str, slots: &str| {
        let symatoms = if slots.is_empty() {
            String::new()
        } else {
            format!("symatoms           {}\n", slots)
        };
        format!(
            "format             {}\nclass              deals\nsetup              deals_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\n\
             inlets             c c:float\noutlets            c:list1 c:anything\n\
             methods            symbol list anything\nsize               80\nheap_ctor          const 0\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nsends              symbol=0:1 list=0:1,1:1 anything=0:1,1:1\n\
             listsends          list={}\n{}",
            format, rule, symatoms
        )
    };
    let of = |f, rule, slots| {
        parse_descriptor(&text(f, rule, slots))
            .unwrap_or_else(|e| panic!("{} {}: {}", rule, slots, e))
    };
    for rule in ["deal", "groups:1:1", "split:0:1"] {
        for slots in ["list=*", "anything=*", "list=* anything=*", "list=0"] {
            let e = parse_descriptor(&text(21, rule, slots))
                .unwrap_err()
                .into_text();
            assert!(
                e.contains("key `symatoms`: a `list` or `anything` entry beside a `listsends` rule that names")
                    && e.contains("of format 22, and the descriptor declares format 21"),
                "{} {}: {}",
                rule,
                slots,
                e
            );
        }
        let c = of(22, rule, "list=* anything=*");
        let any = c.list_sends(&[], "anything").expect("the list's rule");
        let list = c.list_sends(&[], "list").expect("the entry");
        assert_eq!((&any.selector, &any.kind), (&list.selector, &list.kind));
        assert!(c.list_sends(&[], "symbol").is_none());
        assert!(of(22, rule, "list=*").list_sends(&[], "anything").is_none());
        assert!(of(15, rule, "symbol=0")
            .list_sends(&[], "anything")
            .is_none());
        assert!(of(13, rule, "").list_sends(&[], "anything").is_none());
    }
    let c = of(18, "each:0", "list=* anything=*");
    assert!(c.list_sends(&[], "list").is_some());
    assert!(c.list_sends(&[], "anything").is_none());
}

/// Format 21: an `echoparts` line of every outlet, `*`, those of the class's rows too, and of whole messages, `whole`; and
/// a `stored bang` line, whose outlets may each send what several inlets kept, `args` for the creation atoms' message.
/// Each is refused naming the key in a descriptor of format 20, and so is a word out of its place, `*` beside an
/// index, `bang` for a class with no `bang` method or with a `list` one, and a flag of the other forms.
#[test]
fn format_21_lines_give_whole_messages_and_what_a_bang_sends() {
    let text = |format: u32, methods: &str, lines: &str| {
        format!(
            "format             {}\nclass              changed\nsetup              changed_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           A_DEFFLOAT\n\
             inlets             c c:float\noutlets            c:list1 c:list1\nmethods            {}\n\
             size               80\nheap_ctor          const 0\nheap_msg           0\nclocks             0\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n{}",
            format, methods, lines
        )
    };
    let all = "bang anything";
    let of = |lines: &str| {
        parse_descriptor(&text(21, all, lines)).unwrap_or_else(|e| panic!("{}: {}", lines, e))
    };
    for (line, outlets, whole) in [
        ("* whole", vec![0, 1], true),
        ("*", vec![0, 1], false),
        ("1 whole", vec![1], true),
        ("1", vec![1], false),
    ] {
        let c = of(&format!("echoparts          {}\n", line));
        assert_eq!((c.echoparts, c.echowhole), (outlets, whole), "{}", line);
    }
    let rows = of(
        "letvalues          arg0=<2\nletshapes          arg0=3..<4 in c c:float out c:list1 c:list1 c:list1 heap 0\n\
         echoparts          * whole\n",
    );
    assert_eq!(rows.echoparts, vec![0, 1, 2]);
    let st = of("echoparts          1 whole\nstored             bang 0=0,0=1 args\n")
        .stored
        .expect("the line");
    assert_eq!(
        st,
        Stored {
            clock: false,
            on_bang: true,
            args: true,
            map: Some(vec![(0, 0), (0, 1)]),
            bang: false,
            set: false,
            zero: false
        }
    );
    assert_eq!((st.inlet_of(0), st.inlet_of(1)), (Some(0), None));
    assert!(st.sends(0, 0) && st.sends(0, 1) && !st.sends(1, 0));
    let plain = of("stored             bang *=*\n")
        .stored
        .expect("the line");
    assert!(plain.on_bang && !plain.args && plain.sends(1, 1) && !plain.sends(1, 0));
    for (format, methods, key, value, why) in [
        (
            20,
            all,
            "echoparts",
            "* whole",
            "of format 21, and the descriptor declares format 20",
        ),
        (
            20,
            all,
            "echoparts",
            "1 whole",
            "of format 21, and the descriptor declares format 20",
        ),
        (
            20,
            all,
            "stored",
            "bang 0=0",
            "of format 21, and the descriptor declares format 20",
        ),
        (21, all, "echoparts", "whole 1", ""),
        (21, all, "echoparts", "* 1", ""),
        (21, all, "echoparts", "whole", ""),
        (
            21,
            "bang list anything",
            "stored",
            "bang 0=0",
            "no `bang` method, or a `list` one",
        ),
        (
            21,
            "anything",
            "stored",
            "bang 0=0",
            "no `bang` method, or a `list` one",
        ),
        (21, all, "stored", "bang 0=0,0=0", "outlet 0 is given twice"),
        (
            21,
            all,
            "stored",
            "bang 0=0 zero",
            "after the map of a `bang` line comes `args` or nothing",
        ),
        (
            21,
            all,
            "stored",
            "bang 0=0 args args",
            "after the map of a `bang` line comes `args` or nothing",
        ),
        (21, all, "stored", "call 0=0 args", "at most once"),
    ] {
        let line = format!("{:<19}{}\n", key, value);
        let e = parse_descriptor(&text(format, methods, &line))
            .unwrap_err()
            .into_text();
        assert!(
            e.contains(&format!("key `{}`", key)) && e.contains(why),
            "{}: {}",
            line,
            e
        );
    }
}

/// ELSE's `factor` and `listspread` descriptors as the generator writes them (pdlang-else's `descriptors/`): factor's
/// one outlet has 25 shapes, a float and a list of each length 1 to 24; listspread's `outshapes` line, after its
/// `letshapes` line, is read before the rows, each of which has its own over its outlets (a float and a bang from
/// each, the bang first on the last), and a box at a row's value takes the row's.
#[test]
fn factors_and_listspreads_outshapes_as_generated() {
    let head = |class: &str, creation: &str, outlets: &str, methods: &str, size: u32, heap: u32| {
        format!(
            "format             16\nclass              {class}\nsetup              {class}_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\ncreation           {creation}\n\
             inlets             c\noutlets            {outlets}\nmethods            {methods}\n\
             size               {size}\nheap_ctor          const {heap}\nheap_msg           0\nclocks             0\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n"
        )
    };
    let lists: Vec<String> = [4, 6]
        .iter()
        .map(|n| format!("list:f{}", n))
        .chain(std::iter::once("float:f1".to_string()))
        .chain(
            [10, 1, 2, 3, 5, 7, 8, 9]
                .iter()
                .chain(&[11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24])
                .map(|n| format!("list:f{}", n)),
        )
        .collect();
    let factor = parse_descriptor(&format!(
        "{}sends              float=0:1\noutshapes          0={}\n",
        head("factor", "(none)", "c:anything", "float", 56, 0),
        lists.join(",")
    ))
    .unwrap();
    let (o, shapes) = &factor.outshapes[0];
    let got: std::collections::BTreeSet<(String, usize)> = shapes
        .iter()
        .map(|s| (s.sel.to_string(), s.floats().unwrap()))
        .collect();
    let want = std::iter::once(("float".to_string(), 1))
        .chain((1..=24).map(|n| ("list".to_string(), n)))
        .collect();
    assert_eq!((*o, shapes.len(), got), (0, 25, want));
    let outs = |n: usize| vec!["c:anything"; n].join(" ");
    let row_shapes = |n: usize| {
        (0..n)
            .map(|k| {
                if k + 1 == n {
                    format!("{}=bang:-,float:f1", k)
                } else {
                    format!("{}=float:f1,bang:-", k)
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let rows: Vec<String> = [1usize, 3, 4, 5, 6, 7, 8]
        .iter()
        .map(|&n| {
            let range = if n == 8 {
                "8".to_string()
            } else {
                format!("{}..<{}", n, n + 1)
            };
            let sends = (0..n)
                .map(|k| format!("{}:1", k))
                .collect::<Vec<_>>()
                .join(",");
            let heap = 64 + 16 * n.div_ceil(2) as u32;
            format!(
                "arg0={} in c out {} heap {} sends list={} outshapes {}",
                range,
                outs(n),
                heap,
                sends,
                row_shapes(n)
            )
        })
        .collect();
    let lsp = parse_descriptor(&format!(
        "{}sends              list=0:1,1:1\nletvalues          arg0=<1,2..<3\nletshapes          {}\n\
         outshapes          0=float:f1,bang:- 1=bang:-,float:f1\n",
        head("listspread", "A_DEFFLOAT", &outs(2), "list", 64, 80),
        rows.join(" ; ")
    ))
    .unwrap();
    assert_eq!(lsp.letshapes.len(), 7);
    for s in &lsp.letshapes {
        let n = s.outlets.len();
        assert_eq!(
            s.outshapes.iter().map(|(o, _)| *o).collect::<Vec<_>>(),
            (0..n).collect::<Vec<_>>()
        );
        let last = &s.outshapes[n - 1].1;
        assert_eq!(
            (last[0].sel.as_str(), last[1].sel.as_str()),
            ("bang", "float")
        );
    }
    let b = lsp.box_lets(&[Arg::Num(5.0)]);
    assert_eq!((b.outlets.len(), b.outshapes.len()), (5, 5));
    assert_eq!(lsp.box_lets(&[]).outshapes, lsp.outshapes.as_slice());
}
