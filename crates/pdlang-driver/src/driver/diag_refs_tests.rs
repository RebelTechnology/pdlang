//! Diagnostics are written for a patch author: no text names the project's internal tracking ids (a backlog item, a
//! plan step, a cycle, a loop decision), pdlang's own sources (a `.rs` file) or a lowering node number (`node 12`; the
//! driver names a box by its ordinal, `diag_nodes_tests` checks the compiled texts), or hvcc's source internals (a
//! `.cpp` / `Hv*.c` / `Hv*.h` file, a `HeavyGraph.<fn>`, an hvcc C function or macro). The scan reads every string literal of the workspace's non-test
//! sources (`crates/*/src`, `src`): a test file, a `*_tests` directory and a `#[cfg(test)] mod ... { }` block are
//! skipped, as are comments, where such a reference may stay to explain a limit to a developer.
//!
//! Not a reference: the names a user writes or reads (`@hv_param`, `@hv_event`, `__hv_bang~`, `-fcompat=hvcc`),
//! Pd's source cited for its behaviour (`src/g_radio.c`), and the C names pdlang emits (`pdlang.h`,
//! `pdlang_host_load`). What hvcc does is said in words.

use std::path::{Path, PathBuf};

/// The literals the scan lets through, by file (a path suffix) and the reference's text.
const ALLOWED: &[(&str, &str)] = &[
    // A CPU feature name in the `-mcpu` help (`FPv4-SP-D16`), not a decision id.
    ("crates/pdlang-driver/src/driver/opts.rs", "D16"),
    // The `--noise-seed` help names the call a user reads the seeds from in hvcc's generated C (docs/CLI.md).
    ("crates/pdlang-driver/src/driver/opts.rs", "cRandom_init"),
    // The generated `pdlang.h` names the source its tables come from, for a developer who would edit it.
    ("crates/pdlang-driver/src/driver/header.rs", "header.rs"),
    // An LLVM basic-block name prefix in the emitted IR, read by nobody but a developer of the queue pool.
    (
        "crates/pdlang-codegen/src/lower/queue_gen/pool.rs",
        "pool.rs",
    ),
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn is_test_path(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with("tests.rs")
        || rel.parent().is_some_and(|p| {
            p.components().any(|c| {
                let s = c.as_os_str().to_str().unwrap_or("");
                s == "tests" || s.contains("_tests")
            })
        })
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut ents: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    ents.sort();
    for p in ents {
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// Each string literal of `src` outside comments and `#[cfg(test)] mod` blocks, but a `#[path = ...]` or
/// `include!(...)` file path: its text (a `\` line continuation folded as Rust folds it) with the source line of each
/// character.
fn literals(src: &str) -> Vec<Vec<(char, usize)>> {
    let c: Vec<char> = src.chars().collect();
    let n = c.len();
    let starts = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(k, ch)| c.get(i + k) == Some(&ch))
    };
    let ident = |ch: char| ch.is_alphanumeric() || ch == '_';
    let (mut i, mut line) = (0usize, 1usize);
    let mut out = Vec::new();
    while i < n {
        if starts(i, "#[cfg(test)]") {
            // A test module written inline: skip to its closing `}` at column 0.
            let mut j = i;
            while j < n && c[j] != '\n' {
                j += 1;
            }
            let mut k = j + 1;
            while k < n && c[k] != '\n' {
                k += 1;
            }
            let next: String = c[(j + 1).min(n)..k.min(n)].iter().collect();
            let next = next.trim();
            if next.starts_with("mod ") && next.ends_with('{') {
                let mut e = k;
                while e < n && !(c[e] == '\n' && starts(e + 1, "}\n")) {
                    e += 1;
                }
                let end = (e + 3).min(n);
                line += c[i..end].iter().filter(|x| **x == '\n').count();
                i = end;
                continue;
            }
        }
        if starts(i, "//") {
            while i < n && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if starts(i, "/*") {
            let mut j = i + 2;
            while j < n && !starts(j, "*/") {
                j += 1;
            }
            line += c[i..j.min(n)].iter().filter(|x| **x == '\n').count();
            i = j + 2;
            continue;
        }
        if c[i] == '\'' {
            // A char literal ('"', '\'', '\\'); a lifetime is passed over as one character.
            if i + 2 < n && c[i + 1] != '\\' && c[i + 2] == '\'' {
                i += 3;
                continue;
            }
            if i + 3 < n && c[i + 1] == '\\' && c[i + 3] == '\'' {
                i += 4;
                continue;
            }
        }
        let prev_ident = i > 0 && ident(c[i - 1]);
        if c[i] == 'r' && !prev_ident && (starts(i, "r\"") || starts(i, "r#")) {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < n && c[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < n && c[j] == '"' {
                let close = format!("\"{}", "#".repeat(hashes));
                let mut lit = Vec::new();
                j += 1;
                while j < n && !starts(j, &close) {
                    lit.push((c[j], line));
                    if c[j] == '\n' {
                        line += 1;
                    }
                    j += 1;
                }
                out.push(lit);
                i = j + close.chars().count();
                continue;
            }
        }
        if c[i] == '"' {
            let mut lit = Vec::new();
            let mut j = i + 1;
            while j < n && c[j] != '"' {
                if c[j] == '\\' && j + 1 < n {
                    if c[j + 1] == '\n' {
                        // A line continuation: the newline and the next line's leading whitespace are not in the text.
                        line += 1;
                        j += 2;
                        while j < n && c[j].is_whitespace() {
                            if c[j] == '\n' {
                                line += 1;
                            }
                            j += 1;
                        }
                        continue;
                    }
                    lit.push((c[j], line));
                    lit.push((c[j + 1], line));
                    j += 2;
                    continue;
                }
                lit.push((c[j], line));
                if c[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            // A module's or an included file's path (`#[path = "x_tests.rs"]`, `include!("...")`) is no text.
            let before: String = c[i.saturating_sub(16)..i].iter().collect();
            if !["#[path = ", "include!(", "include_str!(", "include_bytes!("]
                .iter()
                .any(|p| before.ends_with(p))
            {
                out.push(lit);
            }
            i = j + 1;
            continue;
        }
        if c[i] == '\n' {
            line += 1;
        }
        i += 1;
    }
    out
}

/// The internal references in `t`: (index of the first character, the reference's text).
fn references(t: &[char]) -> Vec<(usize, String)> {
    let n = t.len();
    let ident = |k: usize| k < n && (t[k].is_alphanumeric() || t[k] == '_');
    let at = |k: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(m, ch)| t.get(k + m) == Some(&ch))
    };
    let digits = |k: usize| {
        let mut e = k;
        while e < n && t[e].is_ascii_digit() {
            e += 1;
        }
        e
    };
    let word_end = |k: usize| {
        let mut e = k;
        while ident(e) {
            e += 1;
        }
        e
    };
    let text = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let start = i == 0 || !ident(i - 1);
        let mut hit: Option<usize> = None;
        if start {
            // An id: B<n>[a-z], B-OP<n>, BT<n>.., DE<n>, ESC<n>, S<n>, D<n>, K<n>.
            for (pre, tail) in [
                ("B-OP", "none"),
                ("BT", "alnum"),
                ("DE", "none"),
                ("ESC", "none"),
                ("B", "lower"),
                ("S", "none"),
                ("D", "none"),
                ("K", "none"),
            ] {
                let p = i + pre.chars().count();
                if !at(i, pre) || p >= n || !t[p].is_ascii_digit() {
                    continue;
                }
                let mut e = digits(p);
                match tail {
                    "alnum" => e = word_end(e),
                    "lower" if e < n && t[e].is_ascii_lowercase() => e += 1,
                    _ => {}
                }
                if !ident(e) {
                    hit = Some(e);
                    break;
                }
            }
            for w in ["cycle ", "step "] {
                let p = i + w.len();
                if hit.is_none() && at(i, w) && p < n && t[p].is_ascii_digit() {
                    hit = Some(digits(p));
                }
            }
            if hit.is_none() && at(i, "backlog") {
                hit = Some(i + "backlog".len());
            }
            // A lowering node number (`node 12`): a user reads the box's ordinal in its canvas (`object 12`).
            let p = i + "node ".len();
            if hit.is_none() && at(i, "node ") && p < n && t[p].is_ascii_digit() {
                hit = Some(digits(p));
            }
            if hit.is_none() {
                let e = word_end(i);
                let w = text(i, e);
                // hvcc's source files (`HeavyContext.cpp`, `HvControlList.c` / `.h`) and Python classes (`HeavyGraph.`).
                let dotted = e < n && t[e] == '.';
                let ext_end = word_end(e + 1);
                let ext = if dotted {
                    text(e + 1, ext_end)
                } else {
                    String::new()
                };
                let sub = |a: usize, b: usize| {
                    t.get(a..b)
                        .map(|s| s.iter().collect::<String>())
                        .unwrap_or_default()
                };
                let upper_at =
                    |k: usize| sub(k, k + 1).starts_with(|ch: char| ch.is_ascii_uppercase());
                // An hvcc object's C function: `cVar_init_s`, `cRandom_init`.
                let cs: Vec<char> = w.chars().collect();
                let c_fn = cs.len() > 3
                    && cs[0] == 'c'
                    && cs[1].is_ascii_uppercase()
                    && cs.iter().position(|ch| *ch == '_').is_some_and(|u| {
                        u > 2
                            && cs[2..u].iter().all(|ch| ch.is_ascii_lowercase())
                            && cs.get(u + 1).is_some_and(|ch| ch.is_ascii_lowercase())
                    });
                // An hvcc C name (`hv_assert`, `hv_uint32_t`); `@hv_param` and `__hv_bang~` are a user's names.
                let hv_c = w
                    .strip_prefix("hv_")
                    .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_alphabetic()))
                    && !(i > 0 && t[i - 1] == '@');
                // pdlang's own Rust sources (`bounds.rs`).
                let file = dotted
                    && (((ext == "cpp" || ext == "rs") && e > i)
                        || (w.starts_with("Hv") && (ext == "c" || ext == "h")));
                if file {
                    hit = Some(ext_end);
                } else if dotted
                    && ext_end > e + 1
                    && (w.starts_with("Heavy") || w.starts_with("HLang"))
                {
                    hit = Some(e + 1);
                } else if hv_c
                    || c_fn
                    || (w.starts_with("HV_") && upper_at(i + 3))
                    || (w.starts_with("msg_get") && upper_at(i + 7))
                    || w.contains("sendMessageToReceiver")
                {
                    hit = Some(e);
                }
            }
        }
        match hit {
            Some(e) => {
                out.push((i, text(i, e)));
                i = e.max(i + 1);
            }
            None => i += 1,
        }
    }
    out
}

/// Every reference in the workspace's non-test string literals: "file:line: text".
fn scan() -> Vec<String> {
    let root = workspace_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("src"), &mut files);
    let mut out = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_path_buf();
        let rels = rel.to_string_lossy().replace('\\', "/");
        if is_test_path(&rel) {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        for lit in literals(&src) {
            let chars: Vec<char> = lit.iter().map(|x| x.0).collect();
            for (k, r) in references(&chars) {
                if ALLOWED.iter().any(|(p, a)| *p == rels && *a == r) {
                    continue;
                }
                out.push(format!("{}:{}: {}", rels, lit[k].1, r));
            }
        }
    }
    out
}

#[test]
fn no_diagnostic_text_names_an_internal_reference() {
    let hits = scan();
    assert!(
        hits.is_empty(),
        "{} internal reference(s) in diagnostic texts (say the reason for a patch author; a developer's reference \
         may stay in a comment beside the text):\n{}",
        hits.len(),
        hits.join("\n")
    );
}

#[test]
fn the_scan_finds_each_reference_form_and_passes_the_user_names() {
    let refs = |s: &str| -> Vec<String> {
        let c: Vec<char> = s.chars().collect();
        references(&c).into_iter().map(|x| x.1).collect()
    };
    for (text, want) in [
        ("not lowered (B39)", "B39"),
        ("(B99 (b): host MIDI", "B99"),
        ("B105 step 4", "B105"),
        ("(B-OP3 S5, cycle 66)", "B-OP3"),
        ("(D7 step 3)", "D7"),
        ("BT12a", "BT12a"),
        ("DE4", "DE4"),
        ("ESC2", "ESC2"),
        ("K9 rule", "K9"),
        ("cycle 53", "cycle 53"),
        ("the backlog item", "backlog"),
        ("test_midi_out.cpp:66", "test_midi_out.cpp"),
        ("HvControlDelay.c:61", "HvControlDelay.c"),
        ("HvControlList.h", "HvControlList.h"),
        ("the pending-slot bound (`bounds.rs`)", "bounds.rs"),
        ("Rule T (`rule_t.rs`)", "rule_t.rs"),
        ("`s` (node 2097173):", "node 2097173"),
        ("but node 0 connects", "node 0"),
        ("(HeavyGraph.order_signal_objects)", "HeavyGraph."),
        ("(HLangRandom.reduce)", "HLangRandom."),
        ("an hv_assert in", "hv_assert"),
        ("`(hv_uint32_t)` cast", "hv_uint32_t"),
        ("msg_getFloat(m, 0)", "msg_getFloat"),
        ("(cVar_init_s, HV_MSG_HASH)", "cVar_init_s"),
        ("HV_MSG_HASH", "HV_MSG_HASH"),
        (
            "hvcc's `hv_sendMessageToReceiver`",
            "hv_sendMessageToReceiver",
        ),
    ] {
        assert!(
            refs(text).contains(&want.to_string()),
            "{:?} should find {:?}: {:?}",
            text,
            want,
            refs(text)
        );
    }
    for text in [
        "an `@hv_param` receive",
        "`s __hv_<x>out @hv_param`",
        "a `__hv_bang~` box",
        "-fcompat=hvcc",
        "Pd's src/g_radio.c",
        "pdlang.h and pdlang_host_load",
        "a block size other than 64, 32-bit, 2^32",
        "ABS1 x5 cos 1D3x",
        "the steps 3",
        "`sel` (object 43)",
        "a subnode 3",
        "the node (a box)",
        "a .rs suffix",
    ] {
        assert!(
            refs(text).is_empty(),
            "{:?} is not a reference: {:?}",
            text,
            refs(text)
        );
    }
}

#[test]
fn the_scan_folds_continuations_and_skips_comments_and_test_modules() {
    let src = "// cycle 1 in a comment\nconst A: &str = \"x (cycle \\\n     53) y\";\n/* B2 */\n\
               #[cfg(test)]\nmod tests {\n    const T: &str = \"B3\";\n}\nconst C: char = '\"';\nconst D: &str = r#\"B4\"#;\n\
               #[path = \"a_tests.rs\"]\nmod a;\ninclude!(\"b.rs\");\n";
    let lits = literals(src);
    let texts: Vec<String> = lits
        .iter()
        .map(|l| l.iter().map(|x| x.0).collect())
        .collect();
    assert_eq!(texts, vec!["x (cycle 53) y".to_string(), "B4".to_string()]);
    let c: Vec<char> = texts[0].chars().collect();
    let r = references(&c);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1, "cycle 53");
    // The reference starts on line 2, its number on line 3.
    assert_eq!(lits[0][r[0].0].1, 2);
    assert_eq!(lits[1][0].1, 10);
}
