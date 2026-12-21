//! libpd / pdlang mode: an `array` / `text` box's creation arguments that Pd's constructor ignores (it posts
//! `warning: ... ignoring extra argument: ...`) are dropped by [`drop_extra_bus_words`], one `extra-arguments`
//! warning per box; a box whose other arguments Pd posts about keeps its refusal, and hvcc mode is unchanged. So are
//! the arguments past the ones a typed Pd creator reads (the control unops, `f`, `stripnote`, `makenote`, the
//! `mtof~` / `ftom~` families, `biquad~`'s sixth on), which Pd drops without a post. The renders against libpd are
//! the `pxarg` rows of the compliance test suite (tests/cases/xargs.mk).
use super::*;
use crate::control::warn;
use crate::pdparse::{parse_patch, CompatMode};
use pdlang_front::ids::NodeId;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// A patch of one box `obj` (node 1) beside an `r pin`.
fn one_box(obj: &str, mode: CompatMode) -> Patch {
    let mut p = parse_patch(&format!(
        "#N canvas 0 50 450 300 12;\n#X obj 10 10 r pin;\n#X obj 10 70 {};\n",
        obj
    ))
    .expect("parses");
    p.compat = mode;
    p
}

fn words(obj: &str) -> Vec<Arg> {
    one_box(obj, CompatMode::Libpd).nodes[1].args.clone()
}

/// Each class shape whose constructor posts "ignoring extra argument", and the box Pd builds.
const SHAPES: [(&str, &str); 21] = [
    ("array define xt 8 9", "array define xt 8"),
    ("array d xt 8 9 x", "array d xt 8"),
    ("text d tt 9", "text d tt"),
    (
        "array define -yrange -1 1 xt 8 9",
        "array define -yrange -1 1 xt 8",
    ),
    ("array define xt foo", "array define xt"),
    ("array size xt 9", "array size xt"),
    ("array sum xt 0 4 9", "array sum xt 0 4"),
    ("array sum xt x", "array sum xt"),
    ("array get xt 0 4 9", "array get xt 0 4"),
    ("array set xt 0 4 9", "array set xt 0 4"),
    ("array max xt 0 4 9", "array max xt 0 4"),
    ("array min xt 0 x 4", "array min xt 0"),
    ("text define tt x", "text define tt"),
    ("text define -k tt x 1", "text define -k tt"),
    ("text size tt 1", "text size tt"),
    ("text get tt 0 1 2", "text get tt 0 1"),
    ("text set tt 0 1 2", "text set tt 0 1"),
    ("text insert tt 0 1", "text insert tt 0"),
    ("text delete tt 1", "text delete tt"),
    ("text tolist tt 9", "text tolist tt"),
    ("text fromlist tt 9", "text fromlist tt"),
];

#[test]
fn each_class_shape_drops_its_extra_arguments_with_one_warning() {
    for mode in PD_MODES {
        for (obj, kept) in SHAPES
            .iter()
            .chain(&[("text sequence tt -g x y", "text sequence tt -g")])
        {
            let p = one_box(obj, mode);
            let (q, w) = drop_extra_bus_words(&p);
            assert_eq!(q.nodes[1].args, words(kept), "{:?} {}", mode, obj);
            assert_eq!(w.len(), 1, "{:?} {}: {:?}", mode, obj, w);
            assert_eq!(
                (w[0].name, w[0].node),
                (warn::EXTRA_ARGUMENTS, Some(NodeId::new(1)))
            );
            assert_eq!(q.nodes[0], p.nodes[0]);
            assert_eq!(q.edges, p.edges);
        }
    }
}

#[test]
fn the_warning_names_the_words_and_the_box_pd_builds() {
    let (_, w) = drop_extra_bus_words(&one_box("array define xt 8 9", CompatMode::Pdlang));
    assert_eq!(
        w[0].text,
        "control: `array` (node 1): the extra argument `9` after `array define xt 8` is ignored (Pd's `array \
         define` posts \"ignoring extra argument\" and builds the box without it)"
    );
    let (_, w) = drop_extra_bus_words(&one_box("text get tt 0 1 2 x", CompatMode::Libpd));
    assert_eq!(
        w[0].text,
        "control: `text` (node 1): the extra arguments `2 x` after `text get tt 0 1` are ignored (Pd's `text get` \
         posts \"ignoring extra argument\" and builds the box without them)"
    );
    // `array d` is Pd's `array define`.
    let (_, w) = drop_extra_bus_words(&one_box("array d xt 8 0.5", CompatMode::Libpd));
    assert!(
        w[0].text
            .contains("`0.5` after `array d xt 8` is ignored (Pd's `array define`"),
        "{}",
        w[0].text
    );
}

/// An unknown flag, a field that is not a number, a subcommand with no such post (`search`), a pointer client
/// (`text get -s`, `text fromlist -s`), `-k` on an array, and a box with every argument read: kept as they are, their
/// refusal the one [`super::super::prims::pd_array_args`] / `text_box` gives today.
#[test]
fn a_box_pd_posts_about_otherwise_keeps_its_refusal() {
    for mode in PD_MODES {
        for obj in [
            "array define -q xt 8 9",
            "array define -k xt 8 9",
            "array sum -q xt 0 4 9",
            "array sum -s st f 0 4 9",
            "array frob xt 9",
            "array sum 0 4 9",
            "array define xt 8",
            "array sum xt 0 4",
            "text define -q tt x",
            "text get tt x 1 2",
            "text get tt 0 x 2",
            "text set tt x 1 2",
            "text get -s st f 0 1 2",
            "text search tt foo",
            "text fromlist -s st f x",
            "text sequence tt -g -w 2 x",
            "text sequence tt -q x",
            "text frob tt x",
            "text size 1",
            "text get tt 0 1",
        ] {
            let p = one_box(obj, mode);
            let (q, w) = drop_extra_bus_words(&p);
            assert_eq!(q, p, "{:?} {}", mode, obj);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
        }
    }
}

#[test]
fn hvcc_mode_is_unchanged() {
    for (obj, _) in SHAPES.iter().chain(&TYPED) {
        let p = one_box(obj, CompatMode::Hvcc);
        let (q, w) = drop_extra_bus_words(&p);
        assert_eq!(q, p, "{}", obj);
        assert!(w.is_empty(), "{}: {:?}", obj, w);
    }
}

/// Each typed class whose Pd creator drops the arguments past the ones it reads without a post (`pd_typedmess`,
/// src/m_class.c 1094-1156; `biquad~`'s `sigbiquad_list` reads five), and the box Pd builds.
const TYPED: [(&str, &str); 28] = [
    ("abs 1", "abs"),
    ("sin 1 2", "sin"),
    ("cos x", "cos"),
    ("tan 1", "tan"),
    ("atan 1", "atan"),
    ("exp 1", "exp"),
    ("sqrt 2", "sqrt"),
    ("wrap 1", "wrap"),
    ("stripnote 1", "stripnote"),
    ("mtof~ 3", "mtof~"),
    ("ftom~ 3", "ftom~"),
    ("dbtorms~ 1", "dbtorms~"),
    ("rmstodb~ 1", "rmstodb~"),
    ("dbtopow~ 1", "dbtopow~"),
    ("powtodb~ 1 x", "powtodb~"),
    ("f 1 2 3", "f 1"),
    ("float 1 x", "float 1"),
    ("i 1 2", "i 1"),
    ("int 1 x", "int 1"),
    ("spigot 1 2", "spigot 1"),
    ("moses 1 2", "moses 1"),
    ("swap 1 2", "swap 1"),
    ("change 1 2", "change 1"),
    ("makenote 60 100 3", "makenote 60 100"),
    ("makenote 60 100 3 x", "makenote 60 100"),
    ("biquad~ 1 2 3 4 5 6", "biquad~ 1 2 3 4 5"),
    ("biquad~ 1 2 3 4 5 6 x", "biquad~ 1 2 3 4 5"),
    ("biquad~ 1 x 3 4 5 6", "biquad~ 1 x 3 4 5"),
];

#[test]
fn each_typed_class_drops_what_its_creator_never_reads() {
    for mode in PD_MODES {
        for (obj, kept) in TYPED {
            let p = one_box(obj, mode);
            let (q, w) = drop_extra_bus_words(&p);
            assert_eq!(q.nodes[1].args, words(kept), "{:?} {}", mode, obj);
            assert_eq!(q.nodes[1].name, p.nodes[1].name);
            assert_eq!(w.len(), 1, "{:?} {}: {:?}", mode, obj, w);
            assert_eq!(
                (w[0].name, w[0].node),
                (warn::EXTRA_ARGUMENTS, Some(NodeId::new(1)))
            );
            assert!(w[0].text.contains("without a post"), "{}", w[0].text);
            assert_eq!(q.nodes[0], p.nodes[0]);
            assert_eq!(q.edges, p.edges);
        }
    }
}

#[test]
fn the_typed_warning_says_pd_ignores_them_without_a_post() {
    let text = |obj: &str| {
        drop_extra_bus_words(&one_box(obj, CompatMode::Libpd)).1[0]
            .text
            .clone()
    };
    assert_eq!(
        text("sqrt 2"),
        "control: `sqrt` (node 1): the extra argument `2` after `sqrt` is ignored (Pd's `sqrt` reads no creation \
         argument and ignores it without a post)"
    );
    assert_eq!(
        text("f 1 2 3"),
        "control: `f` (node 1): the extra arguments `2 3` after `f 1` are ignored (Pd's `f` reads only its first \
         creation argument and ignores them without a post)"
    );
    assert_eq!(
        text("makenote 60 100 3"),
        "control: `makenote` (node 1): the extra argument `3` after `makenote 60 100` is ignored (Pd's `makenote` \
         reads only its first 2 creation arguments and ignores it without a post)"
    );
    assert_eq!(
        text("biquad~ 1 2 3 4 5 6"),
        "control: `biquad~` (node 1): the extra argument `6` after `biquad~ 1 2 3 4 5` is ignored (Pd's `biquad~` \
         reads only its first 5 creation arguments and ignores it without a post)"
    );
}

/// A read slot holding an atom Pd's typed creator refuses (Pd does not create the box), a box with every argument
/// read, and the classes whose creator reads its arguments or that pdlang already builds with them (`clip`,
/// `random`, the control `mtof` family, `pipe`, the binop `log`): kept as they are.
#[test]
fn a_box_with_a_bad_read_slot_or_no_extra_argument_is_kept() {
    for mode in PD_MODES {
        for obj in [
            "f x 1",
            "int x 2",
            "makenote 60 x 3",
            "moses x 1",
            "f 1",
            "sqrt",
            "makenote 60 100",
            "biquad~ 1 2 3 4 5",
            "clip 0 1 2",
            "random 4 5",
            "mtof 3",
            "pipe 1 2",
            "log 2 3",
        ] {
            let p = one_box(obj, mode);
            let (q, w) = drop_extra_bus_words(&p);
            assert_eq!(q, p, "{:?} {}", mode, obj);
            assert!(w.is_empty(), "{:?} {}: {:?}", mode, obj, w);
        }
    }
}
