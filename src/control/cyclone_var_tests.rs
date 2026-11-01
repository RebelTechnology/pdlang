    //! Cycle 57 (w1-cyclone2, B65 a): pd2hv's `var` insertion for a cyclone comparison inlet
    //! fed only by control ([P2], `harness/evidence/cyclone2-cycle57/hvcc_quotes.txt`).
    use super::*;
    use crate::pdparse::parse_patch;

    const PD: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 2;\n\
                      #X obj 0 0 >~;\n#X obj 0 0 <=~ 1;\n#X obj 0 0 *~ 2;\n#X obj 0 0 sig~ 3;\n\
                      #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n\
                      #X connect 1 0 3 0;\n#X connect 1 0 3 1;\n#X connect 1 0 4 0;\n\
                      #X connect 5 0 4 1;\n";

    #[test]
    fn control_only_comparison_inlets_get_a_sig() {
        let p = parse_patch(PD).unwrap();
        let q = insert_cyclone_cmp_vars(&p);
        // `>~` (node 2): both inlets converted (no arg) -> sig~ 6 (inlet 0), sig~ 7 (inlet 1).
        // `<=~ 1` (node 3): only inlet 0 (inlet 1 is the k of the arg form) -> sig~ 8.
        // vanilla `*~ 2` (node 4): untouched (not this cycle's scope).
        assert_eq!(q.nodes.len(), p.nodes.len() + 3);
        for (i, (binop, inlet)) in [(2, 0), (2, 1), (3, 0)].into_iter().enumerate() {
            let v = 6 + i;
            let n = q.node(v).unwrap();
            assert_eq!(
                (n.name.as_str(), n.args.clone()),
                ("sig~", vec![Arg::Num(0.0)])
            );
            assert!(q.edges.contains(&Edge {
                src_node: v,
                src_outlet: 0,
                dst_node: binop,
                dst_inlet: inlet
            }));
            assert!(q.edges.contains(&Edge {
                src_node: 1,
                src_outlet: 0,
                dst_node: v,
                dst_inlet: 0
            }));
        }
        assert!(q.edges.contains(&Edge {
            src_node: 1,
            src_outlet: 0,
            dst_node: 3,
            dst_inlet: 1
        }));
        assert!(q.edges.contains(&Edge {
            src_node: 1,
            src_outlet: 0,
            dst_node: 4,
            dst_inlet: 0
        }));
        assert!(!q.edges.iter().any(|e| e.src_node == 1 && e.dst_node == 2));
    }

    #[test]
    fn signal_fed_or_absent_inlets_unchanged() {
        // A signal into the left inlet (sig~ 5) and nothing into the right: no change at all.
        let pd = "#N canvas 0 0 100 100 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 lessthan~;\n\
                  #X connect 0 0 1 0;\n";
        let p = parse_patch(pd).unwrap();
        assert_eq!(insert_cyclone_cmp_vars(&p), p);
        // a bitwise abstraction is not a PdBinopObject: untouched.
        let pd = "#N canvas 0 0 100 100 10;\n#X msg 0 0 2;\n#X obj 0 0 bitand~;\n\
                  #X connect 0 0 1 0;\n";
        let p = parse_patch(pd).unwrap();
        assert_eq!(insert_cyclone_cmp_vars(&p), p);
    }
