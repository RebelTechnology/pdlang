//! Per-tick work kept off the sample loop's every-iteration path (thumbv7em -O2, the OWL build): hvcc mode's
//! `tabplay~` decodes a pending command (two f32 -> i64 conversions, `__aeabi_f2lz` on Cortex-M) in a block of its
//! own, entered only at a tick start; a pd-mode queue `line~` computes its retarget's `biginc` (an fdiv) in the
//! block loop's run header, outside the sample loop.
use super::noalias_tests::m7_o2;
use pdlang_front::pdparse::CompatMode;
use std::collections::{BTreeMap, BTreeSet};

/// `[r pin] -> [tabplay~ plct] -> [dac~]` over a 1024-point table (the loop census's `plc_tabplay.pd` probe, kept outside this repository).
const PTABPLAY: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #N canvas 0 0 450 300 (subpatch) 0;\n#X array plct 1024 float 1;\n#A 0 0.5 -0.25 0.75 1 0.125;\n\
    #X coords 0 1 1024 -1 200 140 1 0 0;\n#X restore 20 80 graph;\n#X obj 20 110 r pin;\n\
    #X obj 20 140 tabplay~ plct;\n#X connect 3 0 4 0;\n#X connect 4 0 1 0;\n#X connect 4 0 1 1;\n";

/// `[loadbang] -> [0, 1 1000( -> [line~] -> [dac~]`, an `[r pin]` into the `line~`
/// (the loop census's `plc_lineramp.pd` probe, kept outside this repository).
const PLINERAMP: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #X obj 20 80 loadbang;\n#X msg 20 110 0 \\, 1 1000;\n#X obj 20 140 r pin;\n#X obj 20 170 line~;\n\
    #X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 4 0 5 0;\n#X connect 5 0 1 0;\n#X connect 5 0 1 1;\n";

/// One function's blocks: label -> (its instruction lines, its successor labels).
type Cfg = BTreeMap<String, (Vec<String>, Vec<String>)>;

/// The control-flow graph and the entry block of each defined function in `ir` that holds a block named `i.body`
/// (the sample loop's header), by function name.
fn loop_functions(ir: &str) -> Vec<(String, Cfg, String)> {
    let mut out = Vec::new();
    for def in ir.split("\ndefine ").skip(1) {
        let name = def
            .split('@')
            .nth(1)
            .and_then(|s| s.split('(').next())
            .unwrap_or("?")
            .to_string();
        let body = def.split("\n}").next().unwrap_or("");
        let mut cfg: Cfg = BTreeMap::new();
        let mut cur = String::from("entry");
        let mut first: Option<String> = None;
        for l in body.lines().skip(1) {
            let head = l.split(';').next().unwrap_or("").trim_end();
            if !l.starts_with(' ') && head.ends_with(':') {
                cur = head.trim_end_matches(':').to_string();
                cfg.entry(cur.clone()).or_default();
                first.get_or_insert_with(|| cur.clone());
                continue;
            }
            let t = l.trim_start();
            if t.is_empty() {
                continue;
            }
            first.get_or_insert_with(|| cur.clone());
            let e = cfg.entry(cur.clone()).or_default();
            e.0.push(t.to_string());
            if t.starts_with("br ") || t.starts_with("switch ") {
                for part in t.split("label %").skip(1) {
                    let lab: String = part
                        .chars()
                        .take_while(|c| !matches!(c, ',' | ' ' | ']'))
                        .collect();
                    e.1.push(lab);
                }
            }
        }
        if cfg.contains_key("i.body") {
            out.push((name, cfg, first.unwrap_or_default()));
        }
    }
    out
}

/// The blocks reachable from `from` without entering `avoid`.
fn reach(cfg: &Cfg, from: &str, avoid: Option<&str>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from.to_string()];
    while let Some(b) = stack.pop() {
        if Some(b.as_str()) == avoid || !seen.insert(b.clone()) {
            continue;
        }
        if let Some((_, succ)) = cfg.get(&b) {
            stack.extend(succ.iter().cloned());
        }
    }
    seen
}

/// The sample loop's latches: the blocks that branch back to `i.body` and that `i.body` dominates (a block loop's run
/// header also branches to `i.body`, from outside the sample loop).
fn latches(cfg: &Cfg, entry: &str) -> Vec<String> {
    let outside = reach(cfg, entry, Some("i.body"));
    cfg.iter()
        .filter(|(b, (_, s))| s.iter().any(|t| t == "i.body") && !outside.contains(*b))
        .map(|(b, _)| b.clone())
        .collect()
}

/// The sample loop's blocks (the natural loop of its back edges): `i.body` and every block that reaches a latch
/// without passing `i.body`.
fn loop_blocks(cfg: &Cfg, lat: &[String]) -> BTreeSet<String> {
    let mut lp: BTreeSet<String> = cfg
        .keys()
        .filter(|b| {
            let r = reach(cfg, b, Some("i.body"));
            lat.iter().any(|l| r.contains(l))
        })
        .cloned()
        .collect();
    lp.insert("i.body".to_string());
    lp
}

/// Whether the loop block `b` runs on every iteration: it dominates every latch (no path from `i.body` to a latch
/// avoids it).
fn every_iteration(cfg: &Cfg, lat: &[String], b: &str) -> bool {
    if b == "i.body" {
        return true;
    }
    let mut r = BTreeSet::new();
    for s in &cfg["i.body"].1 {
        r.extend(reach(cfg, s, Some(b)));
    }
    !lat.iter().any(|l| r.contains(l))
}

/// The loop blocks of each sample-loop function of `ir` holding a line that contains `pat`, each with whether it runs
/// on every iteration; and the count of such lines outside the loop.
fn sites(ir: &str, pat: &str) -> (Vec<(String, bool)>, usize) {
    sites_where(ir, |l| l.contains(pat))
}

/// [`sites`] of the lines `hit` accepts.
pub(super) fn sites_where(ir: &str, hit: impl Fn(&str) -> bool) -> (Vec<(String, bool)>, usize) {
    let (mut inside, mut outside) = (Vec::new(), 0);
    for (f, cfg, entry) in loop_functions(ir) {
        let lat = latches(&cfg, &entry);
        assert!(!lat.is_empty(), "{}: no sample-loop latch", f);
        let lp = loop_blocks(&cfg, &lat);
        for (b, (lines, _)) in cfg.iter() {
            let n = lines.iter().filter(|l| hit(l)).count();
            if n == 0 {
                continue;
            }
            if lp.contains(b) {
                inside.push((format!("{}:{}", f, b), every_iteration(&cfg, &lat, b)));
            } else {
                outside += n;
            }
        }
    }
    (inside, outside)
}

/// hvcc mode: the two conversions sit in a block off the every-iteration path (or out of the loop), and the loop
/// still holds them for the tick start; the pd modes keep them out of the sample loop, as before.
#[test]
fn hvcc_tabplay_decode_is_off_the_every_iteration_path() {
    let ir = m7_o2(PTABPLAY, CompatMode::Hvcc);
    assert!(ir.contains("tabp0_"), "not the queue tabplay~ path\n{}", ir);
    let (inside, outside) = sites(&ir, "fptosi float");
    assert!(!inside.is_empty() || outside > 0, "no conversion\n{}", ir);
    // The pending test itself (the command flag's load) is on every iteration: the analysis sees the loop.
    let (flag, _) = sites(&ir, "%tabp0_flag = load");
    assert!(flag.iter().any(|(_, every)| *every), "{:?}\n{}", flag, ir);
    assert!(
        inside.iter().all(|(_, every)| !every),
        "a conversion on every iteration: {:?}\n{}",
        inside,
        ir
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = m7_o2(PTABPLAY, mode);
        let (inside, _) = sites(&ir, "fptosi float");
        assert!(inside.is_empty(), "{:?}: {:?}", mode, inside);
    }
}

/// libpd and pdlang mode: the queue `line~`'s division is in the run header, none is left inside the sample loop.
#[test]
fn pd_queue_line_biginc_is_outside_the_sample_loop() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = m7_o2(PLINERAMP, mode);
        assert!(
            ir.contains("qpdln_"),
            "{:?}: not the queue line~ path\n{}",
            mode,
            ir
        );
        let (inside, outside) = sites(&ir, " = fdiv ");
        assert!(
            inside.is_empty(),
            "{:?}: an fdiv in the sample loop: {:?}\n{}",
            mode,
            inside,
            ir
        );
        assert!(outside > 0, "{:?}: no biginc division\n{}", mode, ir);
    }
}
