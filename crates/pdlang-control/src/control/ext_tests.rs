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
fn the_fifty_six_committed_descriptors_parse() {
    assert_eq!(
        ext_class_names(),
        vec![
            "Clip~",
            "Pow~",
            "accum",
            "acos",
            "acosh",
            "asin",
            "asinh",
            "atanh",
            "atodb~",
            "avg~",
            "bob~",
            "cartopol",
            "change~",
            "choice",
            "cosh",
            "cross~",
            "dbtoa~",
            "degrade~",
            "deltaclip~",
            "delta~",
            "downsamp~",
            "linedrive",
            "lores~",
            "lrshift~",
            "maximum",
            "maximum~",
            "mean",
            "minimum",
            "minimum~",
            "modulo~",
            "mstosamps~",
            "onepole~",
            "overdrive~",
            "peak",
            "peakamp~",
            "phaseshift~",
            "phasewrap~",
            "poltocar",
            "rdiv",
            "rdiv~",
            "reson~",
            "rminus",
            "rminus~",
            "round~",
            "sampstoms~",
            "scale",
            "scale~",
            "sinh",
            "split",
            "svf~",
            "thresh~",
            "trapezoid~",
            "triangle~",
            "trough",
            "trunc~",
            "zerox~"
        ]
    );
    assert_eq!(DESCRIPTORS.len(), 56);
    for t in DESCRIPTORS {
        let c = parse_descriptor(t).unwrap();
        assert!(ext_class(&c.name).is_some());
        assert!(c.size > 0 && !c.setup.is_empty() && !c.library.is_empty());
    }
    assert!(ext_class("osc~").is_none());
}

#[test]
fn every_lowered_external_has_an_embedded_descriptor_of_signal_lets_but_a_mixed_ones_outlet() {
    assert_eq!(crate::control::PD_LOWERED_EXTERNALS.len(), 35);
    for name in crate::control::PD_LOWERED_EXTERNALS {
        let c = ext_class(name).unwrap_or_else(|| panic!("`{}` has no embedded descriptor", name));
        assert_eq!(c.name, name);
        assert!(!c.inlets.is_empty() && !c.outlets.is_empty(), "{}", name);
        let mixed = crate::control::PD_LOWERED_MIXED_EXTERNALS.contains(&name);
        // `peakamp~`'s second inlet forwards a float to its `ft1` method: the other lowered classes' inlets are all signal
        let control_inlets = if name == "peakamp~" { 1 } else { 0 };
        assert_eq!(
            ExtClass::signal_lets(&c.inlets) + control_inlets,
            c.inlets.len(),
            "{}",
            name
        );
        // `mstosamps~` and `sampstoms~` have one signal outlet and a control outlet that only their float method sends
        // from, which no lowered path reaches (the lowering refuses an edge out of it)
        let float_method_converter = matches!(name, "mstosamps~" | "sampstoms~");
        if float_method_converter {
            assert_eq!(
                c.outlets,
                vec![Let::Signal, Let::Control(Some("float".to_string()))],
                "{}",
                name
            );
        } else {
            assert_eq!(
                ExtClass::signal_lets(&c.outlets),
                if mixed { 0 } else { c.outlets.len() },
                "{}",
                name
            );
        }
        // one clock (`peakamp~`'s), set from `perform` and fired by the queue: nothing sends from `perform` itself
        assert_eq!(
            (c.clocks, c.emits_from_perform),
            (u32::from(name == "peakamp~"), false),
            "{}",
            name
        );
        assert_eq!(c.heap_ctor, SizeRule::Const(0), "{}", name);
    }
}

#[test]
fn every_lowered_control_external_has_an_embedded_descriptor_of_control_lets_and_float_outlets() {
    assert_eq!(crate::control::PD_LOWERED_CONTROL_EXTERNALS.len(), 21);
    for name in crate::control::PD_LOWERED_CONTROL_EXTERNALS {
        let c = ext_class(name).unwrap_or_else(|| panic!("`{}` has no embedded descriptor", name));
        assert_eq!(c.name, name);
        assert_eq!(
            ExtClass::signal_lets(&c.inlets) + ExtClass::signal_lets(&c.outlets),
            0,
            "{}",
            name
        );
        // every outlet sends a float, except `linedrive`'s one, which sends a list of two, and `scale`'s, an untyped one
        // that sends a list of one; `peak` and `trough` have three, `mean`, `poltocar`, `cartopol`, `split`, `maximum` and
        // `minimum` two, the others one
        let outlets = match name {
            "peak" | "trough" => 3,
            "mean" | "poltocar" | "cartopol" | "split" | "maximum" | "minimum" => 2,
            _ => 1,
        };
        let kind = match name {
            "linedrive" => Let::Control(Some("list2".to_string())),
            "scale" => Let::Control(Some("list1".to_string())),
            _ => Let::Control(Some("float".to_string())),
        };
        assert_eq!(c.outlets, vec![kind; outlets], "{}", name);
        assert_eq!((c.clocks, c.emits_from_perform), (0, false), "{}", name);
        assert!(c.sends.is_some(), "{}", name);
        assert!(
            !crate::control::PD_LOWERED_EXTERNALS.contains(&name),
            "{}",
            name
        );
    }
    // `rdiv` / `rminus` / `poltocar` / `cartopol` / `maximum` / `minimum` make their right inlet and `split` its two with
    // `floatinlet_new`: the descriptor names the selector `float`, which is one of the class's own slots and no forwarded
    // method (a write into the object: `ext_q.rs`)
    let float_inlet = || Let::Control(Some("float".to_string()));
    for name in [
        "rdiv", "rminus", "poltocar", "cartopol", "maximum", "minimum",
    ] {
        let c = ext_class(name).unwrap();
        assert_eq!(
            c.inlets,
            vec![Let::Control(None), float_inlet()],
            "{}",
            name
        );
    }
    assert_eq!(
        ext_class("split").unwrap().inlets,
        vec![Let::Control(None), float_inlet(), float_inlet()]
    );
    // `accum` and `peak` / `trough` make their inlets with `inlet_new(.., &s_float, gensym("ft1"))`: the selector is a
    // method of the class, which the queue calls with the float
    let ctl = |s: &str| Let::Control(Some(s.to_string()));
    assert_eq!(
        ext_class("accum").unwrap().inlets,
        vec![Let::Control(None), ctl("ft1"), ctl("ft2")]
    );
    for name in ["peak", "trough"] {
        assert_eq!(
            ext_class(name).unwrap().inlets,
            vec![Let::Control(None), ctl("ft1")],
            "{}",
            name
        );
    }
    assert_eq!(ext_class("mean").unwrap().inlets, vec![Let::Control(None)]);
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
fn zerox_has_one_signal_inlet_two_signal_outlets_and_an_optional_volume() {
    let s = Let::Signal;
    assert_eq!(shape("zerox~"), (vec![s.clone()], vec![s.clone(), s]));
    let c = ext_class("zerox~").unwrap();
    assert_eq!(c.setup, "zerox_tilde_setup");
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

/// The reader's bound on a list outlet is the shim's outlet hook buffer: the two constants are the same number.
#[test]
fn the_list_outlet_bound_is_the_shims_outlet_hook_buffer() {
    let c = include_str!("../../../../externals/shim/pdshim.c");
    assert!(
        c.contains(&format!(
            "#define PDLANG_EXT_OUTLET_MAX {}\n",
            LIST_OUTLET_MAX
        )),
        "the shim's PDLANG_EXT_OUTLET_MAX is not {}",
        LIST_OUTLET_MAX
    );
    assert_eq!(LIST_OUTLET_MAX, 64);
}

#[test]
fn a_list_outlet_carries_its_length_one_to_sixty_four() {
    let with_outlet = |tok: &str| {
        parse_descriptor(&with_line(
            text_of("linedrive"),
            "outlets",
            &format!("outlets            {}", tok),
        ))
    };
    // the committed one: a list of two floats
    let c = ext_class("linedrive").unwrap();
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
    // a list of one is a length too (`scale`'s outlet: what a float or a bang in sends)
    assert_eq!(
        with_outlet("c:list1").unwrap().outlets[0].list_len(),
        Some(1)
    );
    let s = ext_class("scale").unwrap();
    assert_eq!(s.outlets[0].list_len(), Some(1));
    // a length past the shim's outlet hook buffer (64), no length, a zero or non-decimal one are refused
    for bad in [
        "c:list65", "c:list0", "c:list", "c:list02", "c:list01", "c:list+2", "c:list2x", "c:listx",
        "c:list-2",
    ] {
        assert_eq!(
            with_outlet(bad).unwrap_err(),
            format!(
                "descriptor of `linedrive`: key `outlets`: malformed list outlet `{}` (expected `c:list<N>`, N the atoms of \
                 every list it sends, 1 to 64)",
                bad
            )
        );
    }
    // an inlet token is no outlet type: `c:list` there is a forwarded selector
    assert!(parse_descriptor(&with_line(
        text_of("linedrive"),
        "inlets",
        "inlets             c c:list"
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

fn scalar(inlet: usize, arg: Option<usize>, default: f64, min: Option<f64>) -> InletScalar {
    InletScalar {
        inlet,
        arg,
        default,
        min,
    }
}

/// `maximum~`'s descriptor with its `inlet_scalars` line replaced.
fn max_with(line: &str) -> Result<ExtClass, String> {
    parse_descriptor(&with_line(text_of("maximum~"), "inlet_scalars", line))
}

#[test]
fn the_committed_inlet_scalars_are_what_the_constructors_give() {
    let of = |n: &str| ext_class(n).unwrap().inlet_scalars.clone();
    for n in [
        "maximum~", "minimum~", "rdiv~", "rminus~", "modulo~", "Pow~",
    ] {
        assert_eq!(of(n), vec![scalar(1, Some(0), 0.0, None)], "{}", n);
    }
    assert_eq!(of("downsamp~"), vec![scalar(1, Some(0), 1.0, Some(1.0))]);
    for n in ["Clip~", "thresh~"] {
        assert_eq!(
            of(n),
            vec![scalar(1, Some(0), 0.0, None), scalar(2, Some(1), 0.0, None)],
            "{}",
            n
        );
    }
    // the sample-rate ratio and the bit depth default to 1 and 24, not 0
    assert_eq!(
        of("degrade~"),
        vec![
            scalar(1, Some(0), 1.0, None),
            scalar(2, Some(1), 24.0, None)
        ]
    );
    // a class whose constructor gives no inlet a value has none
    for n in ["atodb~", "bob~", "lrshift~", "phasewrap~", "avg~"] {
        assert!(of(n).is_empty(), "{}", n);
    }
}

#[test]
fn an_inlet_scalar_is_the_creation_argument_or_its_default() {
    let at = |n: &str, inlet: usize, args: &[Arg]| ext_class(n).unwrap().inlet_scalar(inlet, args);
    assert_eq!(at("maximum~", 1, &[]), Some(0.0));
    assert_eq!(at("maximum~", 1, &[num(5.0)]), Some(5.0));
    assert_eq!(at("maximum~", 1, &[num(-2.5), num(9.0)]), Some(-2.5));
    // the main inlet has no record, and neither has a class that records none
    assert_eq!(at("maximum~", 0, &[num(5.0)]), None);
    assert_eq!(at("atodb~", 0, &[num(5.0)]), None);
    // a symbol is refused elsewhere; the record answers with the default
    assert_eq!(at("maximum~", 1, &[sym("x")]), Some(0.0));
    // `downsamp~` keeps its factor at 1 or more
    assert_eq!(at("downsamp~", 1, &[]), Some(1.0));
    assert_eq!(at("downsamp~", 1, &[num(0.5)]), Some(1.0));
    assert_eq!(at("downsamp~", 1, &[num(4.0)]), Some(4.0));
    // each inlet takes its own argument; an absent one is its own default
    assert_eq!(at("degrade~", 1, &[]), Some(1.0));
    assert_eq!(at("degrade~", 2, &[]), Some(24.0));
    assert_eq!(at("degrade~", 1, &[num(0.5)]), Some(0.5));
    assert_eq!(at("degrade~", 2, &[num(0.5)]), Some(24.0));
    assert_eq!(at("degrade~", 2, &[num(0.5), num(8.0)]), Some(8.0));
    assert_eq!(at("Clip~", 1, &[num(-1.0), num(1.0)]), Some(-1.0));
    assert_eq!(at("Clip~", 2, &[num(-1.0), num(1.0)]), Some(1.0));
    assert_eq!(at("Clip~", 2, &[num(-1.0)]), Some(0.0));
}

#[test]
fn a_constant_inlet_scalar_and_the_absent_line_parse() {
    assert!(max_with("").unwrap().inlet_scalars.is_empty());
    let c = max_with("inlet_scalars      1=const:0.5").unwrap();
    assert_eq!(c.inlet_scalars, vec![scalar(1, None, 0.5, None)]);
    assert_eq!(c.inlet_scalar(1, &[num(9.0)]), Some(0.5));
    // an `A_GIMME` constructor takes an argument at any position
    let g = parse_descriptor(&with_line(
        text_of("Clip~"),
        "inlet_scalars",
        "inlet_scalars      1=arg5:2",
    ))
    .unwrap();
    assert_eq!(g.inlet_scalars, vec![scalar(1, Some(5), 2.0, None)]);
}

#[test]
fn a_bad_inlet_scalars_line_is_refused_naming_the_entry() {
    let err = |line: &str| max_with(&format!("inlet_scalars      {}", line)).unwrap_err();
    // an inlet past the lets, and an inlet that is not a signal inlet
    assert_eq!(
        err("2=arg0:0"),
        "descriptor of `maximum~`: key `inlet_scalars`: `2=arg0:0`: inlet 2 is past the 2 inlets of the class"
    );
    assert_eq!(
        parse_descriptor(&format!(
            "{}inlet_scalars      1=arg0:0\n",
            text_of("peakamp~")
        ))
        .unwrap_err(),
        "descriptor of `peakamp~`: key `inlet_scalars`: `1=arg0:0`: inlet 1 is not a signal inlet"
    );
    // an argument past the creation types, and one that is not a float
    assert_eq!(
        err("1=arg1:0"),
        "descriptor of `maximum~`: key `inlet_scalars`: `1=arg1:0`: argument 1 is past the creation types (1 listed)"
    );
    let sym_creation = with_line(
        text_of("maximum~"),
        "creation",
        "creation           A_DEFSYM",
    );
    assert_eq!(
        parse_descriptor(&sym_creation).unwrap_err(),
        "descriptor of `maximum~`: key `inlet_scalars`: `1=arg0:0`: argument 0 is A_DEFSYM, not a float"
    );
    // a class with no creation type has no argument to bind
    let none = with_line(text_of("maximum~"), "creation", "creation           (none)");
    assert!(parse_descriptor(&none)
        .unwrap_err()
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
            err(bad).contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            err(bad)
        );
    }
    assert_eq!(
        err("1=arg0:nan"),
        "descriptor of `maximum~`: key `inlet_scalars`: `nan` in `1=arg0:nan` is not a finite number"
    );
    assert!(err("1=arg0:0:minx").contains("`x` in `1=arg0:0:minx` is not a finite number"));
    assert_eq!(
        err("1=arg0:0 1=const:2"),
        "descriptor of `maximum~`: key `inlet_scalars`: inlet 1 is listed twice"
    );
    assert_eq!(
        err(""),
        "descriptor of `maximum~`: key `inlet_scalars`: has no value"
    );
}

/// Every committed descriptor, read from the repository at test time (not the embedded ones): (class, text), by file name.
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

/// The committed descriptor of `class` with its `sends` line replaced (removed when `line` is empty).
fn with_sends(class: &str, line: &str) -> Result<ExtClass, String> {
    let text = committed_descriptors()
        .into_iter()
        .find(|(c, _)| c == class)
        .expect("a committed class")
        .1;
    parse_descriptor(&with_line(&text, "sends", line))
}

/// The most messages one call sends, per control class: what `harness/ext_descgen.py` measures (`None`: a count that depends
/// on the state the object holds). `split` sends from one of its two outlets on each call, and its bound adds both.
const CONTROL_MESSAGES_PER_CALL: [(&str, Option<u32>); 28] = [
    ("accum", Some(1)),
    ("acos", Some(1)),
    ("acosh", Some(1)),
    ("asin", Some(1)),
    ("asinh", Some(1)),
    ("atanh", Some(1)),
    ("cartopol", Some(2)),
    ("choice", Some(1)),
    ("cosh", Some(1)),
    ("flush", None),
    ("linedrive", Some(1)),
    ("listfunnel", None),
    ("maximum", Some(2)),
    ("mean", Some(2)),
    ("midiflush", None),
    ("midiformat", Some(3)),
    ("minimum", Some(2)),
    ("peak", Some(3)),
    ("poltocar", Some(2)),
    ("rdiv", Some(1)),
    ("rminus", Some(1)),
    ("scale", Some(1)),
    ("sinh", Some(1)),
    ("split", Some(2)),
    ("trough", Some(3)),
    ("xbendout", Some(3)),
    ("xbendout2", Some(3)),
    ("xnoteout", Some(3)),
];

#[test]
fn every_committed_descriptor_parses_and_the_control_classes_state_their_sends() {
    let all = committed_descriptors();
    assert_eq!(all.len(), 68);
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
            control.push((stem.as_str(), c.messages_per_call()));
        } else {
            assert_eq!(c.messages_per_call(), None, "{}", stem);
        }
    }
    assert_eq!(control, CONTROL_MESSAGES_PER_CALL.to_vec());
}

#[test]
fn the_sends_of_a_class_are_per_method_and_per_outlet() {
    let sends = |class: &str| {
        committed_descriptors()
            .iter()
            .find(|(c, _)| c == class)
            .map(|(_, t)| parse_descriptor(t).unwrap().sends.unwrap())
            .unwrap()
    };
    let m = |selector: &str, outlets: &[(usize, SendCount)]| MethodSends {
        selector: selector.to_string(),
        outlets: outlets.to_vec(),
    };
    let one = SendCount::Bounded(1);
    assert_eq!(
        sends("poltocar"),
        vec![
            m("bang", &[(0, one), (1, one)]),
            m("float", &[(0, one), (1, one)])
        ]
    );
    assert_eq!(
        sends("peak"),
        vec![
            m("bang", &[(0, one)]),
            m("float", &[(0, one), (1, one), (2, one)]),
            m("ft1", &[(0, one), (1, one), (2, one)])
        ]
    );
    assert_eq!(
        sends("xnoteout"),
        vec![
            m("bang", &[(0, SendCount::Bounded(3))]),
            m("float", &[(0, SendCount::Bounded(3))])
        ]
    );
    assert_eq!(
        sends("flush"),
        vec![
            m(
                "bang",
                &[(0, SendCount::Unbounded), (1, SendCount::Unbounded)]
            ),
            m("float", &[(0, one), (1, one)]),
            m("clear", &[])
        ]
    );
    // a method that sends nothing is listed, as `none`
    assert_eq!(sends("accum")[2], m("ft1", &[]));
    assert_eq!(sends("flush")[0].total(), None);
    assert_eq!(sends("peak")[1].total(), Some(3));
}

#[test]
fn a_bad_sends_line_is_refused_naming_the_entry() {
    let err =
        |line: &str| with_sends("maximum", &format!("sends              {}", line)).unwrap_err();
    let ok = "bang=0:1,1:1 float=0:1,1:1 list=0:1,1:1";
    assert!(with_sends("maximum", &format!("sends              {}", ok)).is_ok());
    // a selector that is not a method
    assert_eq!(
        err(&format!("{} foo=0:1", ok)),
        "descriptor of `maximum`: key `sends`: `foo=0:1`: `foo` is not one of the methods of the class"
    );
    // an outlet past the lets, and one that is a signal outlet
    assert_eq!(
        err("bang=2:1 float=0:1 list=0:1"),
        "descriptor of `maximum`: key `sends`: `bang=2:1`: outlet 2 is past the 2 outlets of the class"
    );
    let signal = with_line(
        &committed_descriptors()
            .into_iter()
            .find(|(c, _)| c == "lrshift~")
            .unwrap()
            .1,
        "methods",
        "methods            bang",
    );
    assert_eq!(
        parse_descriptor(&format!("{}sends              bang=0:1\n", signal)).unwrap_err(),
        "descriptor of `lrshift~`: key `sends`: `bang=0:1`: outlet 0 is a signal outlet"
    );
    // a zero count, and a count that is not a positive integer or `unbounded`
    assert_eq!(
        err("bang=0:0 float=0:1 list=0:1"),
        "descriptor of `maximum`: key `sends`: `bang=0:0`: the count of outlet 0 is 0 (a method that sends nothing from an outlet has no entry for it)"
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
            err(bad).contains(&format!("malformed entry `{}`", bad)),
            "{}: {}",
            bad,
            err(bad)
        );
    }
    // a method listed twice, an outlet listed twice for one method, a method left out
    assert_eq!(
        err(&format!("{} bang=0:1", ok)),
        "descriptor of `maximum`: key `sends`: method `bang` is listed twice"
    );
    assert_eq!(
        err("bang=0:1,0:2 float=0:1 list=0:1"),
        "descriptor of `maximum`: key `sends`: `bang=0:1,0:2`: outlet 0 is listed twice for `bang`"
    );
    assert_eq!(
        err("bang=0:1 float=0:1"),
        "descriptor of `maximum`: key `sends`: method `list` has no entry"
    );
    assert_eq!(
        err("(none)"),
        "descriptor of `maximum`: key `sends`: method `bang` has no entry"
    );
    assert_eq!(
        err(""),
        "descriptor of `maximum`: key `sends`: has no value"
    );
    // the key may be written once
    let twice = format!(
        "{}sends              bang=none\n",
        committed_descriptors()
            .into_iter()
            .find(|(c, _)| c == "maximum")
            .unwrap()
            .1
    );
    assert_eq!(
        parse_descriptor(&twice).unwrap_err(),
        "descriptor of `maximum`: key `sends`: repeated"
    );
}

#[test]
fn a_class_without_a_sends_line_has_no_bound_and_unbounded_counts_have_none_either() {
    let c = with_sends("maximum", "").unwrap();
    assert_eq!(c.sends, None);
    assert_eq!(c.messages_per_call(), None);
    let c = with_sends(
        "maximum",
        "sends              bang=0:unbounded float=none list=1:2",
    )
    .unwrap();
    assert_eq!(c.messages_per_call(), None);
    let c = with_sends(
        "maximum",
        "sends              bang=none float=none list=1:2,0:1",
    )
    .unwrap();
    assert_eq!(c.messages_per_call(), Some(3));
    // the outlets of an entry may come in any order; the parsed entry is ascending
    assert_eq!(
        c.sends.unwrap()[2].outlets,
        vec![(0, SendCount::Bounded(1)), (1, SendCount::Bounded(2))]
    );
}

/// `scale`: up to five creation floats set its five `floatinlet_new` inlets, a `list` method scales every float it gets
/// and sends as many (so the outlet is a `list1` and a list of more floats is not lowered), its message heap is the
/// 16 bytes of the new buffer a resize allocates before it frees the old one.
#[test]
fn scale_is_a_class_with_a_list_method_a_one_atom_outlet_and_five_float_inlets() {
    let c = ext_class("scale").unwrap();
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
    assert_eq!(c.messages_per_call(), Some(1));
    assert!(c.sends_the_list_it_got());
    // no other class is one: `linedrive` sends a list of two, `choice` and `maximum` have a list method and float outlets
    for other in ["linedrive", "choice", "maximum", "mean", "peak", "atanh"] {
        assert!(
            !ext_class(other).unwrap().sends_the_list_it_got(),
            "{}",
            other
        );
    }
    // up to five numbers, any more are read and dropped by the class itself (A_GIMME)
    assert_eq!(c.check_creation(&[]), Ok(0));
    assert_eq!(
        c.check_creation(&[num(0.0), num(10.0), num(0.0), num(100.0), num(2.0)]),
        Ok(0)
    );
}
