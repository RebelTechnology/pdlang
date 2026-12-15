//! A send / receive name and a `sel` case holding a literal `$` (file text `\\\$0-rm-1`, Pd's plain symbol
//! `$0-rm-1`) in the pd modes: [`bus_key`] names the bus by Pd's symbol, so a dollar the load keeps as written
//! (`\$2` past an abstraction's one argument) and its literal spelling (`\\\$2`) are one bus, and a run-time
//! `makefilename` id reaches a literal-`$` receive. Every other `$`, backslash or quote stays refused, and hvcc mode's
//! load writes such a dollar as `\\<n>`, which stays refused. The renders against libpd are the compliance test
//! suite's `pdrv_*` rows (`tests/cases/dolrecv.mk`).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// The root file `main` (with the files `files` beside it, in a fresh scratch folder) as `mode` loads it.
fn load(tag: &str, main: &str, files: &[(&str, &str)], mode: CompatMode) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!(
        "pdlang_dolrecv_{}_{:?}_{}",
        tag,
        mode,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    for (n, t) in files {
        std::fs::write(d.join(n), format!("{}{}", H, t)).expect("write");
    }
    let text = format!("{}{}", H, main);
    let path = d.join("main.pd");
    std::fs::write(&path, &text).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), &text, mode).expect("loads");
    let _ = std::fs::remove_dir_all(&d);
    p.compat = mode;
    p
}

/// The bus names of `p`'s sends and receives, in node order.
fn buses(p: &Patch) -> Vec<Result<String, Diag>> {
    p.nodes
        .iter()
        .filter(|n| is_send_obj(n) || is_recv_obj(n))
        .map(bus_name)
        .collect()
}

#[test]
fn a_literal_dollar_is_a_bus_key_as_written_and_a_kept_one_reads_as_a_dollar() {
    for (s, k) in [
        ("stop", "stop"),
        ("$0-rm-1", "$0-rm-1"),
        ("a$b$", "a$b$"),
        ("$", "$"),
        ("\\$1-stop", "$1-stop"),
        ("a-\\$2", "a-$2"),
        ("\\$1-\\$10", "$1-$10"),
    ] {
        assert_eq!(bus_key(s).as_deref(), Some(k), "{}", s);
    }
}

#[test]
fn backslashes_quotes_spaces_and_a_kept_dollar_with_no_number_are_no_bus_key() {
    for s in [
        "",
        "a\\b",
        "\\\\1001-rm-1",
        "\\$",
        "\\$x",
        "$1-\"a",
        "\\$1\\,",
        "a b",
        "a\tb",
        "\u{e9}",
    ] {
        assert_eq!(bus_key(s), None, "{}", s);
    }
}

/// `[loadbang] -> [s \\\$0-rm-1]`, `[r \\\$0-rm-1] -> [print got]` (a constant literal-`$` send at load).
const LB_SEND: &str =
    "#X obj 0 0 loadbang;\n#X obj 0 0 s \\\\\\$0-rm-1;\n#X obj 0 0 r \\\\\\$0-rm-1;\n\
                       #X obj 0 0 print got;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";

#[test]
fn a_literal_dollar_send_reaches_its_receive_on_the_static_schedule() {
    for mode in PD_MODES {
        let p = load("lb", LB_SEND, &[], mode);
        assert_eq!(
            buses(&p),
            vec![Ok("$0-rm-1".into()), Ok("$0-rm-1".into())],
            "{:?}",
            mode
        );
        let plan =
            ControlPlan::build(&desugar_gui(&p)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan.is_some(), "{:?}: a static plan", mode);
    }
}

#[test]
fn hvcc_mode_names_the_literal_dollar_with_a_backslash_and_refuses_it() {
    let p = load("hv", LB_SEND, &[], CompatMode::Hvcc);
    for b in buses(&p) {
        let e = b.expect_err("refused");
        assert!(
            e.text()
                .contains("(a `$`, backslash or quote in the name) is not supported"),
            "{}",
            e
        );
        assert!(e.text().contains("`\\\\1"), "{}", e);
    }
}

/// A `metro` counter's `[makefilename \\\$0-rm-%d]` string as a nameless `[s]`'s name (through `[t b s]`) to
/// `[r \\\$0-rm-1]`, and into `[sel \\\$0-rm-2]`: the run-time queue's shape.
const MF_QUEUE: &str = "#X obj 0 0 r pin;\n#X obj 0 0 metro 100;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n\
                        #X obj 0 0 mod 3;\n#X obj 0 0 makefilename \\\\\\$0-rm-%d;\n#X obj 0 0 t b s;\n\
                        #X obj 0 0 s;\n#X obj 0 0 r \\\\\\$0-rm-1;\n#X obj 0 0 print got1;\n\
                        #X obj 0 0 sel \\\\\\$0-rm-2;\n#X obj 0 0 print sel2;\n\
                        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                        #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 0 10 0;\n\
                        #X connect 6 1 7 1;\n#X connect 6 0 7 0;\n#X connect 8 0 9 0;\n#X connect 10 0 11 0;\n";

#[test]
fn a_makefilename_id_names_a_literal_dollar_receive_and_sel_case_on_the_queue() {
    for mode in PD_MODES {
        let p = load("mf", MF_QUEUE, &[], mode);
        let sel = p.nodes.iter().find(|n| n.name == "sel").expect("a sel");
        assert_eq!(sel.args, vec![Arg::Sym("$0-rm-2".into())], "{:?}", mode);
        assert_eq!(
            super::super::prims::case_hash(sel, &sel.args[0]),
            Ok(hv_hash_str("$0-rm-2")),
            "{:?}",
            mode
        );
        build_queue(&desugar_gui(&p)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    }
}

#[test]
fn a_sel_case_with_a_backslash_or_a_kept_dollar_stays_refused() {
    let p = load("sel", "#X obj 0 0 sel x;\n", &[], CompatMode::Libpd);
    let n = |s: &str| {
        let mut n = p.nodes[0].clone();
        n.args = vec![Arg::Sym(s.into())];
        n
    };
    for s in ["a\\b", "\\$1-x", "\"q"] {
        let e = super::super::prims::case_hash(&n(s), &Arg::Sym(s.into())).expect_err("refused");
        assert!(
            e.text()
                .contains("(a `$`, backslash or quote) is not supported"),
            "{}",
            e
        );
    }
}

#[test]
fn a_kept_dollar_and_its_literal_spelling_name_one_bus() {
    // `[pdrv_ab a]` holds `[s \$1-\$2]`: its `\$2` is past the one argument, which the load keeps as written
    // (`a-\$2`, Pd's symbol `a-$2`); the root's `[r a-\\\$2]` is the plain symbol `a-$2`.
    let ab = "#X obj 0 0 inlet;\n#X obj 0 0 s \\$1-\\$2;\n#X connect 0 0 1 0;\n";
    let main = "#X obj 0 0 loadbang;\n#X obj 0 0 pdrv_ab a;\n#X obj 0 0 r a-\\\\\\$2;\n#X obj 0 0 print lit;\n\
                #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    for mode in PD_MODES {
        let p = load("kept", main, &[("pdrv_ab.pd", ab)], mode);
        let args: Vec<_> = p
            .nodes
            .iter()
            .filter(|n| is_send_obj(n) || is_recv_obj(n))
            .map(|n| n.args.clone())
            .collect();
        assert!(
            args.contains(&vec![Arg::Sym("a-\\$2".into())]),
            "{:?}: {:?}",
            mode,
            args
        );
        assert!(
            args.contains(&vec![Arg::Sym("a-$2".into())]),
            "{:?}: {:?}",
            mode,
            args
        );
        assert_eq!(
            buses(&p),
            vec![Ok("a-$2".into()), Ok("a-$2".into())],
            "{:?}",
            mode
        );
        let plan =
            ControlPlan::build(&desugar_gui(&p)).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        assert!(plan.is_some(), "{:?}: a static plan", mode);
    }
}
