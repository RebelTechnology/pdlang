    use super::*;
    use crate::pdparse::parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    fn pp(body: &str) -> Patch {
        parse_patch(&format!("{}{}", H, body)).unwrap()
    }

    /// Rule H ([H1]): a queue plan marks a phasor~ whose inlet 0 takes only SIGNAL edges as `PhasorMode::Signal`;
    /// a control-fed phasor~ (q_phasor_target), one with a phase edge, or one with no edge is not marked.
    #[test]
    fn queue_signal_phasor_modes() {
        let sigfed = pp(
            "#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 sig~;\n#X obj 0 0 phasor~ 99;\n\
             #X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        );
        assert_eq!(queue_signal_phasors(&sigfed), vec![(2, PhasorMode::Signal)]);
        let plan = ControlPlan::build(&sigfed).unwrap().expect("a queue plan");
        assert!(plan.queue.is_some());
        assert_eq!(plan.phasor_mode(2), Some(PhasorMode::Signal));
        let ctlfed = pp(
            "#X obj 0 0 r F @hv_param 0 1000 0;\n#X obj 0 0 phasor~;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        assert!(queue_signal_phasors(&ctlfed).is_empty());
        let phase = pp(
            "#X obj 0 0 sig~ 3;\n#X obj 0 0 phasor~;\n#X obj 0 0 msg 0;\n#X connect 0 0 1 0;\n\
             #X connect 2 0 1 1;\n",
        );
        assert!(queue_signal_phasors(&phase).is_empty());
        let unfed = pp("#X obj 0 0 phasor~ 3;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n");
        assert!(queue_signal_phasors(&unfed).is_empty());
    }

    /// Rule I ([C1]-[C7], j69b): a vcf~ q driven by a delay's msg (no host parameter) enters the queue; a vcf~
    /// without a q edge does not; the vcf-only flag is false when a line~ / bp~ target also enters.
    #[test]
    fn vcf_q_any_route_enters_the_queue() {
        let j69b = pp("#X obj 0 0 loadbang;\n#X obj 0 0 delay 2;\n#X msg 0 0 -1;\n#X obj 0 0 sig~ 0.25;\n\
             #X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 5 2;\n#X connect 3 0 5 0;\n#X connect 4 0 5 1;\n#X connect 5 0 6 0;\n");
        assert!(c63_queue_entry(&j69b));
        assert!(c63_vcf_only_entry(&j69b));
        let plan = ControlPlan::build(&j69b).unwrap().expect("a queue plan");
        assert!(plan.queue.is_some());
        let noq = pp(
            "#X obj 0 0 sig~ 0.25;\n#X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
        );
        assert!(!c63_queue_entry(&noq));
    }

    /// Rule I's refusal text: a vcf~ q route the queue does not take names the vcf~ inlet as a CONTROL inlet and the
    /// coupling that keeps the queue out (corpus-errors r70_01's shape); never the "signal-only object" text.
    #[test]
    fn vcf_q_refusal_names_its_cause() {
        let p = pp(
            "#X obj 0 0 loadbang;\n#X obj 0 0 delay 2;\n#X msg 0 0 -1;\n#X obj 0 0 sig~ 0.25;\n\
             #X obj 0 0 sig~ 1000;\n#X obj 0 0 vcf~ 2;\n#X obj 0 0 dac~;\n#X obj 0 0 samphold~;\n\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 5 2;\n#X connect 3 0 5 0;\n\
             #X connect 4 0 5 1;\n#X connect 5 0 6 0;\n#X connect 5 1 7 0;\n#X connect 2 0 7 1;\n\
             #X connect 7 0 6 1;\n",
        );
        let e = ControlPlan::build(&p).unwrap_err();
        assert!(e.contains(VCF_Q_STATIC_REFUSAL), "{}", e);
        assert!(
            e.contains("the run-time control queue does not take this patch"),
            "{}",
            e
        );
        assert!(e.contains("`samphold~` (node 7) inlet 1"), "{}", e);
        assert!(!e.contains("signal-only object `vcf~`"), "{}", e);
    }
