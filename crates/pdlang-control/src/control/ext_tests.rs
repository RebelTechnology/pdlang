//! Tests of the external class table: the committed descriptors, the validator's refusals, the size rules and the
//! creation-argument check.

use super::*;

fn text_of(class: &str) -> &'static str {
    let i = ext_class_names()
        .iter()
        .position(|n| *n == class)
        .expect("a committed class");
    DESCRIPTORS[i]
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
    parse_descriptor(&with_line(text_of(class), key, new_line))
        .expect_err("a tampered descriptor must be refused")
}

fn num(n: f64) -> Arg {
    Arg::Num(n)
}

fn sym(s: &str) -> Arg {
    Arg::Sym(s.to_string())
}

fn shape(class: &str) -> (Vec<Let>, Vec<Let>) {
    let c = ext_class(class).unwrap();
    (c.inlets.clone(), c.outlets.clone())
}

#[test]
fn the_ten_committed_descriptors_parse() {
    assert_eq!(
        ext_class_names(),
        vec![
            "atodb~",
            "avg~",
            "bob~",
            "choice",
            "dbtoa~",
            "delta~",
            "lrshift~",
            "peakamp~",
            "phasewrap~",
            "trunc~"
        ]
    );
    assert_eq!(DESCRIPTORS.len(), 10);
    for t in DESCRIPTORS {
        let c = parse_descriptor(t).unwrap();
        assert!(ext_class(&c.name).is_some());
        assert!(c.size > 0 && !c.setup.is_empty() && !c.library.is_empty());
    }
    assert!(ext_class("osc~").is_none());
}

#[test]
fn every_lowered_external_has_an_embedded_descriptor_of_signal_lets() {
    for name in crate::control::PD_LOWERED_EXTERNALS {
        let c = ext_class(name).unwrap_or_else(|| panic!("`{}` has no embedded descriptor", name));
        assert_eq!(c.name, name);
        assert!(!c.inlets.is_empty() && !c.outlets.is_empty(), "{}", name);
        assert_eq!(ExtClass::signal_lets(&c.inlets), c.inlets.len(), "{}", name);
        assert_eq!(
            ExtClass::signal_lets(&c.outlets),
            c.outlets.len(),
            "{}",
            name
        );
        assert_eq!((c.clocks, c.emits_from_perform), (0, false), "{}", name);
        assert_eq!(c.heap_ctor, SizeRule::Const(0), "{}", name);
    }
}

#[test]
fn a_gimme_constructor_takes_any_atoms_and_none_are_dropped() {
    let c = ext_class("phasewrap~").unwrap();
    assert_eq!(c.creation, vec![CreationType::Gimme]);
    assert_eq!(c.check_creation(&[]), Ok(0));
    assert_eq!(c.check_creation(&[num(5.0)]), Ok(0));
    assert_eq!(c.check_creation(&[num(5.0), sym("x"), num(0.0)]), Ok(0));
    assert_eq!(c.heap_ctor_bytes(&[num(5.0)]), Ok(0));
    // the classes without creation arguments drop every one
    assert_eq!(
        ext_class("trunc~").unwrap().check_creation(&[num(5.0)]),
        Ok(1)
    );
    assert_eq!(
        ext_class("delta~")
            .unwrap()
            .check_creation(&[num(1.0), num(2.0)]),
        Ok(2)
    );
    // A_GIMME stands alone
    assert_eq!(
        refused("phasewrap~", "creation", "creation           A_GIMME A_FLOAT"),
        "descriptor of `phasewrap~`: key `creation`: A_GIMME takes the whole argument list, so no other type may be \
         listed with it"
    );
}

#[test]
fn the_let_shapes_come_from_the_descriptors() {
    let s = Let::Signal;
    let f = Let::Control(Some("float".to_string()));
    assert_eq!(shape("avg~"), (vec![s.clone()], vec![f.clone()]));
    assert_eq!(
        shape("bob~"),
        (vec![s.clone(), s.clone(), s.clone()], vec![s.clone()])
    );
    assert_eq!(shape("choice"), (vec![Let::Control(None)], vec![f.clone()]));
    assert_eq!(shape("lrshift~"), (vec![s.clone()], vec![s.clone()]));
    assert_eq!(
        shape("peakamp~"),
        (
            vec![s.clone(), Let::Control(Some("ft1".to_string()))],
            vec![f]
        )
    );
}

#[test]
fn the_other_fields_come_from_the_descriptors() {
    let p = ext_class("peakamp~").unwrap();
    assert_eq!(p.setup, "peakamp_tilde_setup");
    assert_eq!(p.creation, vec![CreationType::DefFloat]);
    assert_eq!(p.methods, vec!["bang", "signal", "dsp", "ft1"]);
    assert_eq!((p.size, p.heap_msg, p.clocks), (88, 0, 1));
    assert!(!p.emits_from_perform);
    let c = ext_class("choice").unwrap();
    assert_eq!(c.heap_ctor, SizeRule::Const(16));
    assert_eq!(c.heap_msg, 16384);
    assert_eq!(c.methods, vec!["list", "add", "clear", "print"]);
    assert!(ext_class("avg~").unwrap().creation.is_empty());
}

#[test]
fn a_missing_repeated_or_unknown_key_is_refused_by_name() {
    assert_eq!(
        refused("avg~", "clocks", ""),
        "descriptor of `avg~`: key `clocks`: missing"
    );
    let rep = format!("{}size 64\n", text_of("avg~"));
    assert_eq!(
        parse_descriptor(&rep).unwrap_err(),
        "descriptor of `avg~`: key `size`: repeated"
    );
    let unk = format!("{}frobnicate 1\n", text_of("avg~"));
    assert_eq!(
        parse_descriptor(&unk).unwrap_err(),
        "descriptor of `avg~`: key `frobnicate`: unknown key"
    );
    assert_eq!(
        refused("avg~", "size", "size"),
        "descriptor of `avg~`: key `size`: has no value"
    );
    assert_eq!(
        parse_descriptor("size 4\n").unwrap_err(),
        "descriptor of `(unnamed)`: key `class`: missing"
    );
}

#[test]
fn a_malformed_let_token_is_refused() {
    for bad in ["x", "c:", "s:float", "c:a:b", "S"] {
        let e = refused("avg~", "inlets", &format!("inlets             {}", bad));
        assert_eq!(
            e,
            format!(
                "descriptor of `avg~`: key `inlets`: malformed let `{}` (expected `s`, `c` or `c:<selector>`)",
                bad
            )
        );
    }
    // An outlet is `s` or `c:<type>`: a bare `c` has no type to give.
    assert_eq!(
        refused("avg~", "outlets", "outlets            c"),
        "descriptor of `avg~`: key `outlets`: malformed let `c` (expected `s`, or `c:<type>`)"
    );
    assert!(parse_descriptor(&with_line(
        text_of("peakamp~"),
        "inlets",
        "inlets             s c:ft1 c"
    ))
    .is_ok());
}

#[test]
fn an_unsupported_alloc_in_perform_variadic_or_pd_line_is_refused() {
    assert_eq!(
        refused("avg~", "alloc_in_perform", "alloc_in_perform   yes"),
        "descriptor of `avg~`: key `alloc_in_perform`: `yes`: an external that allocates in `perform` is not supported"
    );
    assert_eq!(
        refused("avg~", "alloc_in_perform", "alloc_in_perform   maybe"),
        "descriptor of `avg~`: key `alloc_in_perform`: `maybe` is neither `yes` nor `no`"
    );
    assert_eq!(
        refused("avg~", "variadic", "variadic           outlets = arg0 + 1"),
        "descriptor of `avg~`: key `variadic`: `outlets = arg0 + 1`: only `none` is supported"
    );
    assert_eq!(
        refused("avg~", "pd", "pd                 0.56-5 f009fd8d  shim 2"),
        "descriptor of `avg~`: key `pd`: `0.56-5 f009fd8d shim 2` is not `0.56-5 f009fd8d shim 1`: the shim in this \
         compiler is another one"
    );
    assert!(
        refused("avg~", "pd", "pd                 0.57-0 f009fd8d  shim 1").contains("key `pd`")
    );
}

#[test]
fn the_other_malformed_values_are_refused() {
    assert_eq!(
        refused("avg~", "size", "size               -1"),
        "descriptor of `avg~`: key `size`: `-1` is not a non-negative integer"
    );
    assert_eq!(
        refused("avg~", "size", "size               0"),
        "descriptor of `avg~`: key `size`: is 0"
    );
    assert_eq!(
        refused("avg~", "creation", "creation           A_POINTER"),
        "descriptor of `avg~`: key `creation`: `A_POINTER` is not A_FLOAT, A_DEFFLOAT, A_SYMBOL, A_DEFSYM or A_GIMME"
    );
    assert_eq!(
        refused("avg~", "methods", "methods            bang dsp(!"),
        "descriptor of `avg~`: key `methods`: malformed method `dsp(!`"
    );
    assert_eq!(
        refused("avg~", "heap_ctor", "heap_ctor          arg0 + 4"),
        "descriptor of `avg~`: key `heap_ctor`: `arg0 + 4` is not a size rule (`const N`, `arg<i> * c` or `arg<i> * c + d`)"
    );
    assert_eq!(
        refused("avg~", "heap_ctor", "heap_ctor          argx * 4"),
        "descriptor of `avg~`: key `heap_ctor`: `argx` is not an argument reference `arg<i>`"
    );
    assert_eq!(
        refused("avg~", "emits_from_perform", "emits_from_perform 1"),
        "descriptor of `avg~`: key `emits_from_perform`: `1` is neither `yes` nor `no`"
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
}

#[test]
fn the_size_rule_refuses_a_bad_argument_or_size() {
    let r = SizeRule::parse("arg0 * 4 + 8").unwrap();
    assert_eq!(
        r.eval(&[]),
        Err("creation argument 0 is missing".to_string())
    );
    assert_eq!(
        r.eval(&[sym("x")]),
        Err("creation argument 0 (`x`) is a symbol, not a number".to_string())
    );
    assert_eq!(
        r.eval(&[num(-3.0)]),
        Err("creation argument 0 (-3) is negative".to_string())
    );
    assert_eq!(
        r.eval(&[num(f64::NAN)]),
        Err("creation argument 0 (NaN) is not finite".to_string())
    );
    assert!(r.eval(&[num(1e12)]).unwrap_err().contains("outside"));
    assert!(SizeRule::Affine {
        arg: 0,
        mul: 1,
        add: -10
    }
    .eval(&[num(2.0)])
    .unwrap_err()
    .contains("outside"));
    // The class-level wrapper names the class and the box.
    let mut c = ext_class("choice").unwrap().clone();
    c.heap_ctor = r;
    assert_eq!(
        c.heap_ctor_bytes(&[sym("x")]).unwrap_err(),
        "`choice`: the heap rule `heap_ctor` cannot be evaluated for `choice x`: creation argument 0 (`x`) is a symbol, \
         not a number"
    );
    assert_eq!(c.heap_ctor_bytes(&[num(2.0)]), Ok(16));
}

#[test]
fn the_creation_check_follows_pds_marshalling() {
    let pk = ext_class("peakamp~").unwrap();
    assert_eq!(pk.check_creation(&[]), Ok(0));
    assert_eq!(pk.check_creation(&[num(10.0)]), Ok(0));
    assert_eq!(
        pk.check_creation(&[sym("foo")]).unwrap_err(),
        "bad arguments for object `peakamp~ foo`: argument 0 (`foo`) is a symbol, A_DEFFLOAT takes a float; the \
         creation types are (A_DEFFLOAT)"
    );
    // `pd_typedmess` never looks at an argument past the last type: Pd creates the box and drops it.
    assert_eq!(pk.check_creation(&[num(1.0), num(2.0)]), Ok(1));
    assert_eq!(pk.check_creation(&[num(1.0), sym("x"), num(2.0)]), Ok(2));
    // `choice`'s argument is A_DEFFLOAT: none is accepted (0).
    let ch = ext_class("choice").unwrap();
    assert_eq!(ch.check_creation(&[]), Ok(0));
    assert!(ch.check_creation(&[sym("a")]).is_err());
    // A class with no creation type takes any argument and ignores it.
    assert_eq!(
        ext_class("avg~")
            .unwrap()
            .check_creation(&[sym("a"), num(1.0)]),
        Ok(2)
    );
}

#[test]
fn required_and_symbol_creation_types() {
    let mut c = ext_class("peakamp~").unwrap().clone();
    c.creation = vec![CreationType::Float, CreationType::Symbol];
    assert_eq!(
        c.check_creation(&[]).unwrap_err(),
        "bad arguments for object `peakamp~`: argument 0 is missing, A_FLOAT is required; the creation types are \
         (A_FLOAT A_SYMBOL)"
    );
    assert_eq!(
        c.check_creation(&[num(1.0)]).unwrap_err(),
        "bad arguments for object `peakamp~ 1`: argument 1 is missing, A_SYMBOL is required; the creation types are \
         (A_FLOAT A_SYMBOL)"
    );
    assert_eq!(c.check_creation(&[num(1.0), sym("a")]), Ok(0));
    // An unfilled `$` argument reaches a symbol type as the float 0; any other float does not.
    assert_eq!(c.check_creation(&[num(1.0), num(0.0)]), Ok(0));
    assert_eq!(
        c.check_creation(&[num(1.0), num(2.5)]).unwrap_err(),
        "bad arguments for object `peakamp~ 1 2.5`: argument 1 (`2.5`) is a float, A_SYMBOL takes a symbol; the \
         creation types are (A_FLOAT A_SYMBOL)"
    );
    c.creation = vec![CreationType::DefSym];
    assert_eq!(c.check_creation(&[]), Ok(0));
}

#[test]
fn let_kinds_are_the_letters_the_shim_compares_an_instance_against() {
    let kinds = |n: &str| {
        let c = ext_class(n).unwrap();
        (
            ExtClass::let_kinds(&c.inlets),
            ExtClass::let_kinds(&c.outlets),
            ExtClass::signal_lets(&c.inlets),
            ExtClass::signal_lets(&c.outlets),
        )
    };
    assert_eq!(kinds("lrshift~"), ("s".into(), "s".into(), 1, 1));
    assert_eq!(kinds("bob~"), ("sss".into(), "s".into(), 3, 1));
    assert_eq!(kinds("avg~"), ("s".into(), "c".into(), 1, 0));
    assert_eq!(kinds("peakamp~"), ("sc".into(), "c".into(), 1, 0));
    assert_eq!(kinds("choice"), ("c".into(), "c".into(), 0, 0));
    for n in ["atodb~", "dbtoa~", "delta~", "phasewrap~", "trunc~"] {
        assert_eq!(kinds(n), ("s".into(), "s".into(), 1, 1), "{}", n);
    }
}
