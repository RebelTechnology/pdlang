//! Owl mode's `owl-param` (docs/DESIGN-owl-mode.md O9): the same patch's extern declarations and
//! descriptor in hvcc mode (pd2hv's `@raw` reading) and in owl mode (OwlProgram's hvcc fork,
//! `interpreters/pd2hv/pdowl.py`). The owl-mode orders are the owl oracle's `info` output on the
//! library patches they come from (multisaw75.pd, MelSputter.pd) and Python 2.7's own dict order.
use super::*;
use crate::pdparse::{parse_patch, CompatMode};

const H: &str = "#N canvas 0 0 100 100 10;\n";

fn node(obj: &str) -> Node {
    parse_patch(&format!("{}#X obj 0 0 {};\n", H, obj))
        .unwrap()
        .nodes[0]
        .clone()
}
fn decl(obj: &str, m: CompatMode) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
    extern_decl_in(&node(obj), m)
}
fn attrs(obj: &str, m: CompatMode) -> ExternAttrs {
    decl(obj, m).unwrap().unwrap().1
}
fn patch(body: &str, m: CompatMode) -> Patch {
    let mut p = parse_patch(&format!("{}{}", H, body)).unwrap();
    p.compat = m;
    p
}
fn desc(body: &str, m: CompatMode) -> Vec<HostParam> {
    host_params(&patch(body, m)).unwrap().unwrap().0
}
/// Each object connected into one `print` (receives) or fed by one `loadbang` (sends).
fn objs(list: &[&str]) -> String {
    let mut s = String::from("#X obj 0 0 print p;\n#X obj 0 0 loadbang;\n");
    for o in list {
        s += &format!("#X obj 0 0 {};\n", o);
    }
    for (i, o) in list.iter().enumerate() {
        if o.starts_with("s ") {
            s += &format!("#X connect 1 0 {} 0;\n", i + 2);
        } else {
            s += &format!("#X connect {} 0 0 0;\n", i + 2);
        }
    }
    s
}
/// (name, type, min, max, def, raw, vtype) of each descriptor entry.
fn rows(d: &[HostParam]) -> Vec<(String, u32, f32, f32, f32, String, String)> {
    d.iter()
        .map(|p| {
            (
                p.name.clone(),
                p.ptype,
                p.min,
                p.max,
                p.def,
                p.raw.clone(),
                p.vtype.clone(),
            )
        })
        .collect()
}
fn row(
    n: &str,
    t: u32,
    mn: f32,
    mx: f32,
    d: f32,
    raw: &str,
    vt: &str,
) -> (String, u32, f32, f32, f32, String, String) {
    (n.into(), t, mn, mx, d, raw.into(), vt.into())
}

const HV: CompatMode = CompatMode::Hvcc;
const OWL: CompatMode = CompatMode::Owl;

/// `r X @owl A`: hvcc's default (max - min) / 2 and raw `A`; the fork's default `None` (reported
/// as 0, `Heavy_NAME.cpp:100`), the `owl` name and no raw.
#[test]
fn owl_bare() {
    let a = attrs("r X @owl A", HV);
    assert_eq!(
        (a.min, a.max, a.default, a.raw.as_deref(), a.owl.as_deref()),
        (Some(0.0), Some(1.0), Some(0.5), Some("A"), None)
    );
    let a = attrs("r X @owl A", OWL);
    assert_eq!(
        (
            a.min,
            a.max,
            a.default,
            a.raw.as_deref(),
            a.owl.as_deref(),
            a.typ
        ),
        (Some(0.0), Some(1.0), None, None, Some("A"), None)
    );
    let b = objs(&["r X @owl A"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![row("X", 0, 0.0, 1.0, 0.5, "A", "")]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("X", 0, 0.0, 1.0, 0.0, "", "")]
    );
}

/// `@owl A 0 10`: hvcc's default 5; the fork's stays `None` (0).
#[test]
fn owl_range_without_default() {
    let b = objs(&["r X @owl A 0 10"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![row("X", 0, 0.0, 10.0, 5.0, "A", "")]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("X", 0, 0.0, 10.0, 0.0, "", "")]
    );
    // a non-number ends the numbers (the values read so far stay), in both readings
    let a = attrs("r X @owl A 2 q 3", OWL);
    assert_eq!((a.min, a.max, a.default), (Some(2.0), Some(1.0), None));
}

/// `@owl A 0 10 3`: the default given is the default in both; only raw differs.
#[test]
fn owl_range_and_default() {
    let b = objs(&["r X @owl A 0 10 3"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![row("X", 0, 0.0, 10.0, 3.0, "A", "")]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("X", 0, 0.0, 10.0, 3.0, "", "")]
    );
    // the `@owl_<k>` keys after `@owl`'s numbers, in pdowl.py's list order (no set order)
    let e = decl("r Osc3 @owl C @owl_min 400 @owl_max 4000 @owl_default", OWL).unwrap_err();
    assert!(
        e.contains("missing its value") && e.contains(HVCC_REJECTS),
        "{}",
        e
    );
    let a = attrs("r X @owl A 0 1 0.5 @owl_min 0.2 @owl_default 0.9", OWL);
    assert_eq!((a.min, a.max, a.default), (Some(0.2), Some(1.0), Some(0.9)));
    // hvcc mode refuses that one (its keys are walked in a Python set's order)
    assert!(decl("r X @owl A 0 1 0.5 @owl_min 0.2", HV)
        .unwrap_err()
        .contains("set iteration order"));
    // no range check in either
    assert_eq!(attrs("r X @owl A 10 0 20", OWL).default, Some(20.0));
}

/// A name holding `owl`: hvcc rewrites every `owl` to `raw` (`Bowl` -> raw `Braw`); the fork
/// keeps the token, and the receiver's own name is never rewritten.
#[test]
fn owl_in_a_name() {
    assert_eq!(attrs("r Growl @owl Bowl", HV).raw.as_deref(), Some("Braw"));
    let a = attrs("r Growl @owl Bowl", OWL);
    assert_eq!((a.raw, a.owl.as_deref()), (None, Some("Bowl")));
    let b = objs(&["r Growl @owl Bowl 0 1 0.25"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![row("Growl", 0, 0.0, 1.0, 0.25, "Braw", "")]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("Growl", 0, 0.0, 1.0, 0.25, "", "")]
    );
    // two receives of one name with different `owl` names: the fork's conflicting attributes
    let e = host_params(&patch(&objs(&["r X @owl A", "r X @owl B"]), OWL)).unwrap_err();
    assert!(e.contains("conflicting min/max/default"), "{}", e);
}

/// A `@owl` send: an out parameter in both; the fork's IR send has no attributes, so the oracle
/// reports 0 / 0 / 0 and no raw (an `@hv_param` / `@hv_event` send too).
#[test]
fn owl_send() {
    let b = objs(&["s Y @owl F", "s Z @hv_param 0 4 2 int", "s W @hv_event"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![
            row("Y", 1, 0.0, 1.0, 0.5, "F", ""),
            row("Z", 1, 0.0, 4.0, 2.0, "", "int"),
            row("W", 3, 0.0, 0.0, 0.0, "", ""),
        ]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![
            row("Y", 1, 0.0, 0.0, 0.0, "", ""),
            row("Z", 1, 0.0, 0.0, 0.0, "", ""),
            row("W", 3, 0.0, 0.0, 0.0, "", ""),
        ]
    );
    // two sends of one name with different attributes: hvcc mode cannot tell which it keeps; the
    // fork's IR has none, so owl mode reports the one entry
    let b = objs(&["s Y @owl F", "s Y @owl G"]);
    assert!(host_params(&patch(&b, HV)).is_err());
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("Y", 1, 0.0, 0.0, 0.0, "", "")]
    );
}

/// `@hv_param` in the fork: min / max / default, no `type`; `@hv_param` then `@owl`: the owl dict.
#[test]
fn hv_param_in_owl_mode() {
    let b = objs(&["r X @hv_param 0 10 5 int"]);
    assert_eq!(
        rows(&desc(&b, HV)),
        vec![row("X", 0, 0.0, 10.0, 5.0, "", "int")]
    );
    assert_eq!(
        rows(&desc(&b, OWL)),
        vec![row("X", 0, 0.0, 10.0, 5.0, "", "")]
    );
    let a = attrs("r X @hv_param 0 10 5 @owl A", OWL);
    assert_eq!(
        (a.min, a.max, a.default, a.typ, a.owl.as_deref()),
        (Some(0.0), Some(1.0), None, None, Some("A"))
    );
    // the range check of `@hv_param` stays
    assert!(decl("r X @hv_param 2 3", OWL)
        .unwrap_err()
        .contains("less than the minimum"));
}

/// The fork's triggers: a whole `@owl` / `@owl_param`; `@raw` and a lone `@owl_param` refused.
#[test]
fn owl_mode_triggers() {
    assert_eq!(decl("r X @owl_min 3", OWL).unwrap(), None);
    assert!(decl("r X @owl", OWL)
        .unwrap_err()
        .contains("missing assigned parameter"));
    assert!(decl("r X @owl 3", OWL)
        .unwrap_err()
        .contains("numeric `@owl`"));
    for o in ["r X @raw A", "r X @owl A @raw B", "r X @owl_param A"] {
        let e = decl(o, OWL).unwrap_err();
        assert!(e.contains(PARAM_SHAPE_REFUSAL), "{}: {}", o, e);
        // ... and the patch is refused, not read as a bus
        assert!(host_params(&patch(&objs(&[o]), OWL)).is_err(), "{}", o);
    }
    assert!(decl("r X @raw A", HV).unwrap().is_some());
    // `@owl_param` renames `@owl`'s name
    assert_eq!(
        attrs("r X @owl A @owl_param B", OWL).owl.as_deref(),
        Some("B")
    );
    // the other modes read as hvcc mode does
    for m in [CompatMode::Libpd, CompatMode::Pdlang] {
        assert_eq!(attrs("r X @owl A", m), attrs("r X @owl A", HV));
    }
}

/// The descriptor order: hvcc's key order; the fork's Python 2 dict order of those keys (events
/// among them), measured on the owl oracle.
#[test]
fn owl_descriptor_order() {
    let names = |d: &[HostParam]| d.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    // multisaw75.pd's six receivers
    let b = objs(&[
        "r Pot_A @owl A",
        "r Pot_B @owl B",
        "r Pot_C @owl C",
        "r Pot_D @owl D",
        "r Button_1 @owl B1",
        "r Button_2 @owl B2",
    ]);
    assert_eq!(
        names(&desc(&b, HV)),
        ["Button_1", "Button_2", "Pot_A", "Pot_B", "Pot_C", "Pot_D"]
    );
    assert_eq!(
        names(&desc(&b, OWL)),
        ["Pot_B", "Button_1", "Pot_C", "Button_2", "Pot_D", "Pot_A"]
    );
    // MelSputter.pd's receivers and sends: the sends stay in key order after them
    let b = objs(&[
        "r Clock @owl B1",
        "r DensityOSC1 @owl A",
        "r DensityOSC2 @owl B",
        "r FilterLP_HP @owl D",
        "r FreezSeq @owl B2",
        "r Scale @owl C",
        "s OSC2FreqOut @owl G",
        "s CLOCKOUT @owl Push",
    ]);
    assert_eq!(
        names(&desc(&b, OWL)),
        [
            "Scale",
            "FreezSeq",
            "FilterLP_HP",
            "Clock",
            "DensityOSC1",
            "DensityOSC2",
            "CLOCKOUT",
            "OSC2FreqOut"
        ]
    );
    // an event among the params, and a leading digit's key `_2x`
    let b = objs(&["r B @hv_event", "r 2x @hv_param", "r A @hv_param"]);
    assert_eq!(names(&desc(&b, HV)), ["A", "B", "2x"]);
    let d = desc(&b, OWL);
    let want: Vec<String> = py27_dict_order(&["A".into(), "B".into(), "_2x".into()])
        .into_iter()
        .map(|i| ["A", "B", "2x"][i].to_string())
        .collect();
    assert_eq!(names(&d), want);
}

/// Python 2.7's hash and dict order, pinned against the image's python2.7 (`hash("Pot_A")`, and
/// `{k: 1 for k in sorted(ks)}.keys()` for 28 keys: two resizes).
#[test]
fn py27_hash_and_dict_order() {
    assert_eq!(py27_hash("Pot_A"), 8959595061480763304);
    assert_eq!(py27_hash("_2x"), 3705190754313814390);
    assert_eq!(py27_hash("a"), 12416037344);
    assert_eq!(py27_hash(""), 0);
    let mut ks: Vec<String> = (0..25).map(|i| format!("p{}", i)).collect();
    ks.extend(["_9z", "Z", "a"].map(String::from));
    ks.sort();
    let got: Vec<&str> = py27_dict_order(&ks)
        .into_iter()
        .map(|i| ks[i].as_str())
        .collect();
    let want =
        "p24 p21 p20 p23 p22 p2 p10 p11 p12 p13 p14 _9z p16 p17 p18 p19 Z a p3 p0 p1 p6 p7 p4 \
                p5 p8 p9 p15";
    assert_eq!(got.join(" "), want);
    assert!(py27_dict_order(&[]).is_empty());
}
