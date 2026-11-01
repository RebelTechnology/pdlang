    use super::*;
    use crate::pdparse::parse_patch;

    fn node(obj: &str) -> Node {
        parse_patch(&format!("#N canvas 0 0 100 100 10;\n#X obj 0 0 {};\n", obj))
            .unwrap()
            .nodes[0]
            .clone()
    }
    fn decl(obj: &str) -> Result<Option<(ExternKind, ExternAttrs)>, String> {
        extern_decl(&node(obj))
    }
    fn attrs(obj: &str) -> ExternAttrs {
        decl(obj).unwrap().unwrap().1
    }
    fn desc(pd: &str) -> Vec<HostParam> {
        host_params(&parse_patch(pd).unwrap()).unwrap().unwrap().0
    }

    /// [P1]: defaults 0 / 1 / 0.5 / "float", overwritten in order; the range check is an ERROR.
    #[test]
    fn hv_param_attributes_and_range() {
        let a = attrs("r X @hv_param");
        assert_eq!(
            (a.min, a.max, a.default, a.typ.as_deref(), a.raw),
            (Some(0.0), Some(1.0), Some(0.5), Some("float"), None)
        );
        let a = attrs("s X @hv_param 0 10 2 int");
        assert_eq!(
            (a.max, a.default, a.typ.as_deref()),
            (Some(10.0), Some(2.0), Some("int"))
        );
        assert_eq!(
            decl("r X @hv_event").unwrap(),
            Some((ExternKind::Event, ExternAttrs::default()))
        );
        // min 2 with the default 0.5 < 2: hvcc's error
        let e = decl("r X @hv_param 2 3").unwrap_err();
        assert!(
            e.contains("less than the minimum") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        let e = decl("r X @hv_param 0 1 2").unwrap_err();
        assert!(
            e.contains("greater than the maximum") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // a non-number: hvcc warns (accepts) -> refused with that cause; `inf` may be read
        assert!(decl("r X @hv_param lo")
            .unwrap_err()
            .contains("hvcc accepts it"));
        // pdlang's lexer reads `inf` as a number; hvcc's C would carry `inff`
        assert!(decl("r X @hv_param 0 inf")
            .unwrap_err()
            .contains("non-finite"));
        assert!(decl("r X @hv_param 0 1_0")
            .unwrap_err()
            .contains("may read it as a number"));
        // not externs: a plain bus, a priority
        assert_eq!(decl("r X").unwrap(), None);
        assert_eq!(decl("r X 3").unwrap(), None);
        assert_eq!(decl("s X foo").unwrap(), None);
    }

    /// [P5]: replace_owl, `@raw` numbers, `@raw_*` keys, default (max - min) / 2, the order cases.
    #[test]
    fn raw_and_owl_attributes() {
        let a = attrs("r Osc3 @owl C @owl_min 400 @owl_max 4000 @owl_default 800");
        assert_eq!(
            (a.min, a.max, a.default, a.raw.as_deref(), a.typ),
            (Some(400.0), Some(4000.0), Some(800.0), Some("C"), None)
        );
        let a = attrs("r F @owl Bowl @owl_min 400 @owl_max 4000");
        assert_eq!((a.default, a.raw.as_deref()), (Some(1800.0), Some("Braw")));
        let a = attrs("s E @raw B -1 1");
        assert_eq!(
            (a.min, a.max, a.default),
            (Some(-1.0), Some(1.0), Some(1.0))
        );
        // no range check on @raw (witch-template's `Rate`: min 4000 > max 10)
        let a = attrs("r Rate @owl E 4000 10 1000");
        assert_eq!(
            (a.min, a.max, a.default),
            (Some(4000.0), Some(10.0), Some(1000.0))
        );
        // @hv_param then @owl: the raw dict wins for min / max / default, type stays (the token `@owl`)
        let (k, a) = decl("r X @hv_param 0 10 5 @owl A").unwrap().unwrap();
        assert_eq!(k, ExternKind::Param);
        assert_eq!(
            (a.max, a.default, a.typ.as_deref()),
            (Some(1.0), Some(0.5), Some("@owl"))
        );
        // @hv_event + @owl -> param
        assert_eq!(
            decl("r X @hv_event @owl A").unwrap().unwrap().0,
            ExternKind::Param
        );
        // only a WHOLE `@owl` / `@raw` element turns it on
        assert_eq!(decl("r X @owl_min 3").unwrap(), None);
        // hvcc's errors and the order-dependent cases
        assert!(decl("r X @owl A @owl_min")
            .unwrap_err()
            .contains("missing its value"));
        assert!(decl("r X @owl A @owl_max q")
            .unwrap_err()
            .contains("is not numeric"));
        assert!(decl("r X @owl")
            .unwrap_err()
            .contains("missing assigned parameter"));
        assert!(decl("r X @owl A 0 1 0.5 @owl_min 0.2")
            .unwrap_err()
            .contains("set iteration order"));
        assert!(attrs("r X @owl A 0 1 0.5 @owl_min 0").min == Some(0.0)); // equal: no conflict
        assert!(decl("r X @raw A @raw_param B")
            .unwrap_err()
            .contains("set iteration order"));
        assert!(decl("r X @owl 3").unwrap_err().contains("numeric `@raw`"));
    }

    /// [V3] [V6] [V7] [C1] [C2] [G4]: grouping, unconnected externs dropped, key order, capitals.
    #[test]
    fn descriptor_rules() {
        let h = |s| "#N canvas 0 0 100 100 10;\n".to_string() + s;
        // getParameterInfo order = receiver KEY order (`_2x` sorts after `B`), then outs, then out events
        let d = desc(&h("#X obj 0 0 r B @hv_event;\n#X obj 0 0 r 2x @hv_param;\n#X obj 0 0 r A @hv_param;\n#X obj 0 0 print p;\n#X obj 0 0 s Z @hv_event;\n#X obj 0 0 s Y @hv_param;\n#X obj 0 0 loadbang;\n#X connect 0 0 3 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n#X connect 6 0 4 0;\n#X connect 6 0 5 0;\n"));
        let names: Vec<(&str, u32)> = d.iter().map(|p| (p.name.as_str(), p.ptype)).collect();
        assert_eq!(
            names,
            vec![("A", 0), ("B", 2), ("2x", 0), ("Y", 1), ("Z", 3)]
        );
        assert_eq!((d[1].min, d[1].max, d[1].def), (0.0, 0.0, 0.0)); // an event: 0 / 0 / 0
                                                                     // an unconnected receive / send is dropped before grouping (no conflict) and not exported
        let d = desc(&h("#X obj 0 0 r Z @hv_param;\n#X obj 0 0 print Z;\n#X obj 0 0 r Z @hv_param 0 2 1;\n#X obj 0 0 s Gone @hv_param;\n#X connect 0 0 1 0;\n"));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].name.as_str(), d[0].max), ("Z", 1.0));
        // ... and its name is never checked ([V1]: HIrReceive is built for connected ones only)
        assert!(host_params(&parse_patch(&h("#X obj 0 0 r a-b @hv_param;\n#X obj 0 0 r X @hv_param;\n#X obj 0 0 print p;\n#X connect 1 0 2 0;\n")).unwrap()).is_ok());
        // a plain `r Z` grouped with an extern `r Z @hv_param` is a host receiver; attrs of the extern
        let p = parse_patch(&h("#X obj 0 0 r Z;\n#X obj 0 0 r Z @hv_param 0 4 2;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap();
        let (d, names, _) = host_params(&p).unwrap().unwrap();
        assert_eq!(
            (d.len(), d[0].max, names),
            (1, 4.0, vec![("Z".to_string(), ExternKind::Param)])
        );
        // hvcc's errors
        let e = host_params(&parse_patch(&h("#X obj 0 0 r X @hv_param;\n#X obj 0 0 r X @hv_param 0 2 1;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap()).unwrap_err();
        assert!(e.contains("conflicting min/max/default"), "{}", e);
        let e = host_params(&parse_patch(&h("#X obj 0 0 r ab @owl A;\n#X obj 0 0 r AB @owl B;\n#X obj 0 0 print p;\n#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n")).unwrap()).unwrap_err();
        assert!(
            e.contains("conflicting input parameter names `AB` and `ab`"),
            "{}",
            e
        );
        // no extern at all, or only cycle 55's MIDI output sends: None (every earlier patch unchanged)
        assert!(
            host_params(&parse_patch(&h("#X obj 0 0 r X;\n#X obj 0 0 s X;\n")).unwrap())
                .unwrap()
                .is_none()
        );
        assert!(host_params(
            &parse_patch(&h(
                "#X obj 0 0 loadbang;\n#X obj 0 0 s __hv_noteout @hv_param;\n#X connect 0 0 1 0;\n"
            ))
            .unwrap()
        )
        .unwrap()
        .is_none());
    }

    /// The descriptor of the two OWL targets (owl/*.pd, verbatim) = hvcc's IR metadata (hvcc_gen_C.txt):
    /// HeavyTest's 3 inputs + 2 outputs, and the float values hvcc's C carries.
    #[test]
    fn owl_target_descriptors() {
        let root = env!("CARGO_MANIFEST_DIR");
        let rd = |f: &str| {
            std::fs::read_to_string(format!(
                "{}/../harness/evidence/hvparam-cycle58/owl/{}",
                root, f
            ))
            .unwrap()
        };
        let d = desc(&rd("HeavyTest.pd"));
        let got: Vec<(&str, u32, u32, f32, f32, f32, &str)> = d
            .iter()
            .map(|p| {
                (
                    p.name.as_str(),
                    p.hash,
                    p.ptype,
                    p.min,
                    p.max,
                    p.def,
                    p.raw.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                ("Osc1", 0x7841FAAB, 0, 0.0, 1.0, 0.5, "A"),
                ("Osc2", 0x465CD313, 0, 0.25, 0.75, 0.5, "B"),
                ("Osc3", 0x13F3AB70, 0, 400.0, 4000.0, 800.0, "C"),
                ("Send1", 0xC924F731, 1, 0.0, 1.0, 0.5, "F"),
                ("Send2", 0x6E9B1C8D, 1, 0.0, 1.0, 0.5, "G"),
            ]
        );
        let d = desc(&rd("witch-template.pd"));
        assert_eq!(d.len(), 11); // Button1 / Button4 are unconnected: hvcc drops them
        let rate = d.iter().find(|p| p.name == "Rate").unwrap();
        assert_eq!(
            (rate.hash, rate.min, rate.max, rate.def),
            (0xC09CC12B, 4000.0, 10.0, 1000.0)
        );
        // both patches drive signal objects from a parameter: refused with that cause
        for f in ["HeavyTest.pd", "witch-template.pd"] {
            let e = ControlPlan::build(&parse_patch(&rd(f)).unwrap()).unwrap_err();
            assert!(e.contains(PARAM_SIGNAL_REFUSAL), "{}: {}", f, e);
        }
    }

    /// The queue: an extern send of a bang is a HostSend with no atoms; 5 floats or a symbol are refused.
    #[test]
    fn param_send_shapes() {
        let h = |m: &str| {
            format!("#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 s P @hv_event;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", m)
        };
        let q = ControlPlan::build(&parse_patch(&h("bang")).unwrap())
            .unwrap()
            .unwrap()
            .queue
            .unwrap();
        assert!(q.targets[0]
            .body
            .iter()
            .any(|s| matches!(s, QStmt::HostSend { atoms, .. } if atoms.is_empty())));
        assert_eq!(q.params.len(), 1);
        assert_eq!(q.params[0].ptype, 3);
        for m in ["1 2 3 4 5", "foo"] {
            let e = ControlPlan::build(&parse_patch(&h(m)).unwrap()).unwrap_err();
            assert!(e.contains(PARAM_SEND_SHAPE_REFUSAL), "{}: {}", m, e);
        }
    }
