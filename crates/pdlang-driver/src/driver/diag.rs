//! The driver's diagnostics: clang's form, no stage names, each message and each note on one line.
//!
//! ```text
//! c02_typo.pd:2:14: error: unknown object class 'oscc~'
//! #X obj 30 30 oscc~ 440;
//!              ^
//! c02_typo.pd:2:14: note: did you mean 'osc~'?
//! ```
//!
//! A message is printed in one piece and every note is a fact of its own, so a tool reading standard error
//! (a gate, a script, an editor) gets the whole message on its line. Only when standard error is a terminal
//! is a line longer than the terminal's width wrapped, at a space, its rest on lines indented under the
//! message's start ([`set_wrap_width`]). With
//! `-fdiagnostics-format=json` the same diagnostics are one JSON array on one line of standard
//! error. The lowering's own messages (`lower` / `control`) are rewritten here: the stage prefix is
//! dropped and every node a message names is a box of the user's files ([`user_nodes`], [`user_objects`]):
//! `object M`, `M` the box's ordinal in its canvas, with that canvas when it is not the diagnostic's; a library
//! expansion's node is the box it expands; a node with no box is `a box the compiler adds`. A
//! position is attached where the message names a box or a connection of the root canvas
//! unambiguously. In a patch with sub-patches or abstractions a message naming a box is placed at the box
//! the loader found for its node, in the file holding it (an abstraction's own file), with notes giving
//! its canvas position, sub-patch path and abstraction instances (docs/CLI.md, "Positions"). A refusal of both
//! the static route and the run-time queue is the queue's cause, at the box it names, with the box that put the
//! patch on the queue in a note ([`from_lowering_queue`]).

use pdlang_front::diag::{Code, Diag, Severity, ARG_NOT_A_NUMBER};
use pdlang_front::expr::Loc;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::pdtree::{PdFile, Place};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The width diagnostic lines are wrapped at; 0: never wrapped (standard error is not a terminal).
static WRAP_WIDTH: AtomicUsize = AtomicUsize::new(0);
/// The narrowest width a wrapped line keeps for its text, however narrow the terminal.
const MIN_ROOM: usize = 20;
/// How much of a source line is echoed under a diagnostic.
const MAX_ECHO: usize = 120;

/// A note under a diagnostic, optionally at a position of its own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Note {
    pub(crate) pos: Option<(u32, u32)>,
    pub(crate) message: String,
}

/// One diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Diagnostic {
    pub(crate) file: String,
    /// 1-based line and column.
    pub(crate) pos: Option<(u32, u32)>,
    pub(crate) message: String,
    pub(crate) notes: Vec<Note>,
    /// The source line at `pos`, echoed with a caret.
    pub(crate) source_line: Option<String>,
    /// A stable machine name (`unknown-class`, `unterminated-record`, ...; a warning's name): an error prints it at
    /// the end of its message, ` [<code>]` ([`render_text`]; the codes: [`super::codes`], docs/DIAGNOSTICS.md).
    pub(crate) code: &'static str,
    /// `error` or `warning`.
    pub(crate) severity: &'static str,
    /// The warning option shown after the message, clang's `[-W<name>]` (`[-Werror,-W<name>]` for a warning
    /// turned into an error); `None` for an error.
    pub(crate) flag: Option<String>,
    /// The `help:` lines under the notes (`help: this patch builds with -fcompat=hvcc`); in JSON a `help` array,
    /// present only when there is one.
    pub(crate) help: Vec<String>,
    /// The node of the loaded patch the diagnostic is placed at (a lowering refusal's box); not printed.
    pub(crate) node: Option<usize>,
    /// For the run-time queue's cause of a static refusal ([`from_lowering_queue`]): the node of the static
    /// refusal's box, which a note names; not printed.
    pub(crate) trigger: Option<usize>,
    /// The box the diagnostic is placed at, as data: JSON's `box` object ([`render_json`]); the text form says the
    /// same in its notes.
    pub(crate) place: Option<BoxPlace>,
}

/// The box a diagnostic is placed at: its ordinal in its canvas, class, text as written, canvas position, the
/// sub-patch boxes from its file's root canvas down to its canvas, and the abstraction instances it is inside, from
/// the root file down.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoxPlace {
    pub(crate) object: usize,
    /// The class as the lowering sees it (`$` resolved); a message or atom box's record selector (`msg`,
    /// `floatatom`, ...).
    pub(crate) class: String,
    pub(crate) text: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) canvas: Vec<String>,
    pub(crate) instances: Vec<InstancePlace>,
}

/// An abstraction instance box a [`BoxPlace`] is inside: its file, the line and column of its class atom, its text
/// and its sub-patch path in that file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InstancePlace {
    pub(crate) file: String,
    pub(crate) line: u32,
    pub(crate) col: u32,
    pub(crate) text: String,
    pub(crate) canvas: Vec<String>,
}

impl BoxPlace {
    /// The box the loader found for a node.
    pub(crate) fn of(p: &Place) -> BoxPlace {
        BoxPlace {
            object: p.ordinal,
            class: p.class.clone(),
            text: p.text.clone(),
            x: p.x,
            y: p.y,
            canvas: p.canvas_path.clone(),
            instances: p
                .instances
                .iter()
                .map(|i| InstancePlace {
                    file: i.file.clone(),
                    line: i.line,
                    col: i.col,
                    text: i.text.clone(),
                    canvas: file_canvas_path_at(&i.file, i.line),
                })
                .collect(),
        }
    }

    /// Box `it` of canvas `canvas` of the root file `tree`, of class `class`.
    pub(crate) fn of_item(
        tree: &PdFile,
        canvas: usize,
        it: &pdlang_front::pdtree::Item,
        class: &str,
    ) -> BoxPlace {
        let text: Vec<&str> = tree
            .records
            .get(it.rec)
            .map(|r| r.atoms.iter().skip(4).map(|t| t.text.as_str()).collect())
            .unwrap_or_default();
        BoxPlace {
            object: it.ordinal,
            class: class.to_string(),
            text: text.join(" "),
            x: it.x.unwrap_or(0.0),
            y: it.y.unwrap_or(0.0),
            canvas: canvas_path_of(tree, canvas),
            instances: Vec::new(),
        }
    }

    /// Box `ordinal` of canvas `canvas` of the root file `tree`, of class `class`, when there is one.
    pub(crate) fn in_tree(
        tree: &PdFile,
        canvas: usize,
        ordinal: usize,
        class: &str,
    ) -> Option<BoxPlace> {
        tree.canvases
            .get(canvas)?
            .items
            .iter()
            .find(|it| it.ordinal == ordinal)
            .map(|it| BoxPlace::of_item(tree, canvas, it, class))
    }
}

impl Diagnostic {
    pub(crate) fn error(file: &str, code: &'static str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            file: file.to_string(),
            pos: None,
            message: message.into(),
            notes: Vec::new(),
            source_line: None,
            code,
            severity: "error",
            flag: None,
            help: Vec::new(),
            node: None,
            trigger: None,
            place: None,
        }
    }

    pub(crate) fn at(mut self, tree: &PdFile, line: u32, col: u32) -> Diagnostic {
        self.pos = Some((line, col));
        self.source_line = tree.source_line(line).map(|s| s.to_string());
        self
    }

    pub(crate) fn note(mut self, message: impl Into<String>) -> Diagnostic {
        self.notes.push(Note {
            pos: None,
            message: message.into(),
        });
        self
    }
}

/// Wrap the diagnostics [`render_text`] and [`render_plain`] print at `width` columns (`None`: never).
/// The driver sets it once, from the terminal standard error is ([`terminal_width`]).
pub(crate) fn set_wrap_width(width: Option<usize>) {
    WRAP_WIDTH.store(width.unwrap_or(0), Ordering::Relaxed);
}

fn wrap_width() -> Option<usize> {
    Some(WRAP_WIDTH.load(Ordering::Relaxed)).filter(|&w| w > 0)
}

/// The width to wrap at when standard error is a terminal: `COLUMNS` when it holds a number, else 80;
/// `None` when standard error is not a terminal (a pipe, a file: every gate and test).
pub(crate) fn terminal_width(is_terminal: bool, columns: Option<&str>) -> Option<usize> {
    if !is_terminal {
        return None;
    }
    Some(
        columns
            .and_then(|c| c.trim().parse::<usize>().ok())
            .filter(|&c| c > 0)
            .unwrap_or(80),
    )
}

/// Split `text` into chunks, the first of at most `first` bytes and the others of at most `max`, at
/// spaces where there is one (a UTF-8 boundary otherwise).
fn chunks(text: &str, first: usize, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim_end();
    loop {
        let max = if out.is_empty() { first } else { max };
        if rest.len() <= max {
            break;
        }
        let mut cut = max;
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        let at = rest[..cut]
            .rfind(' ')
            .filter(|&i| i > cut / 2)
            .unwrap_or(cut);
        out.push(rest[..at].trim_end().to_string());
        rest = rest[at..].trim_start();
    }
    out.push(rest.to_string());
    out
}

fn prefix(file: &str, pos: Option<(u32, u32)>, word: &str) -> String {
    match pos {
        Some((l, c)) => format!("{}:{}:{}: {}: ", file, l, c, word),
        // A diagnostic of no file (clang's `fatal error: too many errors emitted ...`): the word alone.
        None if file.is_empty() => format!("{}: ", word),
        None => format!("{}: {}: ", file, word),
    }
}

/// A line of `text` for the screen: tabs as spaces, cut at [`MAX_ECHO`].
fn echo(text: &str) -> String {
    let t: String = text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    if t.len() <= MAX_ECHO {
        return t;
    }
    let mut cut = MAX_ECHO;
    while !t.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{} ...", &t[..cut])
}

/// `head` and `text` as one line, or, with a `width` the line is longer than, wrapped at spaces: the
/// first line `head` and the start of `text`, the rest of `text` on lines indented to where it began
/// (four spaces when `head` takes more than half the width), each at most `width` bytes where a space
/// allows it.
fn fit(head: &str, text: &str, width: Option<usize>) -> Vec<String> {
    let w = match width {
        Some(w) if head.len() + text.len() > w => w,
        _ => return vec![format!("{}{}", head, text)],
    };
    let indent = if head.len() <= w / 2 { head.len() } else { 4 };
    let first = w.saturating_sub(head.len()).max(MIN_ROOM);
    let rest = w.saturating_sub(indent).max(MIN_ROOM);
    let pad = " ".repeat(indent);
    chunks(text, first, rest)
        .into_iter()
        .enumerate()
        .map(|(i, c)| format!("{}{}", if i == 0 { head } else { &pad }, c))
        .collect()
}

/// The diagnostic as clang prints it: the message on one line, then the echoed source line and caret,
/// then one line per note; wrapped only at the width [`set_wrap_width`] set.
pub(crate) fn render_text(d: &Diagnostic) -> Vec<String> {
    render_text_at(d, wrap_width())
}

/// [`render_text`] wrapped at `width` (`None`: every message and note on one line).
pub(crate) fn render_text_at(d: &Diagnostic, width: Option<usize>) -> Vec<String> {
    let head = prefix(&d.file, d.pos, d.severity);
    // The flag ends the message: a warning's ` [-W<name>]`, else an error's code (` [<code>]`,
    // docs/DIAGNOSTICS.md).
    let flag = match (&d.flag, d.severity) {
        (Some(f), _) => format!(" [{}]", f),
        (None, "error") if !d.code.is_empty() => format!(" [{}]", d.code),
        _ => String::new(),
    };
    let mut lines = fit(&head, &format!("{}{}", d.message, flag), width);
    if let (Some(src), Some((_, col))) = (&d.source_line, d.pos) {
        let e = echo(src);
        lines.push(e.clone());
        if (col as usize) <= e.len() {
            lines.push(format!("{}^", " ".repeat(col as usize - 1)));
        }
    }
    for n in &d.notes {
        let nh = prefix(&d.file, n.pos.or(d.pos), "note");
        lines.extend(fit(&nh, &n.message, width));
    }
    for h in &d.help {
        lines.extend(fit(&prefix(&d.file, d.pos, "help"), h, width));
    }
    lines
}

/// The severity word of the diagnostic that stops a compile at `-ferror-limit=` (clang's).
pub(crate) const FATAL: &str = "fatal error";

/// clang's diagnostic at the error limit: `fatal error: too many errors emitted, stopping now [-ferror-limit=]`, of
/// no file.
pub(crate) fn too_many_errors() -> Diagnostic {
    let mut d = Diagnostic::error("", "error-limit", "too many errors emitted, stopping now");
    d.severity = FATAL;
    d.flag = Some("-ferror-limit=".to_string());
    d
}

/// clang's count after the diagnostics of a compile, text output only: `<k> warning(s) and <m> error(s) generated.`
/// (`1 warning generated.`, `2 errors generated.`, `1 warning and 1 error generated.`), then, when there are warnings,
/// `note: <n> -W<name>, ...` per warning name, the most frequent first (ties in the order first raised). The fatal
/// error of the limit is not counted (clang's). Nothing when there is no warning or error.
pub(crate) fn summary(counts: &[(&str, &str)]) -> Vec<String> {
    let warnings: Vec<&str> = counts
        .iter()
        .filter(|(sev, _)| *sev == "warning")
        .map(|(_, name)| *name)
        .collect();
    let errors = counts.iter().filter(|(sev, _)| *sev == "error").count();
    let n = |k: usize, word: &str| format!("{} {}{}", k, word, if k == 1 { "" } else { "s" });
    let head = match (warnings.len(), errors) {
        (0, 0) => return Vec::new(),
        (w, 0) => n(w, "warning"),
        (0, e) => n(e, "error"),
        (w, e) => format!("{} and {}", n(w, "warning"), n(e, "error")),
    };
    let mut lines = vec![format!("{} generated.", head)];
    if !warnings.is_empty() {
        let mut by: Vec<(&str, usize)> = Vec::new();
        for w in &warnings {
            match by.iter_mut().find(|(name, _)| name == w) {
                Some(e) => e.1 += 1,
                None => by.push((w, 1)),
            }
        }
        // A stable sort keeps the first-raised order among equal counts.
        by.sort_by_key(|&(_, k)| std::cmp::Reverse(k));
        let each: Vec<String> = by.iter().map(|(w, k)| format!("{} -W{}", k, w)).collect();
        lines.push(format!("note: {}", each.join(", ")));
    }
    lines
}

/// A command-line level message (`pdlang: error: ...`, `pdlang: note: ...`): `pdlang: <word>: <message>`,
/// one line; wrapped only at the width [`set_wrap_width`] set.
pub(crate) fn render_plain(word: &str, message: &str) -> Vec<String> {
    render_plain_at(word, message, wrap_width())
}

/// [`render_plain`] wrapped at `width` (`None`: one line).
pub(crate) fn render_plain_at(word: &str, message: &str, width: Option<usize>) -> Vec<String> {
    fit(&format!("pdlang: {}: ", word), message.trim_end(), width)
}

/// JSON string escaping (RFC 8259).
fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `-fdiagnostics-format=json`: one line, a JSON array with one object per diagnostic; a diagnostic placed at a box
/// has it as a `box` object ([`Diagnostic::place`], docs/CLI.md "Diagnostics").
pub(crate) fn render_json(ds: &[Diagnostic]) -> String {
    let objs: Vec<String> = ds
        .iter()
        .map(|d| {
            let (line, col) = match d.pos {
                Some((l, c)) => (l.to_string(), c.to_string()),
                None => ("null".to_string(), "null".to_string()),
            };
            let notes: Vec<String> = d.notes.iter().map(|n| json_str(&n.message)).collect();
            // `help`: only on a diagnostic that has a help line.
            let help = if d.help.is_empty() {
                String::new()
            } else {
                let h: Vec<String> = d.help.iter().map(|h| json_str(h)).collect();
                format!(",\"help\":[{}]", h.join(","))
            };
            // `box`: only on a diagnostic placed at a box.
            let place = d
                .place
                .as_ref()
                .map(|b| format!(",\"box\":{}", json_box(b)))
                .unwrap_or_default();
            format!(
                "{{\"file\":{},\"line\":{},\"column\":{},\"severity\":{},\"code\":{},\"message\":{},\"notes\":[{}]{}{}}}",
                if d.file.is_empty() {
                    "null".to_string()
                } else {
                    json_str(&d.file)
                },
                line,
                col,
                json_str(if d.severity == FATAL {
                    "fatal"
                } else {
                    d.severity
                }),
                json_str(d.code),
                json_str(&d.message),
                notes.join(","),
                place,
                help
            )
        })
        .collect();
    format!("[{}]", objs.join(","))
}

/// A JSON array of strings.
fn json_strs(v: &[String]) -> String {
    let s: Vec<String> = v.iter().map(|s| json_str(s)).collect();
    format!("[{}]", s.join(","))
}

/// The `box` object of a diagnostic placed at box `b`.
fn json_box(b: &BoxPlace) -> String {
    let instances: Vec<String> = b
        .instances
        .iter()
        .map(|i| {
            format!(
                "{{\"file\":{},\"line\":{},\"column\":{},\"text\":{},\"canvas\":{}}}",
                json_str(&i.file),
                i.line,
                i.col,
                json_str(&i.text),
                json_strs(&i.canvas)
            )
        })
        .collect();
    format!(
        "{{\"object\":{},\"class\":{},\"text\":{},\"x\":{},\"y\":{},\"canvas\":{},\"instances\":[{}]}}",
        b.object,
        json_str(&b.class),
        json_str(&b.text),
        b.x,
        b.y,
        json_strs(&b.canvas),
        instances.join(",")
    )
}

/// What the driver learnt about the file while it loaded it (to place a lowering message).
pub(crate) struct Where<'a> {
    pub(crate) file: &'a str,
    pub(crate) tree: &'a PdFile,
    /// Root-canvas ordinals are the lowering's node numbers (no sub-patch box, no abstraction, no node of a record
    /// the reading does not read).
    pub(crate) flat: bool,
    /// The box of each node of the loaded patch, in whichever file and canvas it is ([`LoadInfo::places`]).
    ///
    /// [`LoadInfo::places`]: pdlang_front::pdtree::LoadInfo::places
    pub(crate) places: &'a BTreeMap<NodeId, Place>,
}

/// `node N` -> `object M` for every node number with a place in the canvas of node `at` (the box the diagnostic is
/// placed at: one flattened canvas, `SUB_BASE` numbers each), `M` its box's ordinal there; any other `node N` (a
/// box of another canvas, which `object M` would not say) is left as it is.
fn objects_for_places(msg: &str, places: &BTreeMap<NodeId, Place>, at: usize) -> String {
    let sub = pdlang_front::pdparse::SUB_BASE;
    let mut out = String::new();
    let mut rest = msg;
    while let Some(i) = rest.find("node ") {
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        let after = &tail[5..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        match digits
            .parse::<usize>()
            .ok()
            .filter(|n| n / sub == at / sub)
            .and_then(|n| places.get(&NodeId::from_untyped(n)))
        {
            Some(p) => {
                out.push_str(&format!("object {}", p.ordinal));
                rest = &after[digits.len()..];
            }
            None => {
                out.push_str("node ");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `d` at the class atom of box `p`, in the box's own file (its line echoed), with the box as its place.
fn at_place(mut d: Diagnostic, w: &Where, p: &Place) -> Diagnostic {
    d.place = Some(BoxPlace::of(p));
    d.file = p.file.clone();
    d.pos = Some((p.line, p.col));
    d.source_line = if p.file == w.file {
        w.tree.source_line(p.line).map(str::to_string)
    } else {
        p.source_line.clone()
    };
    d
}

/// ` in the sub-patch [pd a] / [pd b]` for a box of a sub-patch, nothing for a box of a file's root canvas.
fn in_canvas(p: &Place) -> String {
    in_path(&p.canvas_path)
}

/// The sub-patch boxes from the root canvas of `tree` down to the canvas holding the record that starts on `line`
/// (`pd fft-analysis`, `pd read-windows`), as [`Place::canvas_path`] gives them for a box; empty for a record of the
/// root canvas or when no record starts on `line`.
pub(crate) fn canvas_path_at(tree: &PdFile, line: u32) -> Vec<String> {
    tree.records
        .iter()
        .find(|r| r.start.line == line)
        .and_then(|r| r.canvas)
        .map(|c| canvas_path_of(tree, c))
        .unwrap_or_default()
}

/// The sub-patch boxes from the root canvas of `tree` down to its canvas `c`; empty for the root canvas.
pub(crate) fn canvas_path_of(tree: &PdFile, mut c: usize) -> Vec<String> {
    let mut path = Vec::new();
    while let Some(parent) = tree.canvases.get(c).and_then(|k| k.parent) {
        let words: Vec<&str> = tree.canvases[c]
            .restore
            .and_then(|ri| tree.records.get(ri))
            .map(|r| r.atoms.iter().skip(4).map(|t| t.text.as_str()).collect())
            .unwrap_or_default();
        path.push(words.join(" "));
        c = parent;
    }
    path.reverse();
    path
}

/// Line `line` of `file`, read from disk.
pub(crate) fn file_source_line(file: &str, line: u32) -> Option<String> {
    std::fs::read_to_string(file).ok().and_then(|s| {
        s.split('\n')
            .nth((line as usize).saturating_sub(1))
            .map(|l| l.trim_end_matches('\r').to_string())
    })
}

/// [`canvas_path_at`] of `file`, read from disk; empty when it cannot be read.
fn file_canvas_path_at(file: &str, line: u32) -> Vec<String> {
    std::fs::read_to_string(file)
        .map(|text| canvas_path_at(&PdFile::parse(file, &text), line))
        .unwrap_or_default()
}

/// ` in the sub-patch [pd a] / [pd b]` for the sub-patch path `path`, nothing for an empty one.
pub(crate) fn in_path(path: &[String]) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path: Vec<String> = path.iter().map(|c| format!("[{}]", c)).collect();
    format!(" in the sub-patch {}", path.join(" / "))
}

/// The note `in the sub-patch [pd a] / [pd b]` for a record of `file` (the root file, `tree`, or another read from
/// disk) starting on `line` that is not in its file's root canvas; `None` for one that is.
pub(crate) fn record_canvas_note(
    file: &str,
    root: &str,
    tree: &PdFile,
    line: u32,
) -> Option<String> {
    let path = if file == root {
        canvas_path_at(tree, line)
    } else {
        file_canvas_path_at(file, line)
    };
    (!path.is_empty()).then(|| in_path(&path).trim_start().to_string())
}

/// The abstraction instances a box is inside, from the root file down: `in the abstraction instance [a] at
/// main.pd:3:14`, an instance box of a sub-patch with its sub-patch path (`[b] at a.pd:5:14 in the sub-patch
/// [pd deep]`), read from the instance box's file (`None` for a box of the root file).
fn instance_note(p: &Place) -> Option<String> {
    if p.instances.is_empty() {
        return None;
    }
    let chain: Vec<String> = p
        .instances
        .iter()
        .map(|i| {
            format!(
                "[{}] at {}:{}:{}{}",
                i.text,
                i.file,
                i.line,
                i.col,
                in_path(&file_canvas_path_at(&i.file, i.line))
            )
        })
        .collect();
    Some(format!(
        "in the abstraction instance{} {}",
        if chain.len() > 1 { "s" } else { "" },
        chain.join(" / ")
    ))
}

/// The notes under a diagnostic on box `p`: the box text, its canvas position and sub-patch path, then the
/// abstraction instances it is inside. An atom box (`floatatom`, `symbolatom`, `listbox`) is named by its record
/// (its atoms are its width, limits and send / receive names, not a box text); any other record the reading does not
/// read ([`Place::unread`]: an `#X scalar`, `#X xlabel`, ...) by its selector, with no canvas position.
fn box_notes(mut d: Diagnostic, p: &Place) -> Diagnostic {
    let what = if ATOM_BOXES.contains(&p.class.as_str()) {
        format!("a `{}` box", p.class)
    } else {
        format!("[{}]", p.text)
    };
    d = d.note(if p.unread && !ATOM_BOXES.contains(&p.class.as_str()) {
        format!(
            "object {} is an `#X {}` record{}",
            p.ordinal,
            p.class,
            in_canvas(p)
        )
    } else {
        format!(
            "object {} is {} at canvas position ({}, {}){}",
            p.ordinal,
            what,
            p.x,
            p.y,
            in_canvas(p)
        )
    });
    if let Some(n) = instance_note(p) {
        d = d.note(n);
    }
    d
}

/// A `node N` the lowering's text names: `` `C` (node N) `` or `C (node N)` (`class` the word or backticked words
/// before the parenthesis, `ticks` whether they are backticked), or a bare `node N` (`class` `None`). `start..end`
/// is the whole reference in the text.
struct NodeRef {
    start: usize,
    end: usize,
    class: Option<(String, bool)>,
    node: usize,
}

/// Every `node N` reference in `text`, in order.
fn node_refs(text: &str) -> Vec<NodeRef> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("node ").map(|i| i + from) {
        let after = i + 5;
        from = after;
        let digits = text[after..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(text.len(), |k| k + after);
        let Ok(node) = text[after..digits].parse::<usize>() else {
            continue;
        };
        // A word that ends in `node` (`subnode 3`) is not a reference.
        if text[..i]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let paren = text[..i].ends_with('(') && text[digits..].starts_with(')');
        let class = paren
            .then(|| {
                let head = text[..i - 1].strip_suffix(' ')?;
                if let Some(h) = head.strip_suffix('`') {
                    let s = h.rfind('`')?;
                    Some((s, h[s + 1..].to_string(), true))
                } else {
                    let s = head.rfind(char::is_whitespace).map_or(0, |k| k + 1);
                    let w = &head[s..];
                    (!w.is_empty()).then(|| (s, w.to_string(), false))
                }
            })
            .flatten();
        match class {
            Some((s, c, ticks)) => out.push(NodeRef {
                start: s,
                end: digits + 1,
                class: Some((c, ticks)),
                node,
            }),
            None => out.push(NodeRef {
                start: i,
                end: digits,
                class: None,
                node,
            }),
        }
    }
    out
}

/// `` `C` (node N) `` (`C (node N)` without the backticks).
fn class_ref(class: &str, ticks: bool, node: usize) -> String {
    if ticks {
        format!("`{}` (node {})", class, node)
    } else {
        format!("{} (node {})", class, node)
    }
}

/// The `(inside `X`, node M)` notes in `text` the run-time queue adds to a refusal of a node of a library expansion:
/// each note's span, `X` (the user's box the expansion replaced) and `M`.
fn inside_notes(text: &str) -> Vec<(usize, usize, String, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find(" (inside `").map(|i| i + from) {
        from = i + 1;
        let a = i + " (inside `".len();
        let Some(b) = text[a..].find("`, node ").map(|k| k + a) else {
            continue;
        };
        let c = b + "`, node ".len();
        let Some(d) = text[c..].find(')').map(|k| k + c) else {
            continue;
        };
        if let Ok(m) = text[c..d].parse::<usize>() {
            out.push((i, d + 1, text[a..b].to_string(), m));
        }
    }
    out
}

/// Whether the class `c` a box is named with (backticked in its text: `ticks`) is not the class of its place `p`
/// (with or without its arguments, `` `*~ 0` ``): a library expansion's node that took the user box's number. A
/// word without backticks before `(node N)` may be any word (`writes it (node 8)`), never taken for a class.
fn other_class(c: &str, ticks: bool, p: &Place) -> bool {
    ticks && p.class != c && !c.starts_with(&format!("{} ", p.class))
}

/// What a segment's leading box is made the user's by ([`user_segment`]): the box the text is about (`head`: its
/// node and class) and, with that box a node of a library expansion, the user's box the expansion replaced
/// (`inside`: node and class), and the message box of each box of the text the lowering made of a `;` part
/// (`parts`: the refusal's and its joined causes' [`Diag::send_parts`], whatever segment names the box). A refusal's
/// are its fields ([`Lead::of`]), a warning's first segment's its own ([`Lead::of_warning`]) and no `parts`, a
/// later segment's those of the refusal the warning quotes ([`quoted_lead`]).
#[derive(Clone, Default)]
struct Lead {
    head: Option<(usize, String)>,
    inside: Option<(usize, String)>,
    parts: Vec<(usize, usize)>,
}

impl Lead {
    fn of(d: &Diag) -> Lead {
        Lead {
            head: d
                .node
                .map(|n| n.untyped())
                .zip(d.class.as_deref().map(String::from)),
            inside: d.inside().map(|(m, x)| (m.untyped(), x.to_string())),
            parts: Vec::new(),
        }
    }

    /// A warning's: its box (`node`, `class`) and the user's box the expansion that box is a node of replaced
    /// (`inside`), where its site set them.
    fn of_warning(w: &pdlang_control::control::Warning) -> Lead {
        Lead {
            head: w
                .node
                .map(|n| n.untyped())
                .zip(w.class.as_deref().map(String::from)),
            inside: w
                .inside
                .as_ref()
                .map(|(m, x)| ((*m).untyped(), x.to_string())),
            parts: Vec::new(),
        }
    }

    /// The placed message box whose `;` part the lowering made box `n` of.
    fn part_box(&self, n: usize, w: &Where) -> Option<usize> {
        self.parts
            .iter()
            .find(|&&(k, _)| k == n)
            .map(|&(_, m)| m)
            .filter(|m| {
                w.places
                    .get(&NodeId::from_untyped(*m))
                    .is_some_and(|p| p.class == "msg")
            })
    }
}

/// The [`Diag::send_parts`] of `d` and of each cause it joins.
fn send_parts_all(d: &Diag) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = d
        .send_parts()
        .iter()
        .map(|&(n, m)| (n.untyped(), m.untyped()))
        .collect();
    if let Some(c) = d.cause.as_deref() {
        out.extend(send_parts_all(c));
    }
    out
}

/// One lowering text from its start or from a `control: ` stage prefix to the next: its leading reference (the box
/// the text is about, `lead.head`) made a box of the user's files when it is a node the lowering inserted or a node
/// of a library expansion (no place, or a place of another class than `lead`'s): the user's box the expansion
/// replaced (`lead.inside`, its `(inside ...)` note dropped from the text), the message box whose `;` part the
/// lowering made it of (`lead.parts`), else the placed box of that node under its own class. A later reference keeps
/// its words (a backticked name there may be a send's name, `` `a` (node 1) ``), but for an unplaced `` `s` ``, a
/// send made of a `;` part: its message box (`lead.parts`). With the text, the node and class its leading
/// reference was made, when it was rewritten.
fn user_segment(seg: &str, w: &Where, lead: &Lead) -> (String, Option<(usize, String)>) {
    let mut text = seg.to_string();
    let mut head = None;
    let h = node_refs(&text).into_iter().next().filter(|r| r.start == 0);
    if let (Some(h), Some((n, c))) = (h, &lead.head) {
        if let Some((_, ticks)) = h.class.as_ref().filter(|_| h.node == *n) {
            let placed = w.places.get(&NodeId::from_untyped(*n));
            if placed.is_none_or(|p| other_class(c, *ticks, p)) {
                if let Some((m, x)) = lead
                    .inside
                    .as_ref()
                    .filter(|(m, _)| w.places.contains_key(&NodeId::from_untyped(*m)))
                {
                    // The box the expansion replaced: the note is the reference.
                    let note = format!(" (inside `{}`, node {})", x, m);
                    text = format!(
                        "{}{}",
                        class_ref(x, *ticks, *m),
                        text[h.end..].replace(&note, "")
                    );
                    head = Some((*m, x.clone()));
                } else if placed.is_none() {
                    // A box the lowering made of a message box's `;` part: that message box.
                    if let Some(m) = lead.part_box(*n, w) {
                        text = format!("{}{}", class_ref("msg", *ticks, m), &text[h.end..]);
                        head = Some((m, "msg".to_string()));
                    }
                } else if let Some(p) = placed {
                    // A library expansion's node that took the user box's number: the box's own class.
                    text = format!("{}{}", class_ref(&p.class, *ticks, h.node), &text[h.end..]);
                    head = Some((h.node, p.class.clone()));
                }
            }
        }
    }
    // A later `` `s` `` with no box, a send made of a message box's `;` part (a user's `s` box is placed).
    for r in node_refs(&text).into_iter().filter(|r| r.start > 0).rev() {
        let sent = matches!(&r.class, Some((c, true)) if c == "s")
            && !w.places.contains_key(&NodeId::from_untyped(r.node));
        if let Some(m) = sent.then(|| lead.part_box(r.node, w)).flatten() {
            text.replace_range(r.start..r.end, &class_ref("msg", true, m));
        }
    }
    (text, head)
}

/// The refusal `d` and each cause it joins, in order, each with the offset in `d`'s text where its own text starts:
/// a joined cause's text ends the text it is joined to ([`Diag::joined`]). A cause whose text no longer ends it (a
/// later rewrite of the joined text) and the causes it joins are not listed.
fn portions(d: &Diag) -> Vec<(usize, &Diag)> {
    let mut out = vec![(0, d)];
    let (mut at, mut cur) = (0, d);
    while let Some(c) = cur.cause.as_deref() {
        let t = c.to_string();
        match cur.text().strip_suffix(t.as_str()) {
            Some(before) => at += before.len(),
            None => break,
        }
        out.push((at, c));
        cur = c;
    }
    out
}

/// The [`Lead`] of the segment of `text` starting at offset `at`: for the refusal `d`'s text, the fields of the
/// refusal or joined cause whose own text starts with that segment (after its `control: ` stage prefix), else none,
/// with every `parts` of `d`; none with no `d`.
fn segment_lead(text: &str, at: usize, d: Option<&Diag>) -> Lead {
    let Some(d) = d else {
        return Lead::default();
    };
    let lead = portion_at(text, at, d).map(Lead::of).unwrap_or_default();
    Lead {
        parts: send_parts_all(d),
        ..lead
    }
}

/// The refusal `d` or the joined cause of it ([`portions`]) whose own text starts at offset `at` of `text`, `d`'s
/// text (after its `control: ` stage prefix).
fn portion_at<'d>(text: &str, at: usize, d: &'d Diag) -> Option<&'d Diag> {
    portions(d)
        .into_iter()
        .find(|&(p, _)| {
            let own = &text[p..];
            let pad = own.len() - own.trim_start().len();
            let stage = if own[pad..].starts_with("control: ") {
                "control: ".len()
            } else {
                0
            };
            p + pad + stage == at
        })
        .map(|(_, c)| c)
}

/// The [`Lead`] of a warning's segment past its first, at offset `at` of its text `text`, as [`segment_lead`] gives
/// a refusal's for the refusal the warning quotes ([`Warning::cause`](pdlang_control::control::Warning::cause),
/// its text ending `text`): the fields of that refusal or of a cause it joins whose own text starts there, with
/// the `parts` of each; none for a segment before the quoted text.
fn quoted_lead(text: &str, at: usize, wn: &pdlang_control::control::Warning) -> Lead {
    let Some(c) = wn.cause.as_deref() else {
        return Lead::default();
    };
    match text.len().checked_sub(c.text().len()) {
        Some(base) if at >= base && text.ends_with(c.text()) => {
            segment_lead(&text[base..], at - base, Some(c))
        }
        _ => Lead::default(),
    }
}

/// `text` with the nodes it names made boxes of the user's files ([`user_segment`], each segment of a text that
/// joins several stages' texts, `control: ` the separator), still as `node N` numbers: `text` the refusal `d`'s
/// (with no `d`, no field to read: `text` as it is).
fn user_nodes(text: &str, d: Option<&Diag>, w: &Where) -> String {
    user_nodes_head(text, d, w).0
}

/// [`user_nodes`], with the node and class the box the text is about (the leading reference of its first segment,
/// after a leading `control: `) was made, when [`user_segment`] rewrote it.
fn user_nodes_head(text: &str, d: Option<&Diag>, w: &Where) -> (String, Option<(usize, String)>) {
    user_nodes_by(text, w, |at| segment_lead(text, at, d))
}

/// A warning `wn`'s text `text` (its `control: ` stage prefix dropped) made as [`user_nodes_head`] makes a
/// refusal's: its first segment by the warning's own fields ([`Lead::of_warning`]), a later one by the fields of
/// the refusal it quotes ([`quoted_lead`]).
fn warning_nodes(
    text: &str,
    wn: &pdlang_control::control::Warning,
    w: &Where,
) -> (String, Option<(usize, String)>) {
    user_nodes_by(text, w, |at| {
        if at == 0 {
            Lead::of_warning(wn)
        } else {
            quoted_lead(text, at, wn)
        }
    })
}

/// [`user_nodes_head`] with each segment's [`Lead`] given by `lead_at` (its offset in `text`).
fn user_nodes_by(
    text: &str,
    w: &Where,
    lead_at: impl Fn(usize) -> Lead,
) -> (String, Option<(usize, String)>) {
    let lead = usize::from(text.trim_start().starts_with("control: "));
    let mut out = String::new();
    let mut head = None;
    let mut rest = text;
    for k in 0.. {
        let (seg, next) = match rest.find("control: ") {
            Some(i) => (&rest[..i], Some(&rest[i + "control: ".len()..])),
            None => (rest, None),
        };
        let at = text.len() - rest.len();
        let (s, h) = user_segment(seg, w, &lead_at(at));
        out.push_str(&s);
        if k == lead {
            head = h;
        }
        match next {
            Some(r) => {
                out.push_str("control: ");
                rest = r;
            }
            None => break,
        }
    }
    (out, head)
}

/// What the driver places a lowering refusal by, its fields: the box the refusal is about (`node`, `class`), the
/// bad connection it is about (`edge` of a `bad-connection` refusal: source, destination, inlet), the class it says
/// drives a signal inlet (`class` with no `node`), the source box of a connection it is about and names no box
/// before (`edge` of any other refusal with no `node`: `signal edge from ...`), the `expr` token it points at
/// (`expr_at`), whether the refusal its text ends with is of an argument that is not a number (`not_a_number`: the
/// refusal's own [`ARG_NOT_A_NUMBER`] `id`, or its joined cause's, whose text its text ends with), and the fields of
/// the run-time queue's cause of it (`cause`). `None` (`false`) where unset.
#[derive(Clone, Copy, Default)]
struct Fields<'a> {
    head: Option<(usize, &'a str)>,
    edge: Option<(usize, usize, usize)>,
    driven: Option<&'a str>,
    edge_src: Option<usize>,
    expr_at: Option<Loc>,
    not_a_number: bool,
    cause: CauseFields<'a>,
}

/// Whether the refusal `d`'s text ends with is of an argument that is not a number: `d`'s joined cause's (its text
/// the end of `d`'s) when it joins one, else `d`'s own ([`ARG_NOT_A_NUMBER`]).
fn ends_not_a_number(d: &Diag) -> bool {
    match d.cause.as_deref() {
        Some(c) => ends_not_a_number(c),
        None => d.is(ARG_NOT_A_NUMBER),
    }
}

/// What the driver places a run-time queue cause by: the box it is about (`node`, `class`), the user's box the
/// library expansion that box is a node of replaced (`inside`), the connection it is about (`edge`: source,
/// destination), and whether a box of an expansion is read as the user's box it replaced (`user`: the texts are
/// made boxes of the user's files, [`user_nodes`]).
#[derive(Clone, Copy, Default)]
struct CauseFields<'a> {
    head: Option<(usize, &'a str)>,
    inside: Option<(usize, &'a str)>,
    edge: Option<(usize, usize)>,
    user: bool,
}

impl<'a> CauseFields<'a> {
    fn of(c: &'a Diag) -> CauseFields<'a> {
        CauseFields {
            head: c.node.map(|n| n.untyped()).zip(c.class.as_deref()),
            inside: c.inside().map(|(m, x)| (m.untyped(), x)),
            edge: c.edge().map(|e| (e.src.untyped(), e.dst.untyped())),
            user: false,
        }
    }

    /// The box the cause is placed at, other than the trigger's box `t`: its own box when placed under its class;
    /// read as the user's box ([`CauseFields::user`]), the user's box an expansion replaced (`inside`) when that box is
    /// placed under its class, else a box of another class that took the node's number (as [`user_segment`] reads
    /// it); with no box, the source box of its connection, else its destination, the first of them placed and not
    /// `t`.
    fn place<'p>(self, t: usize, w: &Where<'p>) -> Option<(usize, &'p Place)> {
        let (n, p) = match (self.head, self.edge) {
            (Some((n, class)), _) => {
                let placed = w.places.get(&NodeId::from_untyped(n));
                match placed {
                    Some(p) if p.class == class => (n, p),
                    _ if self.user => match self.inside.and_then(|(m, x)| {
                        w.places
                            .get(&NodeId::from_untyped(m))
                            .filter(|p| p.class == x)
                            .map(|p| (m, p))
                    }) {
                        Some(b) => b,
                        None => (n, placed.filter(|p| other_class(class, true, p))?),
                    },
                    _ => return None,
                }
            }
            (None, Some((src, dst))) => {
                return [src, dst]
                    .into_iter()
                    .filter(|&n| n != t)
                    .find_map(|n| w.places.get(&NodeId::from_untyped(n)).map(|p| (n, p)));
            }
            (None, None) => return None,
        };
        (n != t).then_some((n, p))
    }
}

impl<'a> Fields<'a> {
    fn of(d: &'a Diag) -> Fields<'a> {
        let bad = d.code == Some(Code::BadConnection);
        Fields {
            head: d.node.map(|n| n.untyped()).zip(d.class.as_deref()),
            edge: d
                .edge()
                .filter(|_| bad)
                .map(|e| (e.src.untyped(), e.dst.untyped(), e.inlet.index())),
            driven: d.class.as_deref().filter(|_| d.node.is_none()),
            edge_src: d
                .edge()
                .filter(|_| !bad && d.node.is_none())
                .map(|e| e.src.untyped()),
            expr_at: d.expr_at,
            not_a_number: ends_not_a_number(d),
            cause: CauseFields::default(),
        }
    }

    /// The fields of the text [`user_nodes_head`] made: its rewritten box `user` in place of the set one, its
    /// cause's box read as the user's ([`CauseFields::user`]).
    fn user(self, user: &'a Option<(usize, String)>) -> Fields<'a> {
        Fields {
            head: self
                .head
                .and(user.as_ref().map(|(n, c)| (*n, c.as_str())))
                .or(self.head),
            cause: CauseFields {
                user: true,
                ..self.cause
            },
            ..self
        }
    }
}

/// Where box `p` is, said from a diagnostic in file `file` on the box of node `at` (`None`: a diagnostic of the root
/// file's root canvas): nothing in the same canvas; else its sub-patch path, its file when it is another, and the
/// abstraction instance it is inside when the diagnostic's box is not in it.
fn elsewhere(p: &Place, n: usize, w: &Where, file: &str, at: Option<usize>) -> String {
    let sub = pdlang_front::pdparse::SUB_BASE;
    let here = at.and_then(|a| w.places.get(&NodeId::from_untyped(a)).map(|q| (a, q)));
    let same = match here {
        Some((a, _)) => a / sub == n / sub,
        None => p.file == file && p.canvas_path.is_empty() && p.instances.is_empty(),
    };
    if same {
        return String::new();
    }
    let mut s = in_canvas(p);
    if p.file != file {
        s.push_str(if s.is_empty() { " in " } else { " of " });
        s.push_str(&p.file);
    } else if s.is_empty() {
        s.push_str(" in the root canvas");
    }
    let other_instance = here.is_none_or(|(_, q)| q.instances != p.instances);
    if let (true, Some(i)) = (other_instance, p.instances.last()) {
        s.push_str(&format!(
            " of the instance [{}] at {}:{}:{}",
            i.text, i.file, i.line, i.col
        ));
    }
    s
}

/// `text` with every `node N` read as the user's box: `object M` (`M` the box's ordinal in its canvas, with
/// [`elsewhere`]'s words for a box of another canvas than the diagnostic's), the class a message or atom box's node
/// is named by kept. A node with no box (one the lowering adds with no user box it is made from) becomes `a box the
/// compiler adds`, a library expansion's class (`@hv ...`) dropped.
fn user_objects(text: &str, w: &Where, file: &str, at: Option<usize>) -> String {
    let mut out = String::new();
    let mut last = 0;
    for r in node_refs(text) {
        out.push_str(&text[last..r.start]);
        last = r.end;
        // A root canvas node number is its box's ordinal, also for a box with no place (a sub-patch's box).
        let sub = pdlang_front::pdparse::SUB_BASE;
        let obj = match w.places.get(&NodeId::from_untyped(r.node)) {
            Some(p) => Some(format!(
                "object {}{}",
                p.ordinal,
                elsewhere(p, r.node, w, file, at)
            )),
            // A connection's end that names no box: the number its `#X connect` record wrote.
            None if r.node < sub
                && (text[..r.start].ends_with("edge src ")
                    || text[..r.start].ends_with("edge dst ")) =>
            {
                Some(format!("object {}", r.node))
            }
            None => ((w.flat || r.node < sub) && w.tree.root_item(r.node).is_some()).then(|| {
                let away = !w.flat && at.is_some_and(|a| a >= sub);
                format!(
                    "object {}{}",
                    r.node,
                    if away { " in the root canvas" } else { "" }
                )
            }),
        };
        match (&r.class, obj) {
            (None, Some(o)) => out.push_str(&o),
            (Some((c, true)), Some(o)) => out.push_str(&format!("`{}` ({})", c, o)),
            (Some((c, false)), Some(o)) => out.push_str(&format!("{} ({})", c, o)),
            (Some((c, ticks)), None) if !c.starts_with("@hv ") => {
                let q = if *ticks { "`" } else { "" };
                out.push_str(&format!("{q}{c}{q} (a box the compiler adds)"));
            }
            _ => out.push_str("a box the compiler adds"),
        }
    }
    out.push_str(&text[last..]);
    out
}

/// `d`'s message and notes with every node read as the user's box ([`user_objects`]), the diagnostic on the box of
/// node `at`.
fn user_boxes(mut d: Diagnostic, w: &Where, at: Option<usize>) -> Diagnostic {
    let file = d.file.clone();
    d.message = user_objects(&d.message, w, &file, at);
    for n in &mut d.notes {
        n.message = user_objects(&n.message, w, &file, at);
    }
    d
}

/// The selectors a message or atom box's place has for its class ([`Place::class`]).
const NON_OBJECT_BOXES: [&str; 4] = ["msg", "floatatom", "symbolatom", "listbox"];
/// The atom boxes among [`NON_OBJECT_BOXES`].
const ATOM_BOXES: [&str; 3] = ["floatatom", "symbolatom", "listbox"];

/// Whether place `p` is a message or atom box, or a record the reading does not read ([`Place::unread`]): no `#X obj`.
fn non_object(p: &Place) -> bool {
    p.unread || NON_OBJECT_BOXES.contains(&p.class.as_str())
}

/// Whether the warning `name` at place `p` is placed at its record with its box note, wherever the record is: any
/// warning at an unread record, a `dropped-box` or `display-chain` warning at an atom box (the record that names it).
fn at_record(name: &str, p: &Place) -> bool {
    use pdlang_control::control::warn;
    p.unread
        || (ATOM_BOXES.contains(&p.class.as_str())
            && (name == warn::DROPPED_BOX || name == warn::DISPLAY_CHAIN))
}

/// Whether node `n` is placed at an `#X obj` box (not a message or atom box, nor an unread record).
pub(crate) fn is_object_box(w: &Where, n: usize) -> bool {
    w.places
        .get(&NodeId::from_untyped(n))
        .is_some_and(|p| !non_object(p))
}

/// The places of `#X obj` boxes only.
pub(crate) fn object_places(w: &Where) -> BTreeMap<NodeId, Place> {
    w.places
        .iter()
        .filter(|(_, p)| !non_object(p))
        .map(|(&n, p)| (n, p.clone()))
        .collect()
}

/// `d` printed as it is, with the nodes the driver acts on ([`Diagnostic::node`], [`Diagnostic::trigger`]: the box
/// neutralised before the next build, the box a help is for) those of `raw`, the same refusal read from the
/// lowering's own text against the object boxes alone, so that naming a box differently never changes what the
/// driver builds next. When `raw` is placed at no object box and `d` is placed at a message or atom box, that box
/// is the node: the refusal is of the box itself, which a build without it no longer meets.
fn acting_on(mut d: Diagnostic, raw: Diagnostic, w: &Where) -> Diagnostic {
    d.node = raw.node.or(d
        .node
        .filter(|&n| w.places.contains_key(&NodeId::from_untyped(n)) && !is_object_box(w, n)));
    d.trigger = raw.trigger;
    d
}

/// A lowering failure (`lower` / `control` message) as a diagnostic, every node it names a box of the user's files
/// (the driver's own path is [`from_lowering_queue`], which falls back to the same diagnostic).
#[cfg(test)]
pub(crate) fn from_lowering(e: &Diag, w: &Where) -> Diagnostic {
    check_fields(e);
    let msg = e.text();
    let objs = object_places(w);
    let raw = lowering_at(
        msg,
        Fields::of(e),
        &Where {
            places: &objs,
            ..*w
        },
    );
    let (user, head) = user_nodes_head(msg, Some(e), w);
    let d = lowering_at(&user, Fields::of(e).user(&head), w);
    let at = d.node;
    super::codes::assign(acting_on(user_boxes(d, w, at), raw, w), e.code)
}

/// `msg` without the `[expr-at A:O]` marker of an `expr` refusal whose `expr_at` is `set`, and the box atom and
/// offset it points at; `msg` as it is where `expr_at` is unset.
fn expr_marker(msg: &str, set: Option<Loc>) -> (String, Option<Loc>) {
    match set {
        Some(l) => (pdlang_front::expr::without_expr_at(msg, l), Some(l)),
        None => (msg.to_string(), None),
    }
}

/// [`from_lowering`] of a text whose nodes are the user's boxes ([`user_nodes`]), before [`user_boxes`]: placed
/// from `f` alone, the class an `is driven by` refusal names (`class` with no `node`), the connection of a flat
/// patch's `bad-connection` refusal (`edge`) or the box it is about (`node`, `class`); a refusal with none of them
/// is placed at no box.
fn lowering_at(msg: &str, f: Fields, w: &Where) -> Diagnostic {
    // An `expr` diagnostic carries the box atom and offset it points at.
    let (msg, expr_loc) = expr_marker(msg, f.expr_at);
    let msg = msg.trim();
    let msg = msg.strip_prefix("control: ").unwrap_or(msg);
    let first = msg.lines().next().unwrap_or(msg);
    let mut d = Diagnostic::error(w.file, "lowering", first);

    if let Some(cls) = f.driven {
        d.code = super::codes::UNSUPPORTED_CLASS;
        d.message = format!(
            "unsupported object class '{}': pdlang does not lower it yet",
            cls
        );
        if let Some(it) = w.tree.root_item_of_class(cls) {
            if let pdlang_front::pdtree::ItemKind::Obj { class: Some(t), .. } = &it.kind {
                d = d.at(w.tree, t.start.line, t.start.col);
                d.place = Some(BoxPlace::of_item(w.tree, 0, it, cls));
            }
            // A box of the root file's root canvas: the loader's node of that ordinal there.
            d.node = w
                .places
                .iter()
                .find(|(_, p)| {
                    p.ordinal == it.ordinal
                        && p.file == w.file
                        && p.canvas_path.is_empty()
                        && p.instances.is_empty()
                })
                .map(|(&n, _)| n.untyped());
            d = d.note(format!(
                "object {} at canvas position ({}, {})",
                it.ordinal,
                it.x.unwrap_or(0.0),
                it.y.unwrap_or(0.0),
            ));
        } else if let Some((&n, p)) = w.places.iter().find(|(_, p)| p.class == cls) {
            // none in the root canvas: the first box of the class in a sub-patch or an abstraction
            d = at_place(d, w, p);
            d.node = Some(n.untyped());
            d = d.note(format!(
                "object {} at canvas position ({}, {}){}",
                p.ordinal,
                p.x,
                p.y,
                in_canvas(p)
            ));
            if let Some(n) = instance_note(p) {
                d = d.note(n);
            }
        }
        d = d.note("see docs/OBJECTS.md for the objects pdlang compiles");
        return d;
    }
    // The box the message starts with: its node and the class it is named with.
    let (head, named) = f.head.unzip();
    let named = named.unwrap_or_default();

    if w.flat {
        // `dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5`: the connection.
        if let Some((src, dst, inlet)) = f.edge {
            if let Some(c) = w.tree.root_connect(src, dst, InletIdx::new(inlet)) {
                d.code = "bad-connection";
                d.message = first.to_string();
                d = d.at(w.tree, c.pos.line, c.pos.col);
                if let Some(it) = w.tree.root_item(dst) {
                    d = d.note(format!(
                        "object {} is at canvas position ({}, {})",
                        dst,
                        it.x.unwrap_or(0.0),
                        it.y.unwrap_or(0.0)
                    ));
                }
                return d;
            }
        }
        // `lop~ (node 1) cutoff arg is not a number`: the box the message starts with.
        if let Some(n) = head {
            if let Some(it) = w.tree.root_item(n) {
                let cls = PdFile::item_class(it);
                if cls == Some(named) {
                    if let pdlang_front::pdtree::ItemKind::Obj {
                        class: Some(t),
                        args,
                    } = &it.kind
                    {
                        d.message = first.to_string();
                        d = d.at(w.tree, t.start.line, t.start.col);
                        d.node = Some(n);
                        d.place = Some(BoxPlace::of_item(w.tree, 0, it, named));
                        if let Some(a) = expr_loc.and_then(|l| args.get(l.atom).map(|a| (a, l))) {
                            d = d.at(w.tree, a.0.start.line, a.0.start.col + a.1.off as u32);
                        }
                        if f.not_a_number {
                            if let Some(a) = args
                                .iter()
                                .find(|a| !matches!(a.kind, pdlang_front::pdlex::Kind::Float(_)))
                            {
                                d = d.note(format!(
                                    "'{}' is not a number; this argument must be a number",
                                    a.text
                                ));
                            }
                        }
                        let bad: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
                        d = d.note(format!(
                            "object {} is [{}{}{}] at canvas position ({}, {})",
                            it.ordinal,
                            t.text,
                            if bad.is_empty() { "" } else { " " },
                            bad.join(" "),
                            it.x.unwrap_or(0.0),
                            it.y.unwrap_or(0.0)
                        ));
                        return d;
                    }
                }
            }
        }
    }
    if let Some(n) = head {
        // A patch with sub-patches or abstractions, or a message or atom box of a flat root canvas: the box the
        // message starts with, wherever it is, when the loader found it and its class is the one the message names
        // (an inserted node has no place).
        if let Some(p) = w
            .places
            .get(&NodeId::from_untyped(n))
            .filter(|p| p.class == named && (!w.flat || non_object(p)))
        {
            d.message = objects_for_places(first, w.places, n);
            d = at_place(d, w, p);
            d.node = Some(n);
            if let Some(l) = expr_loc {
                if let Some(&(line, col)) = p.args_at.get(l.atom) {
                    d.pos = Some((line, col + l.off as u32));
                    if line != p.line {
                        // an argument on a later line of the box: that line, when it is the root file's
                        d.source_line = (p.file == w.file)
                            .then(|| w.tree.source_line(line).map(str::to_string))
                            .flatten();
                    }
                }
            }
            if f.not_a_number {
                if let Some(a) = p.args.iter().find(|a| a.parse::<f64>().is_err()) {
                    d = d.note(format!(
                        "'{}' is not a number; this argument must be a number",
                        a
                    ));
                }
            }
            return box_notes(d, p);
        }
    }
    unplaced(d, first, msg)
}

/// A lowering refusal `msg` placed at no box: its first line `first` as the message, with the file name, and each
/// later line a note.
fn unplaced(mut d: Diagnostic, first: &str, msg: &str) -> Diagnostic {
    d.message = first.to_string();
    for extra in msg.lines().skip(1) {
        if !extra.trim().is_empty() {
            d = d.note(extra.trim());
        }
    }
    d
}

/// The separator the lowering puts between a static-route refusal and the run-time control queue's own cause of
/// it (`pdlang_control`'s `QUEUE_REFUSES_IT`, not exported).
pub(crate) const QUEUE_REFUSES_IT: &str = "; the run-time control queue refuses it: ";

/// The first line of a lowering message, its stage prefix dropped.
fn lowering_first_line(msg: &str) -> &str {
    let msg = msg.trim();
    let msg = msg.strip_prefix("control: ").unwrap_or(msg);
    msg.lines().next().unwrap_or(msg)
}

/// Whether the driver asks the run-time queue for its own cause of the lowering refusal `e`: a static-route
/// refusal of a box outside the static loadbang schedule (`asks_queue`) that joins no queue cause (`cause` unset).
pub(crate) fn wants_queue_cause(e: &Diag) -> bool {
    e.asks_queue && e.cause.is_none()
}

/// The run-time queue's `cause` of the static refusal `trigger` as the error, at the cause's box other than the
/// trigger's (`f.cause`, [`CauseFields::place`]), with the box's notes and a last note naming the trigger's box,
/// its place and the static text. `None` when the cause's fields place it at no such box or the trigger's box is
/// not placed. The trigger's box is the refusal's box (`f.head`, its `node` and `class`), else the source box of
/// the connection it is about (`f.edge_src`).
fn queue_cause_first(trigger: &str, cause: &str, f: Fields, w: &Where) -> Option<Diagnostic> {
    let (t, q) = match (f.head, f.edge_src) {
        (Some((t, c)), _) => (
            t,
            w.places
                .get(&NodeId::from_untyped(t))
                .filter(|p| p.class == c)?,
        ),
        (None, Some(t)) => (t, w.places.get(&NodeId::from_untyped(t))?),
        (None, None) => return None,
    };
    let (n, p) = f.cause.place(t, w)?;
    let mut d = Diagnostic::error(w.file, "lowering", objects_for_places(cause, w.places, n));
    d = box_notes(at_place(d, w, p), p);
    d.node = Some(n);
    d.trigger = Some(t);
    // The static text without its head (`` `r` (node 3): ``), which the note says in its own words.
    let head = format!("`{}` (node {}): ", q.class, t);
    let reason = trigger
        .strip_prefix(head.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| objects_for_places(trigger, w.places, t));
    Some(d.note(format!(
        "reached through `{}` (object {}) at {}:{}:{}{}: {}",
        q.class,
        q.ordinal,
        q.file,
        q.line,
        q.col,
        in_canvas(q),
        reason
    )))
}

/// A lowering failure as a diagnostic, the run-time queue's cause first: when `e` joins a static-route refusal
/// and the queue's cause (`<static>; the run-time control queue refuses it: <cause>`, its `cause` set), or `queue` is the queue's
/// own refusal of the patch (`dev queue-diag`'s, asked for when [`wants_queue_cause`]), the error is the cause, at
/// the box its fields place it at (other than the static refusal's), and the static refusal's box becomes a note.
/// Anything else, and a cause its fields place at no other box, is [`from_lowering`]'s diagnostic. Its code is the one set on the refusal its
/// message is read from ([`message_code`]).
pub(crate) fn from_lowering_queue(e: &Diag, queue: Option<&Diag>, w: &Where) -> Diagnostic {
    check_fields(e);
    queue.into_iter().for_each(check_fields);
    let msg = e.text();
    let queue_d = queue;
    let queue = queue.map(Diag::text);
    let objs = object_places(w);
    let cause = e.cause.as_deref().map(|c| (c.text(), c.expr_at));
    let f = Fields {
        cause: e
            .cause
            .as_deref()
            .or(queue_d)
            .map(CauseFields::of)
            .unwrap_or_default(),
        ..Fields::of(e)
    };
    let raw = queue_at(
        msg,
        cause,
        queue,
        f,
        &Where {
            places: &objs,
            ..*w
        },
    );
    let q = queue_d.map(|q| user_nodes(q.text(), Some(q), w));
    let (user, head) = user_nodes_head(msg, Some(e), w);
    let user_cause = e
        .cause
        .as_deref()
        .map(|c| (user_nodes(c.text(), Some(c), w), c.expr_at));
    let d = queue_at(
        &user,
        user_cause.as_ref().map(|(c, l)| (c.as_str(), *l)),
        q.as_deref(),
        f.user(&head),
        w,
    );
    let at = d.node;
    let code = message_code(e, d.trigger.is_some(), queue_d);
    super::codes::assign(acting_on(user_boxes(d, w, at), raw, w), code)
}

/// The code set on the refusal a [`queue_at`] diagnostic's message is read from: the queue's refusal `queue`
/// when the message is its cause (`cause_first`, the diagnostic's trigger set) and `e` joins no cause of its own
/// (its `cause` unset); `e`'s `cause` when the message is that joined cause; else `e`'s, whose code is its joined
/// cause's when it joins one.
fn message_code(e: &Diag, cause_first: bool, queue: Option<&Diag>) -> Option<Code> {
    match (queue, e.cause.as_deref()) {
        (_, Some(c)) if cause_first => c.code,
        (Some(q), None) if cause_first => q.code,
        _ => e.code,
    }
}

/// The first field of the lowering refusal `d` that disagrees with its text, as `<field>: set <value>, the text
/// says <value>`: `expr_at` against the `[expr-at A:O]` marker, either set without it or unset beside one (the
/// driver drops the marker only where `expr_at` is set); `severity` against an error; `inside` against the
/// `(inside `X`, node M)` notes, set with no note of its box; a `cause`'s own fields checked the same way. `None`
/// when every field agrees. The other placement fields (`node`, `class`, `edge`), `cause`,
/// `asks_queue`, `code` and `id` have no reading of the text to agree with.
pub(crate) fn field_mismatch(d: &Diag) -> Option<String> {
    fn differs<T: std::fmt::Debug + PartialEq>(
        field: &str,
        set: Option<T>,
        read: Option<T>,
    ) -> Option<String> {
        set.filter(|s| read.as_ref() != Some(s))
            .map(|s| format!("{}: set {:?}, the text says {:?}", field, s, read))
    }
    let text = d.text();
    if d.severity != Severity::Error {
        return Some(format!(
            "severity: set {:?}, a lowering refusal is an error",
            d.severity
        ));
    }
    let (_, expr_at) = pdlang_front::expr::split_expr_at(text);
    let unset = expr_at
        .filter(|_| d.expr_at.is_none())
        .map(|l| format!("expr_at: set None, the text says {:?}", Some(l)));
    unset
        .or_else(|| differs("expr_at", d.expr_at, expr_at))
        .or_else(|| {
            let (m, x) = d.inside()?;
            (!inside_notes(text)
                .iter()
                .any(|n| n.3 == m.untyped() && n.2 == x))
            .then(|| {
                format!(
                    "inside: set ({}, {:?}), the text has no (inside `{}`, node {}) note",
                    m, x, x, m
                )
            })
        })
        .or_else(|| {
            d.cause
                .as_deref()
                .and_then(field_mismatch)
                .map(|m| format!("cause: {}", m))
        })
}

/// In a debug build, panics when a field of `d` disagrees with its text ([`field_mismatch`]): every unit test and
/// every suite row run with the debug `pdlang` so proves that a set field says what the text says. A release
/// build checks nothing.
fn check_fields(d: &Diag) {
    if cfg!(debug_assertions) {
        if let Some(m) = field_mismatch(d) {
            panic!(
                "a lowering refusal's field disagrees with its text: {}\ntext: {}",
                m,
                d.text()
            );
        }
    }
}

/// [`from_lowering_queue`] of the texts as they are, before [`user_boxes`], `f` the fields of the refusal `msg` and
/// `cause` the text of its `cause` when set, in the same words as `msg`, with the cause's `expr_at`.
fn queue_at(
    msg: &str,
    cause: Option<(&str, Option<Loc>)>,
    queue: Option<&str>,
    f: Fields,
    w: &Where,
) -> Diagnostic {
    let (text, _) = expr_marker(msg, f.expr_at);
    let first = lowering_first_line(&text);
    let cause = cause.map(|(c, l)| expr_marker(c, l).0);
    let pair = match &cause {
        // A refusal that joins the queue's cause (its `cause` set): the static text is its text before the
        // separator, the cause its `cause`, which keeps the queue's own stage prefix (`control: `), dropped as the
        // whole text's is.
        Some(c) => first
            .find(QUEUE_REFUSES_IT)
            .map(|i| (&first[..i], lowering_first_line(c))),
        None => queue.map(|q| (first, lowering_first_line(q))),
    };
    if let Some(mut d) = pair.and_then(|(t, c)| queue_cause_first(t, c, f, w)) {
        let text = text.trim();
        for extra in text.lines().skip(1) {
            if !extra.trim().is_empty() {
                d = d.note(extra.trim());
            }
        }
        return d;
    }
    lowering_at(msg, f, w)
}

/// `d`, a diagnostic at a record of the abstraction file `file`, with the note naming the abstraction instance(s)
/// that file was loaded for ([`instance_note`] of a box of the file): one note per instance chain, in the loader's
/// node order. Nothing is added for a record of the root file or of a file no placed box is in.
fn file_instances(mut d: Diagnostic, file: &str, at: &Where) -> Diagnostic {
    if file == at.file {
        return d;
    }
    let mut seen: Vec<&[pdlang_front::pdtree::InstanceAt]> = Vec::new();
    for p in at.places.values().filter(|p| p.file == file) {
        if p.instances.is_empty() || seen.contains(&p.instances.as_slice()) {
            continue;
        }
        seen.push(p.instances.as_slice());
        if let Some(n) = instance_note(p) {
            d = d.note(n);
        }
    }
    d
}

/// A compile warning as a diagnostic: `error` severity when `as_error` (`-Werror`). The flag is clang's
/// `[-W<name>]` / `[-Werror,-W<name>]`, the code the warning's name. A load warning (its place set,
/// [`Warning::at`](pdlang_control::control::Warning::at)) is at that place of that file (its line echoed), its
/// message the text after the head the place names, with notes naming a sub-patch record's sub-patch and an
/// abstraction file's instances; any other warning is placed by its fields, never by its text's head. A lowering
/// warning loses its `control: ` stage prefix, as an error does, and is at its box where the box is placed unambiguously, with `node N` read `object M` (`M` the box's
/// ordinal in its canvas). Its box is its node and class (`node`, `class`), or the user's box they became
/// ([`warning_nodes`]: a library expansion's node, or one of another class under the user box's number); with no
/// class set it is at no box. In a flat root canvas it is the object with that node number when it is of that class; in any
/// other patch, the loader's box of the node ([`Where::places`]) when it is of that class, in its own file, with
/// notes giving its sub-patch path and abstraction instances when it is not a box of the root file's root canvas.
/// In either, a warning [`at_record`] is at the loader's record of the node with its box note.
pub(crate) fn from_warning(
    w: &pdlang_control::control::Warning,
    at: &Where,
    as_error: bool,
) -> Diagnostic {
    let mut d = Diagnostic::error(at.file, w.name, w.text.as_str());
    d.severity = if as_error { "error" } else { "warning" };
    d.flag = Some(if as_error {
        format!("-Werror,-W{}", w.name)
    } else {
        format!("-W{}", w.name)
    });
    if let Some(p) = w.at.as_deref() {
        let (file, line) = (&*p.file, p.line);
        d.file = file.to_string();
        d.message = w.message().to_string();
        d.pos = Some((line, p.col));
        d.source_line = if file == at.file {
            at.tree.source_line(line).map(str::to_string)
        } else {
            file_source_line(file, line)
        };
        // A record of a sub-patch (a bad or repeated `#X connect`, a box) names its sub-patch.
        if let Some(n) = record_canvas_note(file, at.file, at.tree, line) {
            d = d.note(n);
        }
        return file_instances(d, file, at);
    }
    let raw = w.text.strip_prefix("control: ").unwrap_or(&w.text);
    let (msg, made) = warning_nodes(raw, w, at);
    let msg = msg.as_str();
    d.message = msg.to_string();
    // The warning's box and its class: the user's box its leading node became, else its own fields.
    let (node, class) = match made {
        Some((m, x)) => (Some(m), Some(x)),
        None => (
            w.node.map(|n| n.untyped()),
            w.class.as_deref().map(String::from),
        ),
    };
    let mut placed = None;
    if let (false, Some(n)) = (at.flat, node) {
        // A patch with sub-patches or abstractions: the box, when its class is the warning's; a box of a
        // sub-patch or an abstraction gets the notes that say where it is.
        if let Some(p) = at
            .places
            .get(&NodeId::from_untyped(n))
            .filter(|p| class.as_deref() == Some(p.class.as_str()))
        {
            d.message = objects_for_places(msg, at.places, n);
            d = at_place(d, at, p);
            placed = Some(n);
            if !(p.canvas_path.is_empty() && p.instances.is_empty()) || at_record(w.name, p) {
                d = box_notes(d, p);
            }
        }
    }
    if let (true, Some(n)) = (at.flat, node) {
        if let Some(p) = at
            .places
            .get(&NodeId::from_untyped(n))
            .filter(|p| at_record(w.name, p) && class.as_deref() == Some(p.class.as_str()))
        {
            d.message = objects_for_places(msg, at.places, n);
            d = box_notes(at_place(d, at, p), p);
            placed = Some(n);
        } else if let Some(it) = at.tree.root_item(n) {
            if let (Some(cls), pdlang_front::pdtree::ItemKind::Obj { class: Some(t), .. }) =
                (class, &it.kind)
            {
                if t.text == cls {
                    d = d.at(at.tree, t.start.line, t.start.col);
                    d.place = Some(BoxPlace::of_item(at.tree, 0, it, &cls));
                }
            }
        }
    }
    let d = user_boxes(d, at, placed);
    match node.and_then(|n| at.places.get(&NodeId::from_untyped(n))) {
        Some(p) if w.name == pdlang_control::control::warn::UNEXPOSED_RECEIVE => {
            match w.receive.as_deref() {
                Some(name) => written_receive(d, name, p),
                None => d,
            }
        }
        _ => d,
    }
}

/// An `unexposed-receive` warning `d` about the receive `name` on receive box `p` whose name is written with `$0`: on the
/// root file's canvases its `--host-receive=` suggestion names the receive as written, shell-quoted
/// (`--host-receive='$0-freq'`, which the option reads with the root canvas's `$0`); inside an abstraction instance,
/// where `$0` is the instance's own number, the suggestion keeps the number and a note says why.
fn written_receive(mut d: Diagnostic, name: &str, p: &Place) -> Diagnostic {
    let written = match p.text.split_whitespace().collect::<Vec<_>>().as_slice() {
        [cls, nm, ..] if matches!(*cls, "r" | "receive") => nm.replace("\\$", "$"),
        _ => return d,
    };
    if !written.contains("$0") {
        return d;
    }
    let suggested = format!("--host-receive={} to expose it", name);
    if p.instances.is_empty() {
        // The name the option matches for the written one; the suggestion changes only when it is this receive's.
        let matched = pdlang_control::control::with_host_receives(
            Some(vec![written.clone()]),
            pdlang_control::control::host_receives,
        );
        if matched.as_deref() == Some(&[name.to_string()][..]) {
            d.message = d.message.replace(
                &suggested,
                &format!("--host-receive='{}' to expose it", written),
            );
        }
        return d;
    }
    if !d.message.contains(&suggested) {
        return d;
    }
    let zero = written
        .split_once("$0")
        .and_then(|(pre, _)| name.strip_prefix(pre))
        .map(|r| {
            r.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .filter(|z| !z.is_empty() && written.replace("$0", z) == name);
    match zero {
        Some(z) => d.note(format!(
            "`$0` is {} in this abstraction instance (each instance has its own): --host-receive names this \
             receive by its number; a `$0` name is the root canvas's",
            z
        )),
        None => d,
    }
}

#[cfg(test)]
#[path = "diag_nodes_tests.rs"]
mod diag_nodes_tests;

#[cfg(test)]
#[path = "diag_refs_tests.rs"]
mod diag_refs_tests;

#[cfg(test)]
#[path = "hostfed_gui_tests.rs"]
mod hostfed_gui_tests;

#[cfg(test)]
#[path = "neverfire_tests.rs"]
mod neverfire_tests;

#[cfg(test)]
#[path = "places_tests.rs"]
mod places_tests;

#[cfg(test)]
#[path = "recplace_tests.rs"]
mod recplace_tests;

#[cfg(test)]
#[path = "queue_cause_tests.rs"]
mod queue_cause_tests;

#[cfg(test)]
#[path = "diagjson_tests.rs"]
mod diagjson_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use pdlang_front::ids::InletIdx;
    use pdlang_front::ids::NodeId;
    use pdlang_front::ids::OutletIdx;

    fn d(msg: &str) -> Diagnostic {
        Diagnostic::error("p.pd", "t", msg)
    }

    #[test]
    fn short_message_is_one_line() {
        assert_eq!(render_text(&d("boom")), vec!["p.pd: error: boom [t]"]);
    }

    /// A long warning with two notes, at a position, its source line echoed.
    fn long_warning() -> Diagnostic {
        let words: Vec<String> = (0..120).map(|i| format!("word{}", i)).collect();
        let mut x = d(&words.join(" "));
        x.severity = "warning";
        x.flag = Some("-Wsome-warning".into());
        x.pos = Some((2, 14));
        x.source_line = Some("#X obj 30 30 osc~ 440;".into());
        let note: Vec<String> = (0..80).map(|i| format!("fact{}", i)).collect();
        x = x.note(format!("Reached through {}", note.join(" ")));
        x.note("the second fact")
    }

    #[test]
    fn a_long_message_is_one_line_and_each_note_a_separate_fact() {
        let x = long_warning();
        let lines = render_text_at(&x, None);
        // The message, the source line, the caret, then exactly one line per note: no note continues the
        // message or another note.
        assert_eq!(lines.len(), 5, "{:?}", lines);
        assert_eq!(
            lines[0],
            format!("p.pd:2:14: warning: {} [-Wsome-warning]", x.message)
        );
        assert_eq!(lines[1], "#X obj 30 30 osc~ 440;");
        assert_eq!(lines[2], format!("{}^", " ".repeat(13)));
        for (l, n) in lines[3..].iter().zip(&x.notes) {
            assert_eq!(*l, format!("p.pd:2:14: note: {}", n.message));
        }
        // An unbreakable token is not cut either.
        let long = "a/".repeat(300);
        assert_eq!(
            render_text_at(&d(&long), None),
            vec![format!("p.pd: error: {} [t]", long)]
        );
    }

    #[test]
    fn text_and_json_hold_the_same_message_and_notes() {
        let x = long_warning();
        let text = render_text_at(&x, None);
        let json = render_json(std::slice::from_ref(&x));
        assert!(json.contains(&format!("\"message\":{}", json_str(&x.message))));
        assert!(text[0].contains(&x.message));
        for n in &x.notes {
            assert!(json.contains(&json_str(&n.message)));
            assert_eq!(text.iter().filter(|l| l.contains(&n.message)).count(), 1);
        }
    }

    #[test]
    fn on_a_terminal_a_long_line_wraps_at_the_width_with_an_indent() {
        let x = long_warning();
        let lines = render_text_at(&x, Some(60));
        assert!(lines.iter().all(|l| l.len() <= 60), "{:?}", lines);
        // The message's rest is indented under its start, before the source line; no line is a `note:`
        // but the notes' own first lines.
        let head = "p.pd:2:14: warning: ";
        assert!(lines[0].starts_with(head));
        assert!(lines[1].starts_with(&" ".repeat(head.len())));
        assert!(lines[1][head.len()..].starts_with("word"));
        let notes = lines.iter().filter(|l| l.contains(": note: ")).count();
        assert_eq!(notes, x.notes.len(), "{:?}", lines);
        // Read back without the indent, the message and each note are whole.
        let text = lines.join("\n");
        let flat: String = text
            .split('\n')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(flat.contains(&format!("{} [-Wsome-warning]", x.message)));
        assert!(flat.contains(&x.notes[0].message));
        // A line that fits is left alone, at any width.
        assert_eq!(
            render_text_at(&d("boom"), Some(60)),
            vec!["p.pd: error: boom [t]"]
        );
        // The width comes from a terminal only: `COLUMNS`, else 80.
        assert_eq!(terminal_width(false, Some("100")), None);
        assert_eq!(terminal_width(true, Some("100")), Some(100));
        assert_eq!(terminal_width(true, Some("x")), Some(80));
        assert_eq!(terminal_width(true, None), Some(80));
    }

    #[test]
    fn plain_message_is_one_line_and_wraps_only_on_a_terminal() {
        assert_eq!(
            render_plain("error", "no input file"),
            vec!["pdlang: error: no input file".to_string()]
        );
        let words: Vec<String> = (0..60).map(|i| format!("word{}", i)).collect();
        let msg = words.join(" ");
        assert_eq!(
            render_plain_at("error", &msg, None),
            vec![format!("pdlang: error: {}", msg)]
        );
        let lines = render_plain_at("error", &msg, Some(50));
        assert!(lines.len() >= 2);
        assert!(lines[0].starts_with("pdlang: error: word0 "));
        assert!(lines[1..].iter().all(|l| l.starts_with(&" ".repeat(15))));
        assert!(lines.iter().all(|l| l.len() <= 50), "{:?}", lines);
        let back: Vec<&str> = lines.iter().map(|l| l.trim_start()).collect();
        assert_eq!(back.join(" "), format!("pdlang: error: {}", msg));
    }

    #[test]
    fn json_is_one_line_and_escaped() {
        let mut x = d("say \"hi\"\\");
        x.pos = Some((2, 15));
        x.notes.push(Note {
            pos: None,
            message: "did you mean 'osc~'?".into(),
        });
        let j = render_json(&[x]);
        assert_eq!(
            j,
            "[{\"file\":\"p.pd\",\"line\":2,\"column\":15,\"severity\":\"error\",\"code\":\"t\",\"message\":\"say \\\"hi\\\"\\\\\",\"notes\":[\"did you mean 'osc~'?\"]}]"
        );
        assert!(!j.contains('\n'));
    }

    #[test]
    fn node_words_become_object_words() {
        let refs = node_refs(
            "dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5 of `*~ 0` (node 3)",
        );
        let got: Vec<_> = refs.iter().map(|r| (r.class.clone(), r.node)).collect();
        assert_eq!(
            got,
            vec![
                (Some(("dac~".to_string(), false)), 1),
                (None, 0),
                (Some(("*~ 0".to_string(), true)), 3)
            ]
        );
    }

    fn tree(text: &str) -> PdFile {
        PdFile::parse("p.pd", text)
    }

    #[test]
    fn unsupported_class_message_is_rewritten_with_its_position() {
        let t = tree(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 pd~;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: true,
            places: &BTreeMap::new(),
        };
        // `pd~` is a class pdlang knows and does not lower, in every mode.
        let x = from_lowering(
            &Diag::from(
                "node 2 inlet 0 is driven by `pd~`, expected osc~/phasor~/sig~ (osc~/phasor~/s~/r~",
            )
            .about_class("pd~"),
            &w,
        );
        assert_eq!(x.code, "unsupported-class");
        assert_eq!(
            x.message,
            "unsupported object class 'pd~': pdlang does not lower it yet"
        );
        assert_eq!(x.pos, Some((3, 14)));
        let text = render_text(&x).join("\n");
        assert!(text.contains("p.pd:3:14: error: unsupported object class 'pd~'"));
        assert!(text.contains("object 1 at canvas position (30, 70)"));
        assert!(!text.contains("expected"));
    }

    #[test]
    fn bad_inlet_message_points_at_the_connect_record() {
        let t = tree(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 5;\n",
        );
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: true,
            places: &BTreeMap::new(),
        };
        let x = from_lowering(
            &Diag::from("dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5")
                .at_node(NodeId::new(1), "dac~")
                .at_edge(pdlang_front::diag::Edge {
                    src: NodeId::new(0),
                    outlet: OutletIdx::new(0),
                    dst: NodeId::new(1),
                    inlet: InletIdx::new(5),
                })
                .code(pdlang_front::diag::Code::BadConnection),
            &w,
        );
        assert_eq!(x.pos, Some((4, 1)));
        assert_eq!(
            x.message,
            "dac~ (object 1) has 2 inlet(s) but object 0 connects to inlet 5"
        );
        let text = render_text(&x);
        assert_eq!(text[1], "#X connect 0 0 1 5;");
        assert_eq!(text[2], "^");
    }

    #[test]
    fn a_bad_argument_points_at_its_box() {
        let t = tree(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 lop~ abc;\n#X connect 0 0 1 0;\n",
        );
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: true,
            places: &BTreeMap::new(),
        };
        let x = from_lowering(
            &Diag::from("lop~ (node 1) cutoff arg is not a number")
                .at_node(NodeId::new(1), "lop~")
                .code(pdlang_front::diag::Code::BadArgument)
                .arg_not_a_number(),
            &w,
        );
        assert_eq!(x.pos, Some((3, 14)));
        let text = render_text(&x).join("\n");
        assert!(text.contains("p.pd:3:14: error: lop~ (object 1) cutoff arg is not a number"));
        assert!(text.contains("note: 'abc' is not a number; this argument must be a number"));
        assert!(text.contains("[lop~ abc] at canvas position (30, 70)"));
        // The same text with no `id` set gets no note: the note is the field's, not the text's.
        let bare = from_lowering(
            &Diag::from("lop~ (node 1) cutoff arg is not a number")
                .at_node(NodeId::new(1), "lop~")
                .code(pdlang_front::diag::Code::BadArgument),
            &w,
        );
        assert!(!render_text(&bare).join("\n").contains("must be a number"));
    }

    #[test]
    fn a_join_ends_not_a_number_by_its_cause() {
        let nan = || Diag::from("control: `pipe` (node 2) the pipe delay arg is not a number");
        let stat = || Diag::from("control: `r` (node 3): a word").at_node(NodeId::new(3), "r");
        let join = |c: Diag| stat().joined(QUEUE_REFUSES_IT, c);
        assert!(Fields::of(&nan().arg_not_a_number()).not_a_number);
        assert!(!Fields::of(&nan()).not_a_number);
        assert!(Fields::of(&join(nan().arg_not_a_number())).not_a_number);
        assert!(!Fields::of(&join(nan())).not_a_number);
        // The static part's own `id` is not the end of a joined text.
        let first = stat().arg_not_a_number().joined(QUEUE_REFUSES_IT, nan());
        assert!(!Fields::of(&first).not_a_number);
    }

    #[test]
    fn an_expr_error_points_at_its_token() {
        // The lowering's real text, its `[expr-at A:O]` marker mapped to the atom.
        let src = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X obj 30 70 expr atan2(\\$f1 \\, 2;\n#X obj 30 110 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let t = tree(src);
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: true,
            places: &BTreeMap::new(),
        };
        let p = pdlang_front::pdtree::parse_patch_file("p.pd", src).unwrap();
        let e = pdlang_control::control::ControlPlan::build(&p).unwrap_err();
        assert!(e.text().contains("[expr-at 2:1]"), "{}", e);
        let x = from_lowering(&e, &w);
        assert_eq!(x.pos, Some((3, 34)));
        let text = render_text(&x).join("\n");
        assert!(
            text.contains("p.pd:3:34: error: `expr` (object 1): expr: expected `)` to close the call to `atan2`"),
            "{}",
            text
        );
        assert!(!text.contains("expr-at"));
        // A type error points at its operator: `$f1 % 2` (`%` on a float).
        let src2 = src.replace("atan2(\\$f1 \\, 2", "1 + \\$f1%2");
        let t2 = tree(&src2);
        let w2 = Where {
            file: "p.pd",
            tree: &t2,
            flat: true,
            places: &BTreeMap::new(),
        };
        let mut p2 = pdlang_front::pdtree::parse_patch_file("p.pd", &src2).unwrap();
        // hvcc mode: its C typing refuses `%` on a float; vanilla Pd's expr accepts it.
        p2.compat = pdlang_front::pdparse::CompatMode::Hvcc;
        let x2 = from_lowering(
            &pdlang_control::control::ControlPlan::build(&p2).unwrap_err(),
            &w2,
        );
        assert_eq!(x2.pos, Some((3, 27)));
        assert!(
            x2.message.contains("`%` needs int operands in C"),
            "{}",
            x2.message
        );
    }

    #[test]
    fn a_message_without_a_place_keeps_its_text_and_the_file() {
        let t = tree("#N canvas 0 50 450 300 12;\n");
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: false,
            places: &BTreeMap::new(),
        };
        let x = from_lowering(&"control: a thing went wrong\nsecond line".into(), &w);
        assert_eq!(x.pos, None);
        assert_eq!(
            render_text(&x),
            vec![
                "p.pd: error: a thing went wrong [refused]".to_string(),
                "p.pd: note: second line".to_string()
            ]
        );
    }
}
