//! `clone`'s expansion in the pd modes ([`super`]): the reading of its arguments, the refusals with their code and
//! text, the router, and the loaded patch (the renders against libpd are the compliance suite's p369 rows,
//! tests/cases/clone.mk).

use super::*;
use crate::pdparse::{Arg, CompatMode, Patch};
use crate::pdtree::{load_patch_file_mode, LoadError, LoadInfo};

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn atoms(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

fn spec(s: &str) -> Spec {
    match read(&atoms(s)) {
        Ok(Read::Spec(x)) => x,
        r => panic!("{s}: {r:?}"),
    }
}

fn refusal(s: &str) -> Refusal {
    match read(&atoms(s)) {
        Err(e) => e,
        r => panic!("{s}: expected a refusal, got {r:?}"),
    }
}

#[test]
fn the_arguments_are_read_as_clone_new_reads_them() {
    assert_eq!(read(&[]), Ok(Read::Empty));
    let s = spec("abs 3 7 x");
    assert_eq!(
        (
            s.start,
            s.suppress,
            s.name.as_str(),
            s.n,
            &s.args,
            s.args_at
        ),
        (0, false, "abs", 3, &atoms("7 x"), 2)
    );
    assert_eq!(s.instance_args(2), atoms("2 7 x"));
    // the count before the name
    let s = spec("3 abs 7");
    assert_eq!((s.name.as_str(), s.n, &s.args), ("abs", 3, &atoms("7")));
    // `-s` and `-x`, in any order
    let s = spec("-x -s 5 abs 2 9");
    assert_eq!((s.start, s.suppress, s.n, s.args_at), (5, true, 2, 5));
    assert_eq!(s.instance_args(1), atoms("9"));
    let s = spec("-s 5 abs 2");
    assert_eq!(s.instance_args(1), atoms("6"));
}

#[test]
fn each_form_the_expansion_does_not_build_is_refused_with_its_code() {
    for f in ["-d", "-di", "-do"] {
        assert_eq!(
            refusal(&format!("{f} abs 2")),
            (
                Code::ClassNotLowered,
                format!("clone: the flag `{f}` (multichannel signals) is not lowered by pdlang")
            )
        );
    }
    for (args, why) in [
        ("-q abs 2", "`-q` is not a flag of `clone`"),
        ("-s abs 2", "`-s` is not followed by a number"),
        ("abs", "no abstraction name and number of instances"),
        ("2 3", "no abstraction name"),
    ] {
        assert_eq!(
            refusal(args),
            (
                Code::BadArgument,
                format!(
                    "clone: {why}: vanilla Pd posts \"usage: clone [flags] <name> <number> [arguments]\" and \
                     creates no box"
                )
            ),
            "{args}"
        );
    }
    for (args, count) in [
        ("abs 0", "0"),
        ("abs 2.5", "2.5"),
        ("abs -2", "-2"),
        ("foo bar", "foo"),
    ] {
        assert_eq!(
            refusal(args),
            (
                Code::BadArgument,
                format!(
                    "clone: the number of instances must be an integer of 1 or more, written in the patch \
                     (`{count}` here)"
                )
            ),
            "{args}"
        );
    }
    for start in ["1.5", "-1", "16777217"] {
        assert_eq!(
            refusal(&format!("-s {start} abs 2")),
            (
                Code::BadArgument,
                format!(
                    "clone: the first instance number (`-s {start}`) must be an integer from 0 to 16777216, \
                     written in the patch"
                )
            )
        );
    }
    assert_eq!(refusal("-s 16777216 abs 2").0, Code::BadArgument);
    assert!(read(&atoms("-s 16777215 abs 2")).is_ok());
}

#[test]
fn a_message_of_a_method_not_built_is_refused_by_name() {
    let m = |s: &str| vec![atoms(s)];
    for (msg, why) in [
        (
            "resize 4",
            ": the number of instances is fixed when the patch is loaded",
        ),
        (
            "next 1",
            " (the instance it reaches depends on the clone's round-robin phase)",
        ),
        (
            "this 1",
            " (the instance it reaches depends on the clone's round-robin phase)",
        ),
        (
            "set 2",
            " (the instance it reaches depends on the clone's round-robin phase)",
        ),
        ("fwd all 9", ""),
    ] {
        let first = msg.split(' ').next().unwrap();
        assert_eq!(
            message_refusal(&m(msg)),
            Some((
                Code::ClassNotLowered,
                format!("clone: a message `{first}` to a clone is not lowered by pdlang{why}")
            )),
            "{msg}"
        );
    }
    assert_eq!(
        message_refusal(&m("all bang")).map(|r| r.0),
        Some(Code::ClassNotLowered)
    );
    for msg in ["all 4", "all", "1 5", "vis 0 1", "x 1", "bang"] {
        assert_eq!(message_refusal(&m(msg)), None, "{msg}");
    }
    // any message of the box
    assert!(message_refusal(&[atoms("1 5"), atoms("resize 2")]).is_some());
}

#[test]
fn ports_are_ranked_by_x_equal_x_in_reverse_file_order() {
    let (ins, outs) = port_kinds(&[
        ("inlet", 100.0),
        ("inlet~", 10.0),
        ("outlet", 50.0),
        ("inlet", 10.0),
    ]);
    // the two at x 10: the later one (a control inlet) first
    assert_eq!(ins, vec![false, true, false]);
    assert_eq!(outs, vec![false]);
}

#[test]
fn the_router_has_one_inlet_and_its_boxes_per_inlet_and_one_prepend_per_outlet_and_instance() {
    let r = router(1, 1, 2, 5, false);
    assert_eq!(r.head, vec!["#X obj 10 10 inlet".to_string()]);
    let objs: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X obj"))
        .map(|t| t.splitn(5, ' ').nth(4).unwrap())
        .collect();
    assert_eq!(
        objs,
        vec![
            "route all",
            "route bang",
            "t a a",
            "route 5 6",
            "list prepend 5",
            "list prepend 6",
            "outlet"
        ]
    );
    // boxes: 0 inlet, 1-2 the instances, 3 route all, 4 route bang, 5 t, 6 route 5 6, 7-8 list prepend, 9 outlet;
    // instance 0 on the trigger's right outlet
    let wires = [
        "#X connect 0 0 3 0",
        "#X connect 3 0 4 0",
        "#X connect 4 1 5 0",
        "#X connect 3 1 6 0",
        "#X connect 5 1 1 0",
        "#X connect 6 0 1 0",
        "#X connect 5 0 2 0",
        "#X connect 6 1 2 0",
        "#X connect 1 0 7 0",
        "#X connect 7 0 9 0",
        "#X connect 2 0 8 0",
        "#X connect 8 0 9 0",
    ];
    let got: Vec<&str> = r
        .tail
        .iter()
        .filter(|t| t.starts_with("#X connect"))
        .map(|t| t.as_str())
        .collect();
    assert_eq!(got, wires);
    // an abstraction with no inlet: one inlet wired to nothing
    let r = router(0, 0, 3, 0, false);
    assert_eq!(r.head.len(), 1);
    assert!(r.tail.is_empty(), "{:?}", r.tail);
    // nor does the phase reach one: Pd's `next` only moves a phase no message can read
    assert!(router(0, 0, 3, 0, true).tail.is_empty());
}

/// A fresh directory for one test (scratch) holding `files`.
fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("pdtree_clone_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (name, text) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    d
}

fn load(d: &std::path::Path, m: CompatMode) -> Result<(Patch, LoadInfo), LoadError> {
    let p = d.join("root.pd");
    let text = std::fs::read_to_string(&p).unwrap();
    load_patch_file_mode(p.to_str().unwrap(), &text, m)
}

/// Every node as `name args...`.
fn names(p: &Patch) -> Vec<String> {
    p.nodes
        .iter()
        .map(|n| {
            let mut s = n.name.clone();
            for a in &n.args {
                s.push(' ');
                s.push_str(&match a {
                    Arg::Num(x) => format!("{}", x),
                    Arg::Sym(x) => x.clone(),
                });
            }
            s
        })
        .collect()
}

const C: &str = "#N canvas 0 0 450 300 10;\n";
const ABS: &str =
    "#N canvas 0 0 450 300 10;\n#X obj 20 20 inlet;\n#X obj 20 60 list prepend \\$1 \\$2;\n\
                   #X obj 20 100 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

fn root(clone: &str) -> String {
    format!(
        "{C}#X obj 20 20 r go;\n#X obj 20 60 clone {clone};\n#X obj 20 100 print OUT;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

#[test]
fn a_clone_loads_as_its_instances_and_router_in_the_pd_modes_and_stays_a_box_in_hvcc_mode() {
    let d = dir(
        "load",
        &[("root.pd", &root("pcl_abs 2 9")), ("pcl_abs.pd", ABS)],
    );
    for m in PD_MODES {
        let (p, info) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        let n = names(&p);
        assert_eq!(info.instances, 2, "{m:?}");
        for want in [
            "list prepend 0 9",
            "list prepend 1 9",
            "route all",
            "route 0 1",
            "list prepend 0",
            "list prepend 1",
        ] {
            assert!(n.contains(&want.to_string()), "{m:?} {want}: {n:?}");
        }
        assert!(!n.iter().any(|x| x.starts_with("clone")), "{m:?}: {n:?}");
        // one `$0` per instance
        assert_eq!(info.dollar_zeros, vec![1002, 1003], "{m:?}");
    }
    let (p, info) = load(&d, CompatMode::Hvcc).expect("hvcc mode loads the box");
    assert_eq!(info.instances, 0);
    assert!(names(&p).contains(&"clone pcl_abs 2 9".to_string()));
}

#[test]
fn a_bare_clone_is_an_empty_box() {
    let d = dir("bare", &[("root.pd", &format!("{C}#X obj 20 20 clone;\n"))]);
    for m in PD_MODES {
        let (p, _) = load(&d, m).unwrap_or_else(|e| panic!("{m:?}: {e:?}"));
        assert!(!names(&p).iter().any(|x| x.starts_with("clone")), "{m:?}");
    }
}

/// The one refusal of loading `root.pd` (with `files` beside it) in each pd mode: its code, class, id, line and text.
fn refused(tag: &str, files: &[(&str, &str)]) -> (Option<Code>, u32, String) {
    let d = dir(tag, files);
    let mut seen = None;
    for m in PD_MODES {
        let e = match load(&d, m) {
            Err(LoadError::Refused(e)) => e,
            r => panic!("{tag} {m:?}: expected a refusal, got {:?}", r.map(|_| ())),
        };
        assert_eq!(e.len(), 1, "{tag} {m:?}: {e:?}");
        let d = &e[0];
        assert_eq!(
            (d.id, d.class.as_deref(), d.node),
            (Some("clone"), Some("clone"), None),
            "{tag} {m:?}"
        );
        let got = (
            d.code,
            d.pos().expect("positioned").line,
            d.text().to_string(),
        );
        if let Some(s) = &seen {
            assert_eq!(s, &got, "{tag}: the two pd modes");
        }
        seen = Some(got);
    }
    seen.expect("pd modes")
}

#[test]
fn the_loader_refuses_each_form_at_its_box_or_its_message_box() {
    let sig = "#N canvas 0 0 450 300 10;\n#X obj 20 20 inlet~;\n#X obj 20 60 outlet~;\n#X connect 0 0 1 0;\n";
    assert_eq!(
        refused(
            "sig",
            &[("root.pd", &root("pcl_sig 2")), ("pcl_sig.pd", sig)]
        ),
        (
            Some(Code::ClassNotLowered),
            3,
            "clone: abstraction `pcl_sig` has a signal inlet or outlet: not lowered by pdlang"
                .to_string()
        )
    );
    assert_eq!(
        refused("none", &[("root.pd", &root("pcl_none 2"))]),
        (
            Some(Code::BadArgument),
            3,
            "clone: abstraction `pcl_none` was not found: vanilla Pd posts \"clone: can't create subpatch \
             'pcl_none'\" and creates no box"
                .to_string()
        )
    );
    assert_eq!(
        refused("builtin", &[("root.pd", &root("osc~ 2"))]),
        (
            Some(Code::BadArgument),
            3,
            "clone: `osc~` is not an abstraction but a built-in class: vanilla Pd posts \"clone: can't clone \
             'osc~' because it's not an abstraction\" and creates no box"
                .to_string()
        )
    );
    assert_eq!(
        refused(
            "multi",
            &[("root.pd", &root("-do pcl_abs 2")), ("pcl_abs.pd", ABS)]
        )
        .0,
        Some(Code::ClassNotLowered)
    );
    assert_eq!(
        refused(
            "count",
            &[("root.pd", &root("pcl_abs 0")), ("pcl_abs.pd", ABS)]
        )
        .0,
        Some(Code::BadArgument)
    );
    // a message box wired into the clone: refused at the message box (line 2)
    let msg = |m: &str| {
        format!(
            "{C}#X msg 20 20 {m};\n#X obj 20 60 clone pcl_abs 2;\n#X obj 20 100 print OUT;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
        )
    };
    assert_eq!(
        refused("resize", &[("root.pd", &msg("resize 4")), ("pcl_abs.pd", ABS)]),
        (
            Some(Code::ClassNotLowered),
            2,
            "clone: a message `resize` to a clone is not lowered by pdlang: the number of instances is fixed when \
             the patch is loaded"
                .to_string()
        )
    );
    assert_eq!(
        refused(
            "fwd",
            &[("root.pd", &msg("1 2 \\, fwd all 3")), ("pcl_abs.pd", ABS)]
        )
        .2,
        "clone: a message `fwd` to a clone is not lowered by pdlang"
    );
    // only the local part of a message box is the clone's
    let d = dir(
        "semi",
        &[("root.pd", &msg("1 2 \\; resize 4")), ("pcl_abs.pd", ABS)],
    );
    for m in PD_MODES {
        assert!(load(&d, m).is_ok(), "{m:?}");
    }
}
