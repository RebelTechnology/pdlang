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
//! dropped, `node N` becomes `object N` where the number is the box's ordinal in the file, and a
//! position is attached where the message names a box or a connection of the root canvas
//! unambiguously. In a patch with sub-patches or abstractions a message naming a box is placed at the box
//! the loader found for its node, in the file holding it (an abstraction's own file), with notes giving
//! its canvas position, sub-patch path and abstraction instances (docs/CLI.md, "Positions"). A refusal of both
//! the static route and the run-time queue is the queue's cause, at the box it names, with the box that put the
//! patch on the queue in a note ([`from_lowering_queue`]).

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
    /// A stable machine name (`unknown-class`, `unterminated-record`, ...; a warning's name).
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
    // The flag (` [-W<name>]`) ends the message.
    let flag = d
        .flag
        .as_ref()
        .map(|f| format!(" [{}]", f))
        .unwrap_or_default();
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

/// `-fdiagnostics-format=json`: one line, a JSON array with one object per diagnostic.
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
            format!(
                "{{\"file\":{},\"line\":{},\"column\":{},\"severity\":{},\"code\":{},\"message\":{},\"notes\":[{}]{}}}",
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
                help
            )
        })
        .collect();
    format!("[{}]", objs.join(","))
}

/// What the driver learnt about the file while it loaded it (to place a lowering message).
pub(crate) struct Where<'a> {
    pub(crate) file: &'a str,
    pub(crate) tree: &'a PdFile,
    /// Root-canvas ordinals are the lowering's node numbers (no sub-patch box, no abstraction).
    pub(crate) flat: bool,
    /// The box of each node of the loaded patch, in whichever file and canvas it is ([`LoadInfo::places`]).
    ///
    /// [`LoadInfo::places`]: pdlang_front::pdtree::LoadInfo::places
    pub(crate) places: &'a BTreeMap<usize, Place>,
}

/// The class a message names node `n` with: the word before `(node n)` (backticks dropped).
fn class_named(msg: &str, n: usize) -> Option<&str> {
    let i = msg.find(&format!("(node {})", n))?;
    msg[..i]
        .trim_end()
        .rsplit(char::is_whitespace)
        .next()
        .map(|w| w.trim_matches('`'))
        .filter(|w| !w.is_empty())
}

/// `node N` -> `object M` for every node number with a place in the canvas of node `at` (the box the diagnostic is
/// placed at: one flattened canvas, `SUB_BASE` numbers each), `M` its box's ordinal there; any other `node N` (a
/// box of another canvas, which `object M` would not say) is left as it is.
fn objects_for_places(msg: &str, places: &BTreeMap<usize, Place>, at: usize) -> String {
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
            .and_then(|n| places.get(&n))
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

/// `d` at the class atom of box `p`, in the box's own file (its line echoed).
fn at_place(mut d: Diagnostic, w: &Where, p: &Place) -> Diagnostic {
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
    if p.canvas_path.is_empty() {
        return String::new();
    }
    let path: Vec<String> = p.canvas_path.iter().map(|c| format!("[{}]", c)).collect();
    format!(" in the sub-patch {}", path.join(" / "))
}

/// The abstraction instances a box is inside, from the root file down: `in the abstraction instance [a] at
/// main.pd:3:14` (`None` for a box of the root file).
fn instance_note(p: &Place) -> Option<String> {
    if p.instances.is_empty() {
        return None;
    }
    let chain: Vec<String> = p
        .instances
        .iter()
        .map(|i| format!("[{}] at {}:{}:{}", i.text, i.file, i.line, i.col))
        .collect();
    Some(format!(
        "in the abstraction instance{} {}",
        if chain.len() > 1 { "s" } else { "" },
        chain.join(" / ")
    ))
}

/// The notes under a diagnostic on box `p`: the box text, its canvas position and sub-patch path, then the
/// abstraction instances it is inside.
fn box_notes(mut d: Diagnostic, p: &Place) -> Diagnostic {
    d = d.note(format!(
        "object {} is [{}] at canvas position ({}, {}){}",
        p.ordinal,
        p.text,
        p.x,
        p.y,
        in_canvas(p)
    ));
    if let Some(n) = instance_note(p) {
        d = d.note(n);
    }
    d
}

/// The first `` `X` `` or `X (node N)` class named in `msg`.
fn captures(msg: &str, open: &str, close: &str) -> Option<String> {
    let a = msg.find(open)? + open.len();
    let b = msg[a..].find(close)? + a;
    Some(msg[a..b].to_string())
}

/// Every number following the word `node ` in `msg`, in order.
pub(crate) fn node_numbers(msg: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut rest = msg;
    while let Some(i) = rest.find("node ") {
        let tail = &rest[i + 5..];
        let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse() {
            out.push(n);
        }
        rest = tail;
    }
    out
}

/// `node 1` -> `object 1` for the numbers that are the ordinals of the file.
fn objects_for_nodes(msg: &str) -> String {
    let mut out = String::new();
    let mut rest = msg;
    while let Some(i) = rest.find("node ") {
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        let after = &tail[5..];
        if after.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            out.push_str("object ");
        } else {
            out.push_str("node ");
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A lowering failure (`lower` / `control` message) as a diagnostic.
pub(crate) fn from_lowering(msg: &str, w: &Where) -> Diagnostic {
    // Cycle 136 (w1-ctlexpr): an `expr` diagnostic carries the box atom and offset it points at.
    let (msg, expr_loc) = pdlang_front::expr::split_expr_at(msg);
    let msg = msg.trim();
    let msg = msg.strip_prefix("control: ").unwrap_or(msg);
    let first = msg.lines().next().unwrap_or(msg);
    let mut d = Diagnostic::error(w.file, "lowering", first);
    let nodes = node_numbers(first);

    // `node 2 inlet 0 is driven by `loop~`, expected a/b/c ...`: a class the walk cannot lower.
    if let Some(cls) = captures(first, "is driven by `", "`") {
        d.code = "unsupported-class";
        d.message = format!(
            "unsupported object class '{}': pdlang does not lower it yet",
            cls
        );
        if let Some(it) = w.tree.root_item_of_class(&cls) {
            if let pdlang_front::pdtree::ItemKind::Obj { class: Some(t), .. } = &it.kind {
                d = d.at(w.tree, t.start.line, t.start.col);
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
                .map(|(&n, _)| n);
            d = d.note(format!(
                "object {} at canvas position ({}, {})",
                it.ordinal,
                it.x.unwrap_or(0.0),
                it.y.unwrap_or(0.0),
            ));
        } else if let Some((&n, p)) = w.places.iter().find(|(_, p)| p.class == cls) {
            // none in the root canvas: the first box of the class in a sub-patch or an abstraction
            d = at_place(d, w, p);
            d.node = Some(n);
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

    if w.flat {
        // `dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5`: the connection.
        if let (Some(&dst), Some(&src)) = (nodes.first(), nodes.get(1)) {
            if let Some(inlet) = first
                .split("connects to inlet ")
                .nth(1)
                .and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|t| t.parse::<usize>().ok())
            {
                if let Some(c) = w.tree.root_connect(src, dst, inlet) {
                    d.code = "bad-connection";
                    d.message = objects_for_nodes(first);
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
        }
        // `lop~ (node 1) cutoff arg is not a number`: the box the message starts with.
        if let Some(&n) = nodes.first() {
            if let Some(it) = w.tree.root_item(n) {
                let named = first.split(" (node").next().unwrap_or("").trim_matches('`');
                let cls = PdFile::item_class(it);
                if cls == Some(named) {
                    if let pdlang_front::pdtree::ItemKind::Obj {
                        class: Some(t),
                        args,
                    } = &it.kind
                    {
                        d.message = objects_for_nodes(first);
                        d = d.at(w.tree, t.start.line, t.start.col);
                        d.node = Some(n);
                        if let Some(a) = expr_loc.and_then(|l| args.get(l.atom).map(|a| (a, l))) {
                            d = d.at(w.tree, a.0.start.line, a.0.start.col + a.1.off as u32);
                        }
                        if first.ends_with("arg is not a number") {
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
    } else if let Some(&n) = nodes.first() {
        // A patch with sub-patches or abstractions: the box the message starts with, wherever it is, when the
        // loader found it and its class is the one the message names (an inserted node has no place).
        let named = first.split(" (node").next().unwrap_or("").trim_matches('`');
        if let Some(p) = w.places.get(&n).filter(|p| p.class == named) {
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
            if first.ends_with("arg is not a number") {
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
    // Anything else: the message as it is, with the file name.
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
const QUEUE_REFUSES_IT: &str = "; the run-time control queue refuses it: ";
/// The words every static-route refusal of a run-time input, a control output, a table or a timed object ends with
/// (`pdlang_control`'s `refused_reason`): the patch may have reached the static route from the run-time queue.
const OUTSIDE_STATIC: &str = " outside the static loadbang schedule";

/// The first line of a lowering message, its stage prefix and `expr` location dropped.
fn lowering_first_line(msg: &str) -> &str {
    let msg = msg.trim();
    let msg = msg.strip_prefix("control: ").unwrap_or(msg);
    msg.lines().next().unwrap_or(msg)
}

/// Whether the driver asks the run-time queue for its own cause of the lowering refusal `msg`: a static-route
/// refusal of a run-time input (or another box outside the static loadbang schedule) that names no queue cause.
pub(crate) fn wants_queue_cause(msg: &str) -> bool {
    let (text, _) = pdlang_front::expr::split_expr_at(msg);
    let first = lowering_first_line(&text);
    first.contains(OUTSIDE_STATIC) && !first.contains("the run-time control queue")
}

/// The box `msg` names node `n` with: the loader's box of the node, when its class is the word before `(node n)`.
fn named_place<'p>(msg: &str, n: usize, w: &Where<'p>) -> Option<&'p Place> {
    w.places
        .get(&n)
        .filter(|p| class_named(msg, n) == Some(p.class.as_str()))
}

/// The run-time queue's `cause` of the static refusal `trigger` as the error, at the first box the cause names
/// that is not the trigger's, with the box's notes and a last note naming the trigger's box, its place and the
/// static text. `None` when the cause names no such box or the trigger's box is not placed.
fn queue_cause_first(trigger: &str, cause: &str, w: &Where) -> Option<Diagnostic> {
    let t = *node_numbers(trigger).first()?;
    let q = named_place(trigger, t, w)?;
    let (n, p) = node_numbers(cause)
        .into_iter()
        .filter(|&n| n != t)
        .find_map(|n| named_place(cause, n, w).map(|p| (n, p)))?;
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

/// A lowering failure as a diagnostic, the run-time queue's cause first: when `msg` joins a static-route refusal
/// and the queue's cause (`<static>; the run-time control queue refuses it: <cause>`), or `queue` is the queue's
/// own refusal of the patch (`dev queue-diag`'s, asked for when [`wants_queue_cause`]), the error is the cause, at
/// the box it names (other than the static refusal's), and the static refusal's box becomes a note. Anything else,
/// and a cause naming no other box, is [`from_lowering`]'s diagnostic.
pub(crate) fn from_lowering_queue(msg: &str, queue: Option<&str>, w: &Where) -> Diagnostic {
    let (text, _) = pdlang_front::expr::split_expr_at(msg);
    let first = lowering_first_line(&text);
    let pair = match first.find(QUEUE_REFUSES_IT) {
        // The cause keeps the queue's own stage prefix (`control: `), dropped as the whole text's is.
        Some(i) => Some((
            &first[..i],
            lowering_first_line(&first[i + QUEUE_REFUSES_IT.len()..]),
        )),
        None => queue.map(|q| (first, lowering_first_line(q))),
    };
    if let Some(mut d) = pair.and_then(|(t, c)| queue_cause_first(t, c, w)) {
        let text = text.trim();
        for extra in text.lines().skip(1) {
            if !extra.trim().is_empty() {
                d = d.note(extra.trim());
            }
        }
        return d;
    }
    from_lowering(msg, w)
}

/// `<file>:<line>:<col>: <rest>` at the start of a load warning's text.
fn split_file_pos(text: &str) -> Option<(&str, u32, u32, &str)> {
    let (head, rest) = text.split_once(": ")?;
    let mut it = head.rsplitn(3, ':');
    let col = it.next()?.parse().ok()?;
    let line = it.next()?.parse().ok()?;
    let file = it.next().filter(|f| !f.is_empty())?;
    Some((file, line, col, rest))
}

/// A compile warning as a diagnostic: `error` severity when `as_error` (`-Werror`). The flag is clang's
/// `[-W<name>]` / `[-Werror,-W<name>]`, the code the warning's name. A load warning (`<file>:<l>:<c>: ...`) is at
/// that place of that file (its line echoed); a lowering warning loses its `control: ` stage prefix, as an error
/// does, and is at its box where the box is placed unambiguously, with `node N` read `object M` (`M` the box's
/// ordinal in its canvas): in a flat root canvas, the object with the warning's node number when it is of the class
/// the text names first; in any other patch, the loader's box of the node ([`Where::places`]) when it is of the
/// class the text names the node with (or names first), in its own file, with notes giving its sub-patch path and
/// abstraction instances when it is not a box of the root file's root canvas.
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
    if let Some((file, line, col, rest)) = split_file_pos(&w.text) {
        d.file = file.to_string();
        d.message = rest.to_string();
        d.pos = Some((line, col));
        d.source_line = if file == at.file {
            at.tree.source_line(line).map(str::to_string)
        } else {
            std::fs::read_to_string(file).ok().and_then(|s| {
                s.split('\n')
                    .nth((line as usize).saturating_sub(1))
                    .map(|l| l.trim_end_matches('\r').to_string())
            })
        };
        return d;
    }
    let msg = w.text.strip_prefix("control: ").unwrap_or(&w.text);
    d.message = msg.to_string();
    if let (false, Some(n)) = (at.flat, w.node) {
        // A patch with sub-patches or abstractions: the box, when its class is the one the text names the node
        // with (or names first); a box of a sub-patch or an abstraction gets the notes that say where it is.
        if let Some(p) = at.places.get(&n).filter(|p| {
            class_named(msg, n) == Some(p.class.as_str())
                || captures(msg, "`", "`").as_deref() == Some(p.class.as_str())
        }) {
            d.message = objects_for_places(msg, at.places, n);
            d = at_place(d, at, p);
            if !(p.canvas_path.is_empty() && p.instances.is_empty()) {
                d = box_notes(d, p);
            }
        }
    }
    if let (true, Some(n)) = (at.flat, w.node) {
        let named = captures(msg, "`", "`");
        if let Some(it) = at.tree.root_item(n) {
            if let (Some(cls), pdlang_front::pdtree::ItemKind::Obj { class: Some(t), .. }) =
                (named, &it.kind)
            {
                if t.text == cls {
                    d.message = objects_for_nodes(msg);
                    d = d.at(at.tree, t.start.line, t.start.col);
                }
            }
        }
    }
    d
}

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
#[path = "queue_cause_tests.rs"]
mod queue_cause_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn d(msg: &str) -> Diagnostic {
        Diagnostic::error("p.pd", "t", msg)
    }

    #[test]
    fn short_message_is_one_line() {
        assert_eq!(render_text(&d("boom")), vec!["p.pd: error: boom"]);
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
            vec![format!("p.pd: error: {}", long)]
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
            vec!["p.pd: error: boom"]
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
        assert_eq!(
            objects_for_nodes("dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5"),
            "dac~ (object 1) has 2 inlet(s) but object 0 connects to inlet 5"
        );
        assert_eq!(node_numbers("a (node 3) b node 12 c"), vec![3, 12]);
    }

    fn tree(text: &str) -> PdFile {
        PdFile::parse("p.pd", text)
    }

    #[test]
    fn unsupported_class_message_is_rewritten_with_its_position() {
        let t = tree(
            "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 loop~;\n#X obj 30 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
        );
        let w = Where {
            file: "p.pd",
            tree: &t,
            flat: true,
            places: &BTreeMap::new(),
        };
        // `loop~` is a class pdlang knows and does not lower, in every mode.
        let x = from_lowering(
            "node 2 inlet 0 is driven by `loop~`, expected osc~/phasor~/sig~ (osc~/phasor~/s~/r~",
            &w,
        );
        assert_eq!(x.code, "unsupported-class");
        assert_eq!(
            x.message,
            "unsupported object class 'loop~': pdlang does not lower it yet"
        );
        assert_eq!(x.pos, Some((3, 14)));
        let text = render_text(&x).join("\n");
        assert!(text.contains("p.pd:3:14: error: unsupported object class 'loop~'"));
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
            "dac~ (node 1) has 2 inlet(s) but node 0 connects to inlet 5",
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
        let x = from_lowering("lop~ (node 1) cutoff arg is not a number", &w);
        assert_eq!(x.pos, Some((3, 14)));
        let text = render_text(&x).join("\n");
        assert!(text.contains("p.pd:3:14: error: lop~ (object 1) cutoff arg is not a number"));
        assert!(text.contains("[lop~ abc] at canvas position (30, 70)"));
    }

    #[test]
    fn an_expr_error_points_at_its_token() {
        // Cycle 136 (w1-ctlexpr): the lowering's real text, its `[expr-at A:O]` marker mapped to the atom.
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
        assert!(e.contains("[expr-at 2:1]"), "{}", e);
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
        // hvcc mode: its C typing refuses `%` on a float; vanilla Pd's expr accepts it (cycle 140).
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
        let x = from_lowering("control: a thing went wrong\nsecond line", &w);
        assert_eq!(x.pos, None);
        assert_eq!(
            render_text(&x),
            vec![
                "p.pd: error: a thing went wrong".to_string(),
                "p.pd: note: second line".to_string()
            ]
        );
    }
}
