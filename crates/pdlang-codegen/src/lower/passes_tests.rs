//! The front-end rewrite chain written once
//! (`build::front_end_passes`). Its output equals the three chains it replaced (copied below verbatim from
//! an earlier tree: `build_graph_module`'s, `queue_diag`'s and `queue_census`'s) on every loadable patch of
//! tests/corpus/corpus.txt in all three modes, warnings included; the queue chains differ only on a `switch~` patch
//! in a pd mode (they run `lower_switches` as the graph walk does). Plus the D1c measurement (docs/ARCHITECTURE.md):
//! `control::lower_hv_init` on its own output, and on the chain's output, is a no-op. The hvcc-mode `tabosc4~`
//! split (`expand_hv_tabosc`, added to the list later, after the checks) is added to the copies at its place.
use super::*;
use crate::lower::*;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// The earlier `build_graph_module`'s chain, the eprintln!s collected.
fn old_graph_chain(patch: &Patch, warns: &mut Vec<String>) -> Result<Patch, String> {
    let ek = pdlang_control::control::else_knob_as_knob(patch);
    let ek = super::super::switch::lower_switches(&ek)?;
    let hvi = pdlang_control::control::lower_hv_init(&ek)?;
    pdlang_control::control::check_cyclone_bitwise_lets(&hvi)?;
    pdlang_control::control::check_pow_lets(&hvi)?;
    super::super::sigexpr::check_sig_expr_boxes(&hvi)?;
    let hvi = super::super::eval::tabsig::expand_hv_tabosc(&hvi)?;
    let cyc = pdlang_control::control::drop_cyclone_bitwise_messages(&hvi);
    let (cyc, plain_warns) = pdlang_control::control::drop_plain_inlet_messages(&cyc);
    for w in &plain_warns {
        warns.push(w.clone());
    }
    for w in pdlang_control::control::binop_arg_warnings(&cyc) {
        warns.push(w);
    }
    let cyc = pdlang_control::control::insert_cyclone_cmp_vars(&cyc);
    let cyc = pdlang_control::control::expand_clip_controls(&cyc);
    let cyc = pdlang_control::control::expand_lop_controls(&cyc);
    let cyc = pdlang_control::control::insert_binop_vars(&cyc);
    let cyc = super::super::eval::tabsig::tabosc_scalar_inlets(&cyc);
    Ok(pdlang_control::control::desugar_gui(&cyc))
}

/// The earlier `queue_diag` / `queue_census`'s chain: no
/// `lower_switches`, no checks, no warnings.
fn old_queue_chain(patch: &Patch) -> Result<Patch, String> {
    let ek = pdlang_control::control::else_knob_as_knob(patch);
    let hvi = pdlang_control::control::lower_hv_init(&ek)?;
    let hvi = super::super::eval::tabsig::expand_hv_tabosc(&hvi)?;
    let cyc = pdlang_control::control::drop_cyclone_bitwise_messages(&hvi);
    let cyc = pdlang_control::control::drop_plain_inlet_messages(&cyc).0;
    let cyc = pdlang_control::control::insert_cyclone_cmp_vars(&cyc);
    let cyc = pdlang_control::control::expand_clip_controls(&cyc);
    let cyc = pdlang_control::control::expand_lop_controls(&cyc);
    let cyc = pdlang_control::control::insert_binop_vars(&cyc);
    let cyc = super::super::eval::tabsig::tabosc_scalar_inlets(&cyc);
    Ok(pdlang_control::control::desugar_gui(&cyc))
}

fn new_graph_chain(patch: &Patch, warns: &mut Vec<String>) -> Result<Patch, String> {
    front_end_passes(patch, &graph_checks, &mut |w| warns.push(w.to_string()))
        .map_err(Diag::into_text)
}

fn new_queue_chain(patch: &Patch) -> Result<Patch, String> {
    front_end_passes(patch, &no_checks, &mut |_| {}).map_err(Diag::into_text)
}

fn root() -> std::path::PathBuf {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .canonicalize()
        .expect("worktree root")
}

/// Every patch path of tests/corpus/corpus.txt (both sides of a `=>` row; `@anchors` rows are unit-test texts, not
/// files, and are skipped), absolute, de-duplicated, in file order.
fn corpus_paths() -> Vec<std::path::PathBuf> {
    let root = root();
    let text = std::fs::read_to_string(root.join("tests/corpus/corpus.txt")).expect("corpus.txt");
    let mut out: Vec<std::path::PathBuf> = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('@') {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        let mut cands = vec![toks[0]];
        if toks.len() > 2 && toks[1] == "=>" {
            cands.push(toks[2]);
        }
        for c in cands {
            // a leading `$NAME/` names an input checkout (tests/corpus/corpus.txt's header)
            let c = match c.strip_prefix('$').and_then(|r| r.split_once('/')) {
                Some((n, tail)) => {
                    let n = n.trim_start_matches('{').trim_end_matches('}');
                    let v = std::env::var(n).unwrap_or_else(|_| {
                        panic!("tests/corpus/corpus.txt: ${n} is not set ({c})")
                    });
                    format!("{}/{}", v.trim_end_matches('/'), tail)
                }
                None => c.to_string(),
            };
            let p = std::path::Path::new(&c);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            };
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    // corpus.txt holds no `switch~`, `tabosc4~`, cyclone binop, user `[r __hv_init]` or warned patch: + the probe
    // dirs of the cycles that built them (every .pd below each whose file name starts with the dir's prefix, sorted).
    for (dir, prefix) in CARRIER_DIRS {
        let mut v = Vec::new();
        walk_pd_files(&root.join(dir), &mut v);
        v.retain(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix))
        });
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// (dir, file-name prefix): the `switch~` / `route` patches (with the `p155gabs.pd` abstraction) are the
/// compliance suite's p155 and p341 rows, the `tabosc4~` patches its p148 rows.
const CARRIER_DIRS: &[(&str, &str)] = &[
    ("tests/patches/vanobj", "p155"),
    ("tests/patches/vanobj", "p341"),
    ("tests/patches/tabsig", "p148"),
    ("crates/pdlang-codegen/testdata/init/ctl", ""),
    ("crates/pdlang-codegen/testdata/binop/probes", ""),
    ("crates/pdlang-codegen/testdata/cycbit/probes", ""),
    ("crates/pdlang-codegen/testdata/bp-list-probes/probes", ""),
];

fn walk_pd_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let rd = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {}", dir.display(), e));
    for e in rd.filter_map(|e| e.ok()) {
        let p = e.path();
        if p.is_dir() {
            walk_pd_files(&p, out);
        } else if p.extension().map(|x| x == "pd") == Some(true) {
            out.push(p);
        }
    }
}

fn load(path: &std::path::Path, mode: CompatMode) -> Option<Patch> {
    let text = std::fs::read_to_string(path).ok()?;
    let (mut p, _) =
        pdlang_front::pdtree::load_patch_file_mode(path.to_str()?, &text, mode).ok()?;
    p.compat = mode;
    Some(p)
}

const GUIS: &[&str] = &[
    "hsl",
    "vsl",
    "tgl",
    "bng",
    "nbx",
    "hradio",
    "vradio",
    "knob",
    "else/knob",
    "popmenu",
    "else/popmenu",
    "floatatom",
];

fn has(p: &Patch, f: impl Fn(&pdlang_front::pdparse::Node) -> bool) -> bool {
    p.nodes.iter().any(f)
}

fn is_cyclone(n: &pdlang_front::pdparse::Node) -> bool {
    let b = n.name.strip_prefix("cyclone/").unwrap_or(&n.name);
    crate::lower::is_cyclone_comparison(&n.name) || b.starts_with("bit")
}

fn is_hv_init_recv(n: &pdlang_front::pdparse::Node) -> bool {
    matches!(n.name.as_str(), "r" | "receive")
        && n.body.first().map(|s| s.as_str()) == Some("__hv_init")
        || matches!(n.name.as_str(), "r" | "receive")
            && n.args
                .first()
                .map(|a| format!("{:?}", a).contains("__hv_init"))
                == Some(true)
}

/// The pass list's output (patch, error text, warnings) equals the old graph-walk chain's on every corpus
/// patch in every mode; the queue chain equals the old queue chain's except on a `switch~` patch in a pd mode.
/// The carriers the task names (a GUI, a `clip~`, a `tabosc4~`, a cyclone binop, a `switch~` in a pd mode)
/// are each compared at least once.
#[test]
fn pass_list_equals_old_chains_on_corpus() {
    let paths = corpus_paths();
    assert!(paths.len() > 150, "corpus paths {}", paths.len());
    let (mut compared, mut gui, mut clip, mut tabosc, mut cyc, mut sw_pd, mut warned) =
        (0, 0, 0, 0, 0, 0, 0);
    let mut queue_moved: Vec<String> = Vec::new();
    for path in &paths {
        for mode in MODES {
            let Some(p) = load(path, mode) else { continue };
            compared += 1;
            gui += has(&p, |n| GUIS.contains(&n.name.as_str())) as usize;
            clip += has(&p, |n| n.name == "clip~") as usize;
            tabosc += has(&p, |n| n.name == "tabosc4~") as usize;
            cyc += has(&p, is_cyclone) as usize;
            let sw = has(&p, |n| n.name == "switch~");
            sw_pd += (sw && mode != CompatMode::Hvcc) as usize;
            let (mut ow, mut nw) = (Vec::new(), Vec::new());
            // The pd modes' drop of the words after a send / receive name (`drop_extra_bus_words`, a number among
            // them: `[r __hv_init 0]`) comes before the old chain's passes.
            let old_in = if mode == CompatMode::Hvcc {
                p.clone()
            } else {
                pdlang_control::control::drop_extra_bus_words(&p).0
            };
            let old = old_graph_chain(&old_in, &mut ow);
            let new = new_graph_chain(&p, &mut nw);
            assert_eq!(old, new, "graph chain: {} {:?}", path.display(), mode);
            // Each mode's `extra-arguments` warning on the words it ignores after a send / receive name
            // (`drop_extra_bus_words`) has no counterpart in the old chain.
            let bus = |w: &String| {
                (w.contains("(hvcc's `") || w.contains("(Pd's `"))
                    && w.contains("` reads only its name")
            };
            let nw_old: Vec<String> = nw.iter().filter(|w| !bus(w)).cloned().collect();
            assert_eq!(ow, nw_old, "graph warnings: {} {:?}", path.display(), mode);
            warned += !nw.is_empty() as usize;
            let (oq, nq) = (old_queue_chain(&old_in), new_queue_chain(&p));
            if oq != nq {
                assert!(
                    sw && mode != CompatMode::Hvcc,
                    "queue chain moved without a switch~ in a pd mode: {} {:?}",
                    path.display(),
                    mode
                );
                queue_moved.push(format!("{} {:?}", path.display(), mode));
            }
        }
    }
    eprintln!(
        "compared {} gui {} clip {} tabosc4 {} cyclone {} switch-pd {} warned {} queue-moved {:?}",
        compared, gui, clip, tabosc, cyc, sw_pd, warned, queue_moved
    );
    assert!(compared > 450, "compared {}", compared);
    for (what, n) in [
        ("gui", gui),
        ("clip~", clip),
        ("tabosc4~", tabosc),
        ("cyclone", cyc),
        ("switch~ pd", sw_pd),
        ("warning", warned),
    ] {
        assert!(n > 0, "no corpus patch holds a {}", what);
    }
}

/// The two warnings the graph walk prints come out of the pass list with the same texts in the same order
/// (a plain-inlet message and a binop non-number argument), and the queue chain drops them.
#[test]
fn pass_list_warnings_match_old_chain() {
    let text = "#N canvas 0 0 450 300 12;\n\
#X msg 10 10 0.5;\n\
#X obj 10 40 rpole~ 0.9;\n\
#X obj 10 70 -~ x;\n\
#X obj 10 100 osc~ 440;\n\
#X obj 10 130 dac~;\n\
#X connect 0 0 1 0;\n\
#X connect 3 0 1 0;\n\
#X connect 1 0 2 0;\n\
#X connect 2 0 4 0;\n";
    for mode in MODES {
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        let (mut ow, mut nw) = (Vec::new(), Vec::new());
        assert_eq!(
            old_graph_chain(&p, &mut ow),
            new_graph_chain(&p, &mut nw),
            "{:?}",
            mode
        );
        assert_eq!(ow, nw, "{:?}", mode);
        assert_eq!(nw.len(), 2, "{:?} {:?}", mode, nw);
        assert_eq!(old_queue_chain(&p), new_queue_chain(&p), "{:?}", mode);
    }
}

/// A `switch~` patch in a pd mode: the queue chain runs `lower_switches` (the hidden `sig~`), and a refused
/// `switch~` is the queue reports' refusal (`queue_diag` Err, `queue_refusal_census` its one line).
#[test]
fn queue_chain_lowers_switch_in_pd_modes() {
    let ok = "#N canvas 0 0 450 300 12;\n\
#X obj 10 10 osc~ 440;\n\
#X obj 10 40 dac~;\n\
#X obj 10 70 switch~;\n\
#X connect 0 0 1 0;\n";
    let bad = "#N canvas 0 0 450 300 12;\n\
#X obj 10 10 osc~ 440;\n\
#X obj 10 40 dac~;\n\
#X obj 10 70 switch~ 128;\n\
#X connect 0 0 1 0;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", ok).expect("parses");
        p.compat = mode;
        let q = new_queue_chain(&p).expect("lowers");
        assert!(!q.nodes.iter().any(|n| n.name == "switch~"), "{:?}", mode);
        assert_eq!(Ok(q), new_graph_chain(&p, &mut Vec::new()), "{:?}", mode);
        let mut b = pdlang_front::pdtree::parse_patch_file("t.pd", bad).expect("parses");
        b.compat = mode;
        let e = super::super::switch::lower_switches(&b).expect_err("refused");
        assert_eq!(queue_diag(&b), Err(e.clone()), "{:?}", mode);
        assert_eq!(queue_refusal_census(&b), vec![e.into_text()], "{:?}", mode);
    }
}

/// D1c (measurement): `ControlPlan::build` re-runs `control::lower_hv_init` on a patch the pass list already
/// lowered. Measured on every corpus / carrier patch and mode: `lower_hv_init` of its own output is always a
/// no-op, but `lower_hv_init` of the PASS LIST's output is not: a later pass can make a node the first run did
/// not refuse (the rows pinned in `NOT_IDEMPOTENT`), so the re-run is not dead code and is kept (D1c finding,
/// docs/ARCHITECTURE.md 1.5).
#[test]
fn lower_hv_init_is_idempotent_on_corpus() {
    let root = root();
    let (mut checked, mut with_recv) = (0, 0);
    let mut moved: Vec<String> = Vec::new();
    for path in corpus_paths() {
        for mode in MODES {
            let Some(p) = load(&path, mode) else { continue };
            let recv = has(&p, is_hv_init_recv);
            if let Ok(once) = pdlang_control::control::lower_hv_init(&p) {
                assert_eq!(
                    pdlang_control::control::lower_hv_init(&once).as_ref(),
                    Ok(&once),
                    "lower_hv_init twice: {} {:?}",
                    path.display(),
                    mode
                );
            }
            if let Ok(out) = new_graph_chain(&p, &mut Vec::new()) {
                checked += 1;
                with_recv += recv as usize;
                let again = pdlang_control::control::lower_hv_init(&out);
                if again.as_ref() != Ok(&out) {
                    let rel = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    let what = match &again {
                        Ok(_) => "changed".to_string(),
                        Err(e) => {
                            format!(
                                "Err {}",
                                e.text().split(':').take(2).collect::<Vec<_>>().join(":")
                            )
                        }
                    };
                    moved.push(format!("{} {:?} {}", rel, mode, what));
                }
            }
        }
    }
    eprintln!(
        "hv_init idempotence: checked {} with [r __hv_init] {} not idempotent {:#?}",
        checked, with_recv, moved
    );
    assert!(checked > 300, "checked {}", checked);
    assert!(with_recv > 0, "no corpus patch with a user [r __hv_init]");
    assert_eq!(moved, NOT_IDEMPOTENT, "lower_hv_init after the pass list");
}

/// The measured rows where `lower_hv_init` of the pass list's output is not the output (path, mode, result): none
/// (the pd modes, where the pass list's `s __hv_init` was one, leave every patch to `lower_hv_init` as it is).
const NOT_IDEMPOTENT: &[&str] = &[];
