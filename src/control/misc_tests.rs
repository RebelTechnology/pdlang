    use super::*;
    use crate::pdparse::parse_patch;

    const LIBS: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/hvcc/interpreters/pd2hv/libs/pd";

    fn up(name: &str) -> String {
        std::fs::read_to_string(format!(
            "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc/tests/pd/control/{}",
            name
        ))
        .expect("hvcc test patch")
    }

    fn build(pd: &str) -> Result<Option<ControlPlan>, String> {
        ControlPlan::build(&parse_patch(pd).expect("parses"))
    }

    /// "label: atoms" of every loadbang-instant print, in order.
    fn prints(pd: &str) -> Vec<String> {
        let p = build(pd).expect("lowers").expect("engaged");
        p.root_ops
            .iter()
            .filter_map(|o| match o {
                CtlOp::Print { label, atoms } => {
                    let t: Vec<String> = atoms
                        .iter()
                        .map(|a| match a {
                            MAtom::F(f) => format!("{}", f),
                            MAtom::Bang => "bang".to_string(),
                            MAtom::Stop => "stop".to_string(),
                            MAtom::Sym(s) => s.clone(),
                        })
                        .collect();
                    Some(format!("{}: {}", label, t.join(" ")))
                }
                _ => None,
            })
            .collect()
    }

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    /// Cycle 67 (w1-fm3 step 1): PARAM_SIGNAL_REFUSAL keeps its text and names the true cause after it.
    #[test]
    fn param_signal_refusal_names_the_failing_coupling() {
        let to_phasor = "#N canvas 0 0 300 200 10;\n#X obj 10 10 r F @hv_param 0 1000 0;\n\
                         #X obj 10 40 phasor~;\n#X obj 10 70 dac~;\n#X connect 0 0 1 1;\n\
                         #X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";
        let e = ControlPlan::build(&parse_patch(to_phasor).unwrap()).unwrap_err();
        assert!(e.contains(PARAM_SIGNAL_REFUSAL), "{}", e);
        assert!(
            e.ends_with(
                "; the run-time control queue refuses it: a control edge into a signal object the \
                 queue does not drive: `r` (node 0) outlet 0 -> `phasor~` (node 1) inlet 1"
            ),
            "{}",
            e
        );
        // Cycle 68: `lop~`'s cutoff is a queue target now (Rule D); `phasor~`'s phase inlet is still refused.
        let snap = "#N canvas 0 0 300 200 10;\n#X obj 10 10 r G @hv_param 0 1 0;\n#X obj 10 40 osc~ 220;\n\
                    #X obj 10 70 snapshot~;\n#X obj 10 100 print S;\n#X obj 100 40 dac~;\n#X obj 100 70 phasor~;\n\
                    #X connect 0 0 5 1;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 1 0 4 0;\n\
                    #X connect 1 0 5 0;\n";
        let p = parse_patch(snap).unwrap();
        let f = param_coupling_failures(&p);
        assert_eq!(f.len(), 2, "{:?}", f);
        assert!(
            f[0].starts_with("a control edge into a signal object"),
            "{:?}",
            f
        );
        assert!(
            f[1].starts_with("a signal -> control edge: `snapshot~`"),
            "{:?}",
            f
        );
        // the census lists the couplings first, then the queue's own refusals
        let c = queue_census(&p);
        assert!(
            c[0].starts_with("coupling: ") && c[1].starts_with("coupling: "),
            "{:?}",
            c
        );
        assert!(c.len() > 2, "{:?}", c);
    }

    /// The embedded LIB_* texts are byte-identical to hvcc's libs/pd files.
    #[test]
    fn embedded_libs_are_verbatim() {
        for (name, text) in [
            ("tgl", LIB_TGL),
            ("stripnote", LIB_STRIPNOTE),
            ("random", LIB_RANDOM),
            ("makenote", LIB_MAKENOTE),
        ] {
            let f = std::fs::read_to_string(format!("{}/{}.pd", LIBS, name)).expect("libs/pd");
            assert_eq!(f, text, "{}", name);
        }
    }

    /// hvcc's test-tgl: `[f 1]` -> outlet, `[== 0]` into its cold inlet (a bang outputs
    /// the stored value, a float passes and stores its negation-as-0/1).
    #[test]
    fn tgl_is_libs_pd_tgl() {
        assert_eq!(
            prints(&up("test-tgl.pd")),
            v(&["print: 1", "print: 1", "print: 0", "print: -34", "print: 0"])
        );
    }

    /// An input-less tgl, and a fed tgl with a send name, keep the host-input refusal.
    #[test]
    fn tgl_without_input_or_with_names_keeps_refusal() {
        let unfed = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                     #X obj 10 40 tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1;\n\
                     #X obj 10 70 print;\n#X connect 1 0 2 0;\n";
        let e = build(unfed).unwrap_err();
        assert!(e.contains("runtime / host input"), "{}", e);
        let named = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                     #X obj 10 40 tgl 15 0 snd empty empty 17 7 0 10 -262144 -1 -1 0 1;\n\
                     #X obj 10 70 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let e = build(named).unwrap_err();
        assert!(e.contains("runtime / host input"), "{}", e);
    }

    /// hvcc's test-stripnote: a note-off (velocity 0) is dropped, a list / a float + a
    /// right-inlet velocity pass (libs/pd/stripnote.pd).
    #[test]
    fn stripnote_is_libs_pd_stripnote() {
        assert_eq!(
            prints(&up("test-stripnote.pd")),
            v(&[
                "print: 20",
                "print: 10",
                "print: 50",
                "print: 40",
                "print: 50",
                "print: 15",
                "print: 67.8",
                "print: 34.5"
            ])
        );
    }

    /// cRandom_onMessage op for op: hvcc's test-random (seed 7672 -> 2 7 1, seed 11 -> 7 0 5).
    #[test]
    fn random_after_seed_is_hvcc_lehmer() {
        assert_eq!(
            prints(&up("test-random.pd")),
            v(&["print: 2", "print: 7", "print: 1", "print: 7", "print: 0", "print: 5"])
        );
        // the raw generator: state 1 -> 279470273, output (279470273 >> 9) * 2^-23-ish
        let (s, f) = random_step(1);
        assert_eq!(s, 279_470_273);
        assert_eq!(
            f,
            ((279_470_273u32 >> 9) as f32) * c_float_literal(0.000_000_119_209_29)
        );
        // a zero state stays zero (cRandom_init maps only the INIT seed 0 to 1)
        assert_eq!(random_step(0), (0, 0.0));
    }

    #[test]
    fn random_seed_conversion_bounds() {
        assert_eq!(random_seed_of(3.7), Some(3));
        assert_eq!(random_seed_of(-0.5), Some(0));
        assert_eq!(random_seed_of(4_294_967_040.0), Some(4_294_967_040));
        assert_eq!(random_seed_of(-1.0), None);
        assert_eq!(random_seed_of(4_294_967_296.0), None);
        assert_eq!(random_seed_of(f32::NAN), None);
    }

    /// An output before any `seed` depends on hvcc's compile-time Python seed: refused;
    /// an undefined seed conversion is refused too.
    #[test]
    fn random_unseeded_or_bad_seed_refused() {
        let unseeded = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n\
                        #X obj 10 40 random 10;\n#X obj 10 70 print;\n\
                        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let e = build(unseeded).unwrap_err();
        assert!(e.contains(RANDOM_SEED_REFUSAL), "{}", e);
        assert!(e.contains("inside `random`"), "{}", e);
        let neg = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 seed -5;\n\
                   #X obj 10 50 random 10;\n#X obj 10 70 print;\n\
                   #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let e = build(neg).unwrap_err();
        assert!(e.contains(RANDOM_SEED_RANGE_REFUSAL), "{}", e);
    }

    /// hvcc's test-makenote: the note-ons at t = 0, each note-off from makenote.pd's
    /// `pipe` at its own duration (50 ms default arg, 125 / 200 ms from the right inlet
    /// and a 3-element list), makenote.pd's own loadbang firing BEFORE the user's.
    #[test]
    fn makenote_is_libs_pd_makenote() {
        let p = build(&up("test-makenote.pd"))
            .expect("lowers")
            .expect("engaged");
        let t = p.timed.expect("a timed plan");
        let got: Vec<(u32, String)> = t
            .trace_at(48000.0, 10 * 1024)
            .into_iter()
            .map(|(ts, l, a)| {
                let s: Vec<String> = a
                    .iter()
                    .map(|x| match x {
                        TVal::F(f) => format!("{}", f),
                        TVal::Bang => "bang".to_string(),
                        TVal::S(s) => s.clone(),
                    })
                    .collect();
                (ts, format!("{}: {}", l, s.join(" ")))
            })
            .collect();
        let want: Vec<(u32, String)> = [
            (0, "print: 60 60"),
            (0, "print: 70 -1203"),
            (0, "print: 60 124"),
            (0, "print: 69 127"),
            (0, "print: 55 100"),
            (2400, "print: 60 0"),
            (2400, "print: 70 0"),
            (2400, "print: 60 0"),
            (6000, "print: 55 0"),
            (9600, "print: 69 0"),
        ]
        .iter()
        .map(|(a, b)| (*a, b.to_string()))
        .collect();
        assert_eq!(got, want);
    }

    /// A user loadbang at the same canvas depth as a library's loadbang: hvcc orders the
    /// two by pd2hv's instance counter (not modelled) -> refused.
    #[test]
    fn library_loadbang_tie_refused() {
        let pd = "#N canvas 0 0 100 100 10;\n#N canvas 0 0 100 100 sub 0;\n\
                  #X obj 10 10 loadbang;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n\
                  #X restore 10 10 pd sub;\n#X obj 10 40 makenote 60 5;\n#X obj 10 70 print;\n\
                  #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let parsed = parse_patch(pd).expect("parses");
        if parsed.nesting.is_empty() {
            return; // the sub-patch was not flattened: nothing to test here
        }
        let e = ControlPlan::build(&parsed).unwrap_err();
        assert!(e.contains(LIB_LOADBANG_TIE_REFUSAL), "{}", e);
    }

    /// Cycle 49: several user loadbangs fire in hvcc's priority order `depth * 1000 -
    /// instance`, descending: the deeper canvas first, then text (instantiation) order at
    /// one depth (two sub-canvases), the root last.
    #[test]
    fn several_loadbangs_hvcc_order() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 40 print root;\n\
                  #N canvas 0 0 100 100 a 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print a;\n\
                  #X connect 0 0 1 0;\n#X restore 10 10 pd a;\n\
                  #N canvas 0 0 100 100 b 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print b;\n\
                  #N canvas 0 0 100 100 c 0;\n#X obj 10 10 loadbang;\n#X obj 10 40 print c;\n\
                  #X connect 0 0 1 0;\n#X restore 10 70 pd c;\n\
                  #X connect 0 0 1 0;\n#X restore 10 40 pd b;\n#X connect 0 0 1 0;\n";
        if parse_patch(pd).expect("parses").nesting.is_empty() {
            return;
        }
        assert_eq!(
            prints(pd),
            vec!["c: bang", "a: bang", "b: bang", "root: bang"],
            "deepest (c, depth 3) first, then a before b (text order at depth 2), root last"
        );
    }

    /// Cycle 49: a loadbang creation arg is its receiver's priority: refused beside
    /// another loadbang; alone it changes nothing (one receiver) and stays accepted.
    #[test]
    fn loadbang_priority_arg_refused_when_several() {
        let two = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang 5;\n#X obj 10 40 print;\n\
                   #X obj 90 10 loadbang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n";
        let e = build(two).unwrap_err();
        assert!(e.contains(LOADBANG_PRIORITY_ARG_REFUSAL), "{}", e);
        assert!(e.contains("`loadbang` (node 0)"), "{}", e);
        let two_plain = two.replace("loadbang 5", "loadbang");
        assert_eq!(prints(&two_plain), vec!["print: bang", "print: bang"]);
    }

    /// Cycle 49: a numeric `symbol` is libs/pd/symbol.pd's `__var` (cVar_init_f): bang
    /// outputs the stored number, the right inlet sets it; `symbol foo` (cVar_init_s,
    /// a hash) is refused.
    #[test]
    fn symbol_value_object() {
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 10 10 loadbang;\n#X obj 10 30 t b b b;\n\
                  #X obj 10 60 symbol 2.5;\n#X msg 90 40 7;\n#X obj 10 90 print;\n\
                  #X obj 160 60 symbol;\n\
                  #X connect 0 0 1 0;\n#X connect 1 2 2 0;\n#X connect 1 1 3 0;\n\
                  #X connect 3 0 2 1;\n#X connect 1 0 2 0;\n#X connect 2 0 4 0;\n\
                  #X connect 1 0 5 0;\n#X connect 5 0 4 0;\n";
        assert_eq!(
            prints(pd),
            vec!["print: 2.5", "print: 7", "print: 0"],
            "init 2.5, set 7 cold, bang; a bare `symbol` holds 0"
        );
        let e = build(&pd.replace("symbol 2.5", "symbol foo")).unwrap_err();
        assert!(e.contains(SYMBOL_HASH_ARG_REFUSAL), "{}", e);
    }

    /// hvcc's test-null_object: `#X obj 110 77;` is a comment; the patch is control-only.
    #[test]
    fn null_object_is_a_comment() {
        let p = parse_patch(&up("test-null_object.pd")).expect("parses");
        assert!(is_null_object(&p, &p.nodes[0]));
        assert!(is_control_only(&p));
        assert_eq!(ControlPlan::build(&p), Ok(None));
    }

    /// Shapes hvcc rejects at generation are refused first, naming hvcc's cause.
    #[test]
    fn hvcc_rejects_are_named() {
        let e = build(&up("test-top_level_lets.pd")).unwrap_err();
        assert!(
            e.contains("ERROR_NO_TOPLEVEL_SIGNAL_LETS") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        let e = build(&up("test-extern_names_capitals.pd")).unwrap_err();
        assert!(
            e.contains("conflicting input parameter names `1_Test` and `1_test`"),
            "{}",
            e
        );
        let e = build(&up("test-trigger_invalid_args.pd")).unwrap_err();
        assert!(
            e.contains("ERROR_TRIGGER_ABFS") && e.contains(HVCC_REJECTS),
            "{}",
            e
        );
        // `s` keeps its pre-cycle-47 text (hvcc has it; pdlang does not)
        let s = "#N canvas 0 0 100 100 10;\n#X obj 10 10 t s;\n";
        let e = build(s).unwrap_err();
        assert!(
            e.ends_with("trigger cast `s` is not supported (only a, b, f)"),
            "{}",
            e
        );
        // distinct extern names, and an inlet~ inside a sub-patch, are not this check's
        let ok = "#N canvas 0 0 100 100 10;\n#X obj 10 10 r a1 @hv_param;\n#X obj 10 30 r b1 @hv_param;\n";
        assert!(check_hvcc_rejects(&parse_patch(ok).expect("parses")).is_ok());
    }
