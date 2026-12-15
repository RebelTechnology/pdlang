//! A message-box symbol holding a literal `$` (file text `\\\$0-q`, Pd's plain symbol `$0-q`) in the pd modes:
//! [`split_msg_in`] keeps its raw token through the split and [`parse_msg_tokens_pd`] reads it as that symbol
//! ([`pd_literal_dollar_symbol`]), so on the run-time queue it prints as Pd's symbol, hits a literal-`$` `sel` case
//! and names the bus of a nameless `[s]`. A message-time dollar (`\$1`, `\$0`, `\$0-\$1`) and a symbol atom `;`
//! keep their readings; hvcc mode's load writes such a dollar as `\\<n>`. The renders against libpd are the
//! compliance test suite's `pdlm_*` rows (`tests/cases/dollarmsg.mk`).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `main` as `mode` loads it (from a file in a fresh scratch folder).
fn load(tag: &str, main: &str, mode: CompatMode) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!(
        "pdlang_dollarmsg_{}_{:?}_{}",
        tag,
        mode,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    let text = format!("{}{}", H, main);
    let path = d.join("main.pd");
    std::fs::write(&path, &text).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), &text, mode).expect("loads");
    let _ = std::fs::remove_dir_all(&d);
    p.compat = mode;
    p
}

/// The message box of `p` whose body is `body` (its raw tokens joined by a space).
fn msg_box<'a>(p: &'a Patch, body: &str) -> &'a Node {
    p.nodes
        .iter()
        .find(|n| n.name == "msg" && n.body.join(" ") == body)
        .unwrap_or_else(|| panic!("a msg `{}`", body))
}

/// The queue's trace of `p` over `frames` at 48 kHz: `frame label: atoms` (built on a control-plan-sized stack).
fn queue_trace(p: &Patch, frames: u64) -> Vec<String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(super::super::sim::CTL_STACK_BYTES)
            .spawn_scoped(s, || queue_trace_here(p, frames))
            .expect("spawns")
            .join()
            .expect("joins")
    })
}

fn queue_trace_here(p: &Patch, frames: u64) -> Vec<String> {
    let q = build_queue(&desugar_gui(p)).unwrap_or_else(|e| panic!("{:?}: {}", p.compat, e));
    q.run(48000.0, frames)
        .into_iter()
        .map(|(t, l, v)| {
            let a: Vec<String> = v
                .iter()
                .map(|a| match a {
                    TVal::Bang => "bang".to_string(),
                    TVal::F(f) => format!("{f}"),
                    TVal::S(s) => s.clone(),
                })
                .collect();
            format!("{t} {l}: {}", a.join(" "))
        })
        .collect()
}

#[test]
fn an_escaped_dollar_symbol_token_is_the_plain_symbol() {
    for (t, s) in [
        ("\\\\\\$0-q", Some("$0-q")),
        ("a\\\\\\$1", Some("a$1")),
        ("\\$1", None),
        ("\\$0", None),
        ("\\$0-x", None),
        ("\\\\\\$0-\\$1", None),
        ("\\\\\\;", None),
        ("q", None),
        ("$", None),
    ] {
        assert_eq!(pd_literal_dollar_symbol(t).as_deref(), s, "{}", t);
    }
}

#[test]
fn the_pd_modes_split_keeps_the_token_and_parse_reads_the_symbol() {
    let main = "#X msg 0 0 symbol \\\\\\$0-q \\$1 \\\\\\;;\n";
    for mode in PD_MODES {
        let p = load("split", main, mode);
        let n = msg_box(&p, "symbol \\\\\\$0-q \\$1 \\\\\\;");
        let sp = split_msg_in(mode, n).expect("splits");
        assert!(sp.remote.is_empty(), "{:?}", mode);
        assert_eq!(
            sp.local,
            vec![vec![
                "symbol".to_string(),
                "\\\\\\$0-q".to_string(),
                "$1".to_string(),
                "\\\\\\;".to_string()
            ]],
            "{:?}",
            mode
        );
        let atoms = parse_msg_tokens_pd(mode, n, &sp.local[0], true, true).expect("parses");
        assert_eq!(
            atoms,
            vec![
                BoxAtom::Lit(MAtom::Sym("symbol".into())),
                BoxAtom::Lit(MAtom::Sym("$0-q".into())),
                BoxAtom::Dollar(1),
                BoxAtom::Lit(MAtom::Sym(";".into())),
            ],
            "{:?}",
            mode
        );
    }
}

#[test]
fn the_static_schedule_still_refuses_the_symbol_where_it_takes_none() {
    for mode in PD_MODES {
        let p = load("static", "#X msg 0 0 \\\\\\$0-q;\n", mode);
        let n = msg_box(&p, "\\\\\\$0-q");
        let e = parse_msg_body_pd(mode, n, false, true).expect_err("refused");
        assert!(
            e.text()
                .contains("symbol atom `\\\\\\$0-q`: symbols other than `stop` are not supported"),
            "{:?}: {}",
            mode,
            e
        );
    }
}

#[test]
fn a_dollar_symbol_and_a_remote_receiver_keep_their_readings() {
    // `\\\$0-\$1` is both escaped and a message-time dollar: Pd's dollar symbol `$0-$1`, kept as one.
    let main = "#X msg 0 0 \\\\\\$0-\\$1 \\; \\\\\\$0-r 5;\n";
    for mode in PD_MODES {
        let p = load("doll", main, mode);
        let n = msg_box(&p, "\\\\\\$0-\\$1 \\; \\\\\\$0-r 5");
        let sp = split_msg_in(mode, n).expect("splits");
        assert_eq!(sp, split_msg(n).expect("splits"), "{:?}", mode);
        assert_eq!(sp.local, vec![vec!["\\\\$0-$1".to_string()]], "{:?}", mode);
        assert_eq!(
            sp.remote,
            vec![("\\\\$0-r".to_string(), vec!["5".to_string()])],
            "{:?}",
            mode
        );
    }
}

#[test]
fn hvcc_mode_writes_the_dollar_with_a_backslash() {
    let p = load("hv", "#X msg 0 0 symbol \\\\\\$0-q;\n", CompatMode::Hvcc);
    let n = p.nodes.iter().find(|n| n.name == "msg").expect("a msg");
    let sp = split_msg_in(CompatMode::Hvcc, n).expect("splits");
    assert_eq!(sp, split_msg(n).expect("splits"));
    for t in sp.local.iter().flatten() {
        assert!(pd_literal_dollar_symbol(t).is_none(), "{}", t);
    }
}

/// `[loadbang] -> [t b b]`; right: `[symbol \\\$0-q(` into `[sel \\\$0-q]` (`[print selhit]` / `[print selmiss]`)
/// and `[print m]`; left: `[bang( -> [s \\\$0-q]`, `[r \\\$0-q] -> [print lit]`.
const SEL_LOAD: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 t b b;\n#X msg 0 0 bang;\n#X obj 0 0 s \\\\\\$0-q;\n\
                        #X obj 0 0 r \\\\\\$0-q;\n#X obj 0 0 print lit;\n#X msg 0 0 symbol \\\\\\$0-q;\n\
                        #X obj 0 0 sel \\\\\\$0-q;\n#X obj 0 0 print selhit;\n#X obj 0 0 print selmiss;\n\
                        #X obj 0 0 print m;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                        #X connect 1 1 6 0;\n#X connect 6 0 7 0;\n#X connect 6 0 10 0;\n#X connect 7 0 8 0;\n\
                        #X connect 7 1 9 0;\n#X connect 4 0 5 0;\n";

#[test]
fn the_symbol_hits_a_literal_dollar_sel_case_and_prints_as_pds_symbol_on_the_queue() {
    for mode in PD_MODES {
        let p = load("sel", SEL_LOAD, mode);
        assert_eq!(
            queue_trace(&p, 512),
            vec![
                "0 selhit: bang".to_string(),
                "0 m: symbol \\$0-q".to_string(),
                "0 lit: bang".to_string()
            ],
            "{:?}",
            mode
        );
    }
}

/// `[loadbang] -> [metro 100] -> [t b b]`; left: `[symbol \\\$0-q( -> [sel \\\$0-q]` (`[print selhit]` /
/// `[print selmiss]`); right: `[symbol \\\$0-q( -> [t b s]`, naming a nameless `[s]` then banging it;
/// `[r \\\$0-q] -> [print bus]`.
const NAMELESS: &str = "#X obj 0 0 loadbang;\n#X obj 0 0 metro 100;\n#X obj 0 0 t b b;\n\
                        #X msg 0 0 symbol \\\\\\$0-q;\n#X obj 0 0 sel \\\\\\$0-q;\n#X obj 0 0 print selhit;\n\
                        #X obj 0 0 print selmiss;\n#X msg 0 0 symbol \\\\\\$0-q;\n#X obj 0 0 t b s;\n\
                        #X obj 0 0 s;\n#X obj 0 0 r \\\\\\$0-q;\n#X obj 0 0 print bus;\n\
                        #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
                        #X connect 4 0 5 0;\n#X connect 4 1 6 0;\n#X connect 2 1 7 0;\n#X connect 7 0 8 0;\n\
                        #X connect 8 0 9 0;\n#X connect 8 1 9 1;\n#X connect 10 0 11 0;\n";

#[test]
fn the_symbol_names_the_bus_of_a_nameless_send_on_the_queue() {
    for mode in PD_MODES {
        let p = load("bus", NAMELESS, mode);
        let tr = queue_trace(&p, 4800 * 2 + 1);
        let want: Vec<String> = [0, 4800, 9600]
            .iter()
            .flat_map(|t| [format!("{t} bus: bang"), format!("{t} selhit: bang")])
            .collect();
        assert_eq!(tr, want, "{:?}", mode);
    }
}
