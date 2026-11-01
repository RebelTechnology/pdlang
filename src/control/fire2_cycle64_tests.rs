    use super::*;
    use crate::pdparse::parse_patch;

    const H: &str = "#N canvas 0 0 400 300 10;\n";

    fn pp(body: &str) -> Patch {
        parse_patch(&format!("{}{}", H, body)).unwrap()
    }

    /// [E1] [E3] [E5]: the defaults 1024 / 512, Python int() truncation, HV_N_SIMD = 1 clamps (<= 1 -> 1, period >
    /// window -> window), a window above ENV_MAX_WINDOW and a non-numeric arg refused.
    #[test]
    fn env_args_follow_senv_init() {
        let a = |t: &str| {
            let p = pp(&format!("#X obj 0 0 {};\n", t));
            env_args(&p.nodes[0])
        };
        assert_eq!(a("env~").unwrap(), (1024, 512));
        assert_eq!(a("env~ 256 128").unwrap(), (256, 128));
        assert_eq!(a("env~ 300.7 200.9").unwrap(), (300, 200));
        assert_eq!(a("env~ 0 0").unwrap(), (1, 1));
        assert_eq!(a("env~ -5 -1").unwrap(), (1, 1));
        assert_eq!(a("env~ 100 300").unwrap(), (100, 100));
        assert_eq!(a("env~ 64").unwrap(), (64, 64));
        assert!(a("env~ 20000").is_err());
        assert!(a("env~ foo").is_err());
    }

    /// c64_queue_entry: only a patch whose every env~ has a signal input AND an output edge; an env~ with no output
    /// (corpus-errors herr35_h05_env's shape), with no input, or no env~ at all keeps every earlier route.
    #[test]
    fn c64_entry_needs_connected_env() {
        let ok =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n\
                  #X connect 1 0 2 0;\n";
        assert!(c64_queue_entry(&pp(ok)));
        let no_out =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(no_out)));
        let no_in = "#X obj 0 0 env~;\n#X obj 0 0 print E;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(no_in)));
        let two = format!("{}#X obj 0 0 env~;\n", ok);
        assert!(!c64_queue_entry(&pp(&two)), "an unconnected second env~");
        let none = "#X obj 0 0 loadbang;\n#X obj 0 0 print P;\n#X connect 0 0 1 0;\n";
        assert!(!c64_queue_entry(&pp(none)));
        // env~ into a signal object: no signal outlet in hvcc -> not this route
        let to_sig =
            "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n\
                      #X connect 1 0 2 0;\n";
        assert!(!c64_queue_entry(&pp(to_sig)));
    }

    /// build_queue: one target per env~ (shape [F], one payload float, the env index), in hvcc's signal order, the
    /// capacity +1 per env~, the dB message reaching the print and a moses on the same dispatch (probe p64d's class).
    #[test]
    fn env_targets_and_capacity() {
        let t = "#X obj 0 0 sig~ 0.5;\n#X obj 0 0 env~ 256 128;\n#X obj 0 0 moses 50;\n#X obj 0 0 print LO;\n\
                 #X obj 0 0 print HI;\n#X obj 0 0 env~;\n#X obj 0 0 print F;\n#X connect 0 0 1 0;\n\
                 #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 0 0 5 0;\n\
                 #X connect 5 0 6 0;\n";
        let plan = ControlPlan::build(&pp(t)).unwrap().unwrap();
        let q = plan.queue.expect("a queue plan");
        assert_eq!(q.envs.len(), 2);
        // leaves in node order: print LO (3) walks back to env~ 1 first, print F (6) to env~ 5
        assert_eq!(q.envs[0].node, 1);
        assert_eq!((q.envs[0].window, q.envs[0].period), (256, 128));
        assert_eq!(q.envs[1].node, 5);
        assert_eq!((q.envs[1].window, q.envs[1].period), (1024, 512));
        for (k, e) in q.envs.iter().enumerate() {
            let tg = &q.targets[e.target as usize];
            assert_eq!(tg.env, Some(k as u32));
            assert_eq!(tg.shape, vec![QShape::F]);
            assert_eq!(tg.npay, 1);
        }
        let prints = |b: &[QStmt]| {
            fn walk(b: &[QStmt], out: &mut Vec<String>) {
                for s in b {
                    match s {
                        QStmt::Print { label, .. } => out.push(label.clone()),
                        QStmt::If(_, a, c) => {
                            walk(a, out);
                            walk(c, out);
                        }
                        _ => {}
                    }
                }
            }
            let mut v = Vec::new();
            walk(b, &mut v);
            v
        };
        // the If's then-branch is __if's k != 0 arm (outlet 1, HI), the else-branch outlet 0 (LO)
        assert_eq!(
            prints(&q.targets[q.envs[0].target as usize].body),
            vec!["HI", "LO"]
        );
        assert_eq!(
            prints(&q.targets[q.envs[1].target as usize].body),
            vec!["F"]
        );
        // 8 x 0 delays + 1 + 0 flushed + 0 host + 2 env~
        assert_eq!(q.capacity, 3);
    }
