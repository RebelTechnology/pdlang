//! pdlang canvas-TREE Pd patch parser (cycle 46, BACKLOG B-OP3 step S2, `docs/DESIGN-parser.md` §2).
//!
//! **The production front end (cycle 47, B-OP3 S3).** Every `.pd` the `pdlang` binary reads goes
//! through [`parse_patch_file`]: [`PdFile::parse`] then [`PdFile::to_patch`] under [`PRODUCTION`]
//! (`Compat::Hvcc` since S4: hvcc's ordinal rule and escaped spaces; S3 shipped `Compat::Pdparse`).
//! S2 (cycle 46) proved `to_patch(Compat::Pdparse) == pdparse::parse_patch` on every reachable
//! file before anything depended on it; the proof is the test `pdtree::tests::pdtree_corpus`
//! (`cargo test --lib -- --ignored pdtree_corpus`, in `ci/run.sh quick`).
//! [`crate::pdparse::parse_patch`] stays: the control / slice0 unit tests call it.
//!
//! ## What it builds
//!
//! [`PdFile::parse`] runs [`crate::pdlex`] (Pd's own tokenizer rules) and walks the records with a
//! canvas STACK: `#N canvas` pushes a [`Canvas`], `#X restore` pops it and becomes ONE item of the
//! parent canvas. Every record is kept ([`PdFile::records`], with its file:line:col start and raw
//! byte span) and owned by exactly one canvas. Object ordinals follow hvcc's pd2hv rule
//! (DESIGN §2.2, `[H6] [H8] [H13]-[H16]`): an ordinal is taken by `#X obj` (also an empty one),
//! `#X msg`, `#X text`, `#X floatatom`, `#X symbolatom` and a sub-canvas (at its `#X restore`), PER
//! CANVAS, starting at 0; NOT by `#X connect`, `#X array`, `#X declare`, `#X coords`, `#X f`, `#A`
//! or `#N canvas`. `#X connect` endpoints are resolved inside their own canvas. `#X declare`,
//! `#X coords`, `#X f`, `#X array` + its `#A` rows are kept as records of their canvas. Malformed
//! nesting, unknown chunks and bad connects become positioned [`Diag`]s (clang form,
//! `file:line:col: error: message`); the tree is still built (leniently), because the
//! [`Compat::Pdparse`] adapter must reproduce `parse_patch` even on files pdparse accepts flat.
//!
//! ## The `Compat::Pdparse` adapter
//!
//! [`PdFile::to_patch`] with [`Compat::Pdparse`] builds today's [`pdparse::Patch`] / [`ParseError`]
//! from the tree, defects included (DESIGN §2.6):
//! * **D1**: `#X declare` / `#X f` take a node ordinal (pdparse's ordinal rule, not the tree's);
//! * **D2**: a record's atoms are pdparse's legacy view of that record's RAW source span (Rust
//!   `split_whitespace`, so `bladie\ @hv_table` splits into `bladie\` + `@hv_table`; raw escapes
//!   kept: `\$1`, `\,`); the width suffix is stripped by pdparse's own textual rule;
//! * **D3**: a multi-canvas file is flattened (cycle-41 control `pd` flattening, cycle-42
//!   `@hv_obj log2 / log10` collapse) only under pdparse's eligibility rule; any other is parsed
//!   FLAT over all records in file order (sub-canvas objects take root ordinals).
//!
//! The canvas structure (which record opens / closes / belongs to which canvas, children in
//! restore order, depths) comes from the TREE; the flattening code is pdparse's, moved here
//! unchanged (DESIGN §2.5). Two record-boundary corners are NOT reproduced (both measured 0 in the
//! corpus, see the driver): an even run of backslashes before `;` (`\\;`: pdparse treats the `;` as
//! escaped, Pd does not), and a record whose `#N canvas` / `#X restore` keyword the two views read
//! differently (an escaped keyword byte); the adapter reports the latter as a positioned
//! `ParseError` instead of guessing.

use crate::pdlex::{self, Diag, Kind, Pos, Severity, Token};
use crate::pdparse::{self, Arg, Edge, Node, NodeKind, ParseError, Patch};

/// Index into [`PdFile::canvases`] (0 = the root).
pub type CanvasId = usize;

/// What a record does to the canvas stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// `#N canvas …` opening this canvas.
    Header(CanvasId),
    /// `#X restore …` closing this child canvas (the record belongs to the child's PARENT).
    Restore(CanvasId),
    /// `#X restore` with no open sub-canvas (a nesting error; the record stays in the root).
    UnmatchedRestore,
    /// Any other record.
    Plain,
}

/// One `;`-terminated record, as the tree keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rec {
    /// Atoms (pdlex tokens), width suffix stripped.
    pub atoms: Vec<Token>,
    /// Pd's box width (`, f N`).
    pub width: Option<u32>,
    /// Position of its first atom.
    pub start: Pos,
    /// Byte offset of its `;` (source length if unterminated): `src[start.offset..end]` is raw.
    pub end: usize,
    pub terminated: bool,
    /// The canvas it belongs to (`None` only before the first `#N canvas`). A header belongs to
    /// the canvas it opens; a restore to the parent of the canvas it closes.
    pub canvas: Option<CanvasId>,
    pub role: Role,
}

impl Rec {
    /// The (unescaped) value of atom `i`.
    pub fn text(&self, i: usize) -> Option<&str> {
        self.atoms.get(i).map(|t| t.text.as_str())
    }
}

/// How a canvas was closed.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasKind {
    Root,
    /// `#X restore x y pd [name]`.
    Subpatch {
        name: Option<String>,
    },
    /// `#X restore x y pd @hv_obj T args…` (hvcc ignores the contents, `[H7]`).
    HvObj {
        ty: Option<String>,
        args: Vec<Token>,
    },
    /// `#X restore x y graph` (an array / graph-on-parent canvas).
    Graph,
    /// `#X restore x y <word>` with any other word (0 in the corpus).
    OtherRestore {
        word: Option<String>,
    },
    /// Never closed (a nesting error).
    Unclosed,
}

/// An ordinal-taking item of a canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    /// `#X obj x y [class args…]` (`class` is `None` for an empty box).
    Obj {
        class: Option<Token>,
        args: Vec<Token>,
    },
    Msg {
        atoms: Vec<Token>,
    },
    Text {
        atoms: Vec<Token>,
    },
    FloatAtom {
        atoms: Vec<Token>,
    },
    SymbolAtom {
        atoms: Vec<Token>,
    },
    /// A sub-canvas (its ordinal is taken at its `#X restore`).
    Sub(CanvasId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// 0-based, per canvas (hvcc's `pd_obj_counter`).
    pub ordinal: usize,
    /// Index into [`PdFile::records`] of the record that created it.
    pub rec: usize,
    pub pos: Pos,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Box width: the record's `, f N` suffix, or a later `#X f N`.
    pub width: Option<u32>,
    pub kind: ItemKind,
}

/// `#X connect src outlet dst inlet`, ordinals of its own canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct Connect {
    pub rec: usize,
    pub pos: Pos,
    pub src: usize,
    pub outlet: usize,
    pub dst: usize,
    pub inlet: usize,
}

/// `#X array name size …` plus its `#A` data rows (record indices).
#[derive(Debug, Clone, PartialEq)]
pub struct Array {
    pub rec: usize,
    pub name: Option<Token>,
    pub size: Option<f64>,
    pub data: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Canvas {
    pub id: CanvasId,
    /// Record index of its `#N canvas` header.
    pub header: usize,
    /// Record index of its `#X restore` (`None` for the root or an unclosed canvas).
    pub restore: Option<usize>,
    /// Root 1 (hvcc `PdGraph.get_depth`, `[H19]`).
    pub depth: u32,
    pub parent: Option<CanvasId>,
    pub kind: CanvasKind,
    /// Every record it owns, in file order (header first; children's restores included).
    pub records: Vec<usize>,
    /// Items in ordinal order.
    pub items: Vec<Item>,
    pub connects: Vec<Connect>,
    pub arrays: Vec<Array>,
    /// `#X declare` records.
    pub declares: Vec<usize>,
    /// The last `#X coords` record.
    pub coords: Option<usize>,
    /// `#X f N` records.
    pub widths: Vec<usize>,
    /// Child canvases in the order of their `#X restore`.
    pub children: Vec<CanvasId>,
}

/// A parsed `.pd` file: records + canvas tree + diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct PdFile {
    pub path: String,
    pub src: String,
    pub records: Vec<Rec>,
    /// `canvases[0]` is the root (when there is one), then DFS pre-order (header order).
    pub canvases: Vec<Canvas>,
    /// Lexer + tree diagnostics, in source order.
    pub diags: Vec<Diag>,
}

fn diag(sev: Severity, pos: Pos, code: &'static str, message: String) -> Diag {
    Diag {
        severity: sev,
        pos,
        code,
        message,
    }
}

fn num(t: Option<&Token>) -> Option<f64> {
    match t.map(|t| &t.kind) {
        Some(Kind::Float(v)) => Some(*v),
        _ => None,
    }
}

impl PdFile {
    /// Build the tree. Never panics, never fails: problems are [`PdFile::diags`].
    pub fn parse(path: &str, text: &str) -> PdFile {
        let src = text.as_bytes();
        let (lrecs, mut diags) = pdlex::lex_records(src);
        let mut records: Vec<Rec> = Vec::with_capacity(lrecs.len());
        let mut canvases: Vec<Canvas> = Vec::new();
        let mut stack: Vec<CanvasId> = Vec::new();
        for (ri, lr) in lrecs.into_iter().enumerate() {
            let mut rec = Rec {
                atoms: lr.atoms,
                width: lr.width,
                start: lr.start,
                end: lr.end,
                terminated: lr.terminated,
                canvas: stack.last().copied(),
                role: Role::Plain,
            };
            let w = |i: usize| rec.atoms.get(i).map(|t| t.text.clone());
            let (w0, w1) = (w(0), w(1));
            let pos = rec.start;
            if rec.atoms.is_empty() {
                // an empty record (lexer warned); it belongs to the open canvas
            } else if w0.as_deref() == Some("#N") && w1.as_deref() == Some("canvas") {
                let cid = canvases.len();
                let parent = stack.last().copied();
                canvases.push(Canvas {
                    id: cid,
                    header: ri,
                    restore: None,
                    depth: stack.len() as u32 + 1,
                    parent,
                    kind: if parent.is_none() {
                        CanvasKind::Root
                    } else {
                        CanvasKind::Unclosed
                    },
                    records: Vec::new(),
                    items: Vec::new(),
                    connects: Vec::new(),
                    arrays: Vec::new(),
                    declares: Vec::new(),
                    coords: None,
                    widths: Vec::new(),
                    children: Vec::new(),
                });
                stack.push(cid);
                rec.canvas = Some(cid);
                rec.role = Role::Header(cid);
            } else if stack.is_empty() {
                diags.push(diag(
                    Severity::Error,
                    pos,
                    "record-before-canvas",
                    "record before the opening `#N canvas`".to_string(),
                ));
            } else if w0.as_deref() == Some("#N") {
                diags.push(diag(
                    Severity::Error,
                    pos,
                    "unsupported-chunk",
                    format!(
                        "unsupported `#N {}` chunk (only `#N canvas` is a Pd patch chunk)",
                        w1.unwrap_or_default()
                    ),
                ));
            } else if w0.as_deref() == Some("#X") {
                let cur = *stack.last().expect("open canvas");
                match w1.as_deref() {
                    None => diags.push(diag(
                        Severity::Error,
                        pos,
                        "bad-record",
                        "`#X` record with no selector".to_string(),
                    )),
                    Some("restore") => {
                        if stack.len() < 2 {
                            rec.role = Role::UnmatchedRestore;
                            diags.push(diag(
                                Severity::Error,
                                pos,
                                "restore-mismatch",
                                "`#X restore` closes no open sub-canvas (canvas nesting mismatch: \
                                 one `#X restore` too many)"
                                    .to_string(),
                            ));
                        } else {
                            let child = stack.pop().expect("child");
                            let parent = *stack.last().expect("parent");
                            let kind = match w(4).as_deref() {
                                Some("pd") if w(5).as_deref() == Some("@hv_obj") => {
                                    CanvasKind::HvObj {
                                        ty: w(6),
                                        args: rec.atoms.iter().skip(7).cloned().collect(),
                                    }
                                }
                                Some("pd") => CanvasKind::Subpatch { name: w(5) },
                                Some("graph") => CanvasKind::Graph,
                                _ => CanvasKind::OtherRestore { word: w(4) },
                            };
                            canvases[child].kind = kind;
                            canvases[child].restore = Some(ri);
                            canvases[parent].children.push(child);
                            let ord = canvases[parent].items.len();
                            canvases[parent].items.push(Item {
                                ordinal: ord,
                                rec: ri,
                                pos,
                                x: num(rec.atoms.get(2)),
                                y: num(rec.atoms.get(3)),
                                width: rec.width,
                                kind: ItemKind::Sub(child),
                            });
                            rec.canvas = Some(parent);
                            rec.role = Role::Restore(child);
                        }
                    }
                    Some(sel @ ("obj" | "msg" | "text" | "floatatom" | "symbolatom")) => {
                        if rec.atoms.len() < 4 {
                            diags.push(diag(
                                Severity::Error,
                                pos,
                                "missing-xy",
                                format!("`#X {}` record is missing its x / y position", sel),
                            ));
                        }
                        let body: Vec<Token> = rec.atoms.iter().skip(4).cloned().collect();
                        let kind = match sel {
                            "obj" => ItemKind::Obj {
                                class: rec.atoms.get(4).cloned(),
                                args: rec.atoms.iter().skip(5).cloned().collect(),
                            },
                            "msg" => ItemKind::Msg { atoms: body },
                            "text" => ItemKind::Text { atoms: body },
                            "floatatom" => ItemKind::FloatAtom { atoms: body },
                            _ => ItemKind::SymbolAtom { atoms: body },
                        };
                        let c = &mut canvases[cur];
                        let ord = c.items.len();
                        c.items.push(Item {
                            ordinal: ord,
                            rec: ri,
                            pos,
                            x: num(rec.atoms.get(2)),
                            y: num(rec.atoms.get(3)),
                            width: rec.width,
                            kind,
                        });
                    }
                    Some("connect") => {
                        let f =
                            |i: usize| rec.atoms.get(i).and_then(|t| t.text.parse::<usize>().ok());
                        match (f(2), f(3), f(4), f(5)) {
                            (Some(src), Some(outlet), Some(dst), Some(inlet))
                                if rec.atoms.len() == 6 =>
                            {
                                canvases[cur].connects.push(Connect {
                                    rec: ri,
                                    pos,
                                    src,
                                    outlet,
                                    dst,
                                    inlet,
                                })
                            }
                            _ => diags.push(diag(
                                Severity::Error,
                                pos,
                                "bad-connect",
                                "`#X connect` needs exactly 4 non-negative integer fields \
                                 (src outlet dst inlet)"
                                    .to_string(),
                            )),
                        }
                    }
                    Some("array") => canvases[cur].arrays.push(Array {
                        rec: ri,
                        name: rec.atoms.get(2).cloned(),
                        size: num(rec.atoms.get(3)),
                        data: Vec::new(),
                    }),
                    Some("coords") => canvases[cur].coords = Some(ri),
                    Some("declare") => canvases[cur].declares.push(ri),
                    Some("f") => {
                        let c = &mut canvases[cur];
                        c.widths.push(ri);
                        let n = rec.text(2).and_then(|t| t.parse::<u32>().ok());
                        match (n, c.items.last_mut()) {
                            (Some(n), Some(it)) => it.width = Some(n),
                            _ => diags.push(diag(
                                Severity::Warning,
                                pos,
                                "orphan-width",
                                "`#X f N` with no preceding box (or no integer width)".to_string(),
                            )),
                        }
                    }
                    Some(sel) => diags.push(diag(
                        Severity::Error,
                        pos,
                        "unknown-record",
                        format!(
                            "don't know how to parse `#X {}` (hvcc: \"Don't know how to parse \
                             line\")",
                            sel
                        ),
                    )),
                }
            } else if w0.as_deref() == Some("#A") {
                let cur = *stack.last().expect("open canvas");
                match canvases[cur].arrays.last_mut() {
                    Some(a) => a.data.push(ri),
                    None => diags.push(diag(
                        Severity::Warning,
                        pos,
                        "orphan-array-data",
                        "`#A` data row with no `#X array` before it in its canvas".to_string(),
                    )),
                }
            } else {
                diags.push(diag(
                    Severity::Error,
                    pos,
                    "unknown-chunk",
                    format!(
                        "unrecognised chunk `{}` (a Pd record starts with `#N`, `#X` or `#A`)",
                        w0.unwrap_or_default()
                    ),
                ));
            }
            if let Some(c) = rec.canvas {
                canvases[c].records.push(ri);
            }
            records.push(rec);
        }
        if canvases.is_empty() {
            diags.push(diag(
                Severity::Error,
                Pos {
                    offset: 0,
                    line: 1,
                    col: 1,
                },
                "no-canvas",
                "no `#N canvas` record (not a Pd patch)".to_string(),
            ));
        }
        for &c in stack.iter().skip(1) {
            diags.push(diag(
                Severity::Error,
                records[canvases[c].header].start,
                "unclosed-canvas",
                "sub-canvas opened here is never closed by `#X restore` (canvas nesting mismatch)"
                    .to_string(),
            ));
        }
        for c in &canvases {
            let n = c.items.len();
            for k in &c.connects {
                for (what, v) in [("source", k.src), ("destination", k.dst)] {
                    if v >= n {
                        diags.push(diag(
                            Severity::Error,
                            k.pos,
                            "connect-range",
                            format!(
                                "`#X connect` {} {} does not exist: its canvas has {} object(s)",
                                what, v, n
                            ),
                        ));
                    }
                }
            }
        }
        diags.sort_by_key(|d| d.pos.offset);
        PdFile {
            path: path.to_string(),
            src: text.to_string(),
            records,
            canvases,
            diags,
        }
    }

    /// The error diagnostics (warnings excluded).
    pub fn errors(&self) -> impl Iterator<Item = &Diag> {
        self.diags.iter().filter(|d| d.severity == Severity::Error)
    }

    /// `Ok` iff the file has no error diagnostic; else every error, clang-rendered.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let e: Vec<String> = self.errors().map(|d| d.render(&self.path)).collect();
        if e.is_empty() {
            Ok(())
        } else {
            Err(e)
        }
    }

    /// The item with `ordinal` in canvas `c`.
    pub fn item(&self, c: CanvasId, ordinal: usize) -> Option<&Item> {
        self.canvases.get(c).and_then(|c| c.items.get(ordinal))
    }

    /// The raw source text of record `ri`.
    pub fn raw(&self, ri: usize) -> &str {
        let r = &self.records[ri];
        &self.src[r.start.offset..r.end]
    }

    /// Build a [`Patch`] from the tree under a compatibility profile.
    pub fn to_patch(&self, compat: Compat) -> Result<Patch, ParseError> {
        match compat {
            Compat::Pdparse | Compat::Hvcc => legacy::to_patch(self, compat),
        }
    }
}

/// The `Patch` a tree is lowered to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compat {
    /// Exactly what `pdparse::parse_patch` returns today, D1–D3 included (DESIGN §2.5 / §2.6).
    Pdparse,
    /// hvcc's reading (cycle 47, B-OP3 S4): D1 fixed — `#X declare` / `#X f` take NO node
    /// ordinal (they count as ignored records, like `#X coords`); D2 fixed — an escaped space
    /// keeps ONE atom (`bladie\ @hv_table` → `bladie @hv_table`, hvcc `split_line`). Everything
    /// else (raw escapes, the `, f N` rule, D3's flat parse of a non-flattenable multi-canvas
    /// file, the control `pd` flattening, error texts) is `Pdparse`'s, unchanged.
    Hvcc,
}

/// Free-function form of [`PdFile::to_patch`].
pub fn to_patch(f: &PdFile, compat: Compat) -> Result<Patch, ParseError> {
    f.to_patch(compat)
}

/// The compatibility profile the `pdlang` binary ships with: hvcc's reading (cycle 47, S4 — D1 and
/// D2 fixed; S3 shipped `Compat::Pdparse`).
pub const PRODUCTION: Compat = Compat::Hvcc;

/// THE front end of the `pdlang` binary: parse `text` (read from `path`, used for positions)
/// into the canvas tree and lower it to a [`Patch`] under [`PRODUCTION`]. A rejected file returns
/// the same [`ParseError`] (record number + reason) `pdparse::parse_patch` returns for it (the D1 /
/// D2 fixes change no accept / reject: measured by the corpus driver).
pub fn parse_patch_file(path: &str, text: &str) -> Result<Patch, ParseError> {
    PdFile::parse(path, text).to_patch(PRODUCTION)
}

/// Every `#X obj` box (any canvas) whose class resolves to a USER abstraction under hvcc's search
/// order step 1 (DESIGN-parser §2.3, `[H4] [H9]`): `CLASS.pd` in the patch's own directory, then in
/// each root-canvas `#X declare -path DIR` (relative to that directory), last declared first. hvcc
/// would load that file (it shadows every built-in); pdlang does not load abstractions yet (B-OP3
/// S6), so the binary must REFUSE such a patch instead of lowering the box as a built-in or dropping
/// it. Cycle 47: S4's D1 fix made `test-loadbang` (a `declare -path abs` + an unconnected
/// `abs_loadbang`) lowerable, and it then printed only `main: bang` (golden: `abs: bang` first) —
/// this guard restores the refusal. A `$`-class is skipped (S6 resolves it). Positioned errors,
/// clang form via [`Diag::render`].
pub fn user_abstractions(f: &PdFile) -> Vec<Diag> {
    let dir = std::path::Path::new(&f.path)
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    let mut dirs: Vec<(std::path::PathBuf, Option<String>)> = Vec::new();
    if let Some(root) = f.canvases.first() {
        for &ri in &root.declares {
            let r = &f.records[ri];
            if r.text(2) == Some("-path") {
                if let Some(d) = r.text(3) {
                    dirs.push((dir.join(d), Some(d.to_string())));
                }
            }
        }
    }
    dirs.reverse(); // hvcc: `reversed(self.search_paths)` after the local dir
    dirs.insert(0, (dir.clone(), None));
    let mut out = Vec::new();
    for c in &f.canvases {
        for it in &c.items {
            let class = match &it.kind {
                ItemKind::Obj { class: Some(t), .. } => &t.text,
                _ => continue,
            };
            if class.is_empty() || class.contains('$') {
                continue;
            }
            let hit = dirs
                .iter()
                .find(|(d, _)| d.join(format!("{}.pd", class)).is_file());
            if let Some((d, via)) = hit {
                let file = d.join(format!("{}.pd", class));
                out.push(diag(
                    Severity::Error,
                    it.pos,
                    "user-abstraction",
                    format!(
                        "object class `{}` resolves to the user abstraction `{}`{} (hvcc loads it, \
                         shadowing any built-in); pdlang does not support abstractions yet",
                        class,
                        file.display(),
                        match via {
                            Some(p) => format!(" (found via `#X declare -path {}`)", p),
                            None => " (the patch's own directory)".to_string(),
                        }
                    ),
                ));
            }
        }
    }
    out
}

/// The `Compat::Pdparse` lowering: the tree's records and canvas structure, pdparse's legacy
/// record view, ordinal rule and flattening (moved from `pdparse.rs` unchanged).
mod legacy {
    use super::*;

    /// pdparse's `strip_width` (hvcc `RE_WIDTH = r", f \d+$"` on the record text).
    fn strip_width(seg: &str) -> &str {
        if let Some(pos) = seg.rfind(", f ") {
            let tail = &seg[pos + 4..];
            if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
                return &seg[..pos];
            }
        }
        seg
    }

    /// pdparse's `split_records` (a `;` preceded by a backslash byte does not end a record).
    fn split_records(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let b = text.as_bytes();
        let mut start = 0;
        for (i, &c) in b.iter().enumerate() {
            if c == b';' && !(i > 0 && b[i - 1] == b'\\') {
                out.push(&text[start..i]);
                start = i + 1;
            }
        }
        out.push(&text[start..]);
        out
    }

    /// Records that take NO node ordinal. pdparse: `#X coords` / `#X array`; hvcc (D1 fixed,
    /// `hvcc_quotes.txt` [Q9]): also `#X declare` and `#X f`.
    fn is_non_node_x_record(selector: &str, compat: Compat) -> bool {
        match compat {
            Compat::Pdparse => matches!(selector, "coords" | "array"),
            Compat::Hvcc => matches!(selector, "coords" | "array" | "declare" | "f"),
        }
    }

    /// A record's atoms. pdparse: Rust `split_whitespace` (D2: an escaped space splits). hvcc
    /// (`split_line`, [Q1] [Q2]): split only on NON-escaped whitespace, then `\ ` -> ` `, so
    /// `bladie\ @hv_table` is ONE atom `bladie @hv_table`. A backslash escapes the next char (kept
    /// raw: `\$1`, `\,` stay as pdparse keeps them); only the escaped space is unescaped, as hvcc.
    fn split_atoms(seg: &str, compat: Compat) -> Vec<String> {
        match compat {
            Compat::Pdparse => seg.split_whitespace().map(str::to_string).collect(),
            Compat::Hvcc => {
                let mut out = Vec::new();
                let mut start: Option<usize> = None;
                let mut esc = false;
                for (i, c) in seg.char_indices() {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        start.get_or_insert(i);
                        esc = true;
                    } else if c.is_whitespace() {
                        if let Some(s0) = start.take() {
                            out.push(seg[s0..i].replace("\\ ", " "));
                        }
                    } else {
                        start.get_or_insert(i);
                    }
                }
                if let Some(s0) = start {
                    out.push(seg[s0..].replace("\\ ", " "));
                }
                out
            }
        }
    }

    pub(super) fn to_patch(f: &PdFile, compat: Compat) -> Result<Patch, ParseError> {
        let raws: Vec<&str> = (0..f.records.len()).map(|i| f.raw(i)).collect();
        let canvases = raws
            .iter()
            .filter(|r| r.trim().starts_with("#N canvas"))
            .count();
        if canvases >= 2 {
            if let Some(p) = nested(f, &raws, compat)? {
                return Ok(p);
            }
        }
        parse_flat_segs(
            raws.iter().enumerate().map(|(i, r)| (i + 1, *r)),
            false,
            compat,
        )
    }

    /// One canvas while flattening (pdparse's `Frame`), built from a tree canvas.
    struct Frame {
        recs: Vec<String>,
        meta: Vec<(i64, usize)>,
        kids: Vec<usize>,
        depth: u32,
        flattenable: bool,
        opaque: bool,
    }

    /// pdparse's `parse_nested`, with the canvas stack replaced by the tree's ownership.
    fn nested(f: &PdFile, raws: &[&str], compat: Compat) -> Result<Option<Patch>, ParseError> {
        let mut frames: Vec<Frame> = f
            .canvases
            .iter()
            .map(|c| Frame {
                recs: Vec::new(),
                meta: Vec::new(),
                kids: Vec::new(),
                depth: c.depth,
                flattenable: true,
                opaque: false,
            })
            .collect();
        let mut serial = 0usize;
        for (ri, rec) in f.records.iter().enumerate() {
            let seg = strip_width(raws[ri].trim());
            if seg.is_empty() {
                continue;
            }
            let owned = split_atoms(seg, compat);
            let toks: Vec<&str> = owned.iter().map(String::as_str).collect();
            let lhead = toks.first() == Some(&"#N") && toks.get(1) == Some(&"canvas");
            let lrest = toks.first() == Some(&"#X") && toks.get(1) == Some(&"restore");
            let thead = matches!(rec.role, Role::Header(_));
            let trest = matches!(rec.role, Role::Restore(_) | Role::UnmatchedRestore);
            if lhead != thead || lrest != trest {
                return Err(ParseError {
                    record: ri + 1,
                    reason: "pdtree Compat::Pdparse: pdparse's raw keyword view and Pd's token \
                             view disagree on this record's `#N canvas` / `#X restore`"
                        .to_string(),
                });
            }
            if let Role::Header(c) = rec.role {
                frames[c].recs.push(seg.to_string());
                continue;
            }
            let owner_rec = match rec.canvas {
                Some(c) => c,
                None => return Ok(None),
            };
            let cur = match rec.role {
                Role::UnmatchedRestore => return Ok(None),
                Role::Restore(child) => {
                    let parent = owner_rec;
                    if toks.get(4) != Some(&"pd") {
                        return Ok(None);
                    }
                    if toks.get(5) == Some(&"@hv_obj") {
                        let known = toks
                            .get(6)
                            .map(|t| pdparse::HV_OBJ_COLLAPSED.contains(t))
                            .unwrap_or(false);
                        if !known || toks.len() != 7 || !frames[child].kids.is_empty() {
                            return Ok(None);
                        }
                        frames[child].opaque = true;
                    } else {
                        frames[parent].kids.push(child);
                    }
                    child
                }
                _ => owner_rec,
            };
            let fr = &mut frames[cur];
            if toks.first() == Some(&"#X") {
                match toks.get(1).copied() {
                    Some("connect") => {}
                    Some(sel @ ("declare" | "f")) if is_non_node_x_record(sel, compat) => {}
                    Some("coords") | Some("array") => {
                        if fr.depth > 1 {
                            fr.flattenable = false;
                        }
                    }
                    _ => {
                        if toks.get(1) == Some(&"obj")
                            && toks.get(4).map(|c| c.ends_with('~')).unwrap_or(false)
                        {
                            fr.flattenable = false;
                        }
                        let x = toks.get(2).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
                        fr.meta.push((x, serial));
                        serial += 1;
                    }
                }
            } else if toks.first() == Some(&"#A") && fr.depth > 1 {
                fr.flattenable = false;
            }
            if owner_rec != cur {
                let m = frames[cur].meta.pop().expect("restore meta");
                frames[owner_rec].meta.push(m);
            }
            frames[owner_rec].recs.push(seg.to_string());
        }
        let unclosed = f
            .canvases
            .iter()
            .any(|c| c.parent.is_some() && c.restore.is_none());
        if frames.is_empty() || unclosed || frames.iter().any(|fr| !fr.opaque && !fr.flattenable) {
            return Ok(None);
        }
        let mut next_base = 0usize;
        Ok(Some(flatten_frame(&frames, 0, 0, &mut next_base, compat)?))
    }

    /// pdparse's `flatten_frame`, unchanged.
    fn flatten_frame(
        frames: &[Frame],
        fi: usize,
        base: usize,
        next_base: &mut usize,
        compat: Compat,
    ) -> Result<Patch, ParseError> {
        let f = &frames[fi];
        let text = f.recs.join(";\n") + ";\n";
        let local = parse_flat_segs(
            split_records(&text)
                .into_iter()
                .enumerate()
                .map(|(i, r)| (i + 1, r)),
            true,
            compat,
        )?;
        let g = |i: usize| base + i;
        let mut out = Patch {
            ignored_records: local.ignored_records,
            ..Patch::default()
        };
        for n in &local.nodes {
            let mut m = n.clone();
            m.index = g(n.index);
            out.nodes.push(m);
            if let Some((_, s)) = f.meta.get(n.index) {
                out.nesting.insert(g(n.index), (f.depth, *s));
            }
        }
        for (i, p, t) in &local.nonfinite_args {
            out.nonfinite_args.push((g(*i), *p, t.clone()));
        }
        let mut edges: Vec<Edge> = local
            .edges
            .iter()
            .map(|e| Edge {
                src_node: g(e.src_node),
                src_outlet: e.src_outlet,
                dst_node: g(e.dst_node),
                dst_inlet: e.dst_inlet,
            })
            .collect();
        let restores: Vec<usize> = local
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Placeholder && n.name == "restore")
            .map(|n| g(n.index))
            .collect();
        for (r_node, &child) in restores.iter().zip(f.kids.iter()) {
            *next_base += 1;
            let cbase = pdparse::SUB_BASE * *next_base;
            let cp = flatten_frame(frames, child, cbase, next_base, compat)?;
            let lets = |name: &str| -> Vec<usize> {
                let mut v: Vec<(i64, usize)> = cp
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.kind == NodeKind::Object
                            && n.name == name
                            && n.index >= cbase
                            && n.index < cbase + pdparse::SUB_BASE
                    })
                    .map(|n| (frames[child].meta[n.index - cbase].0, n.index))
                    .collect();
                v.sort_by_key(|p| p.0);
                v.into_iter().map(|p| p.1).collect()
            };
            let inlets = lets("inlet");
            let outlets = lets("outlet");
            let out_of = |j: usize| -> Vec<(usize, usize)> {
                edges
                    .iter()
                    .filter(|e| e.src_node == *r_node && e.src_outlet == j)
                    .map(|e| (e.dst_node, e.dst_inlet))
                    .collect()
            };
            let expand_dst = |d: usize, di: usize| -> Vec<(usize, usize)> {
                match outlets.iter().position(|&o| o == d) {
                    Some(j) => out_of(j),
                    None => vec![(d, di)],
                }
            };
            let mut child_edges: Vec<Edge> = Vec::new();
            for e in &cp.edges {
                if inlets.contains(&e.src_node) {
                    continue;
                }
                for (d, di) in expand_dst(e.dst_node, e.dst_inlet) {
                    child_edges.push(Edge {
                        src_node: e.src_node,
                        src_outlet: e.src_outlet,
                        dst_node: d,
                        dst_inlet: di,
                    });
                }
            }
            let mut new_edges: Vec<Edge> = Vec::new();
            for e in &edges {
                if e.src_node == *r_node {
                    continue;
                }
                if e.dst_node == *r_node {
                    if let Some(&il) = inlets.get(e.dst_inlet) {
                        for ce in cp.edges.iter().filter(|c| c.src_node == il) {
                            for (d, di) in expand_dst(ce.dst_node, ce.dst_inlet) {
                                new_edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: d,
                                    dst_inlet: di,
                                });
                            }
                        }
                    }
                    continue;
                }
                new_edges.push(e.clone());
            }
            new_edges.extend(child_edges);
            edges = new_edges;
            let drop: Vec<usize> = inlets.iter().chain(outlets.iter()).copied().collect();
            out.nodes
                .extend(cp.nodes.into_iter().filter(|n| !drop.contains(&n.index)));
            out.nesting.extend(cp.nesting);
            out.nonfinite_args.extend(cp.nonfinite_args);
            out.ignored_records += cp.ignored_records;
        }
        out.edges = edges;
        Ok(out)
    }

    /// pdparse's `parse_flat_opts` over (record number, raw record text) pairs.
    fn parse_flat_segs<'a>(
        segs: impl Iterator<Item = (usize, &'a str)>,
        nested: bool,
        compat: Compat,
    ) -> Result<Patch, ParseError> {
        let mut patch = Patch::default();
        let mut node_index: usize = 0;
        let mut saw_canvas = false;
        for (record, raw) in segs {
            let seg = strip_width(raw.trim());
            if seg.is_empty() {
                continue;
            }
            let owned = split_atoms(seg, compat);
            let toks: Vec<&str> = owned.iter().map(String::as_str).collect();
            if toks.is_empty() {
                continue;
            }
            match toks[0] {
                "#N" => {
                    if toks.get(1) != Some(&"canvas") {
                        return Err(ParseError {
                            record,
                            reason: format!(
                                "unsupported #N chunk `{}` (only `#N canvas` handled)",
                                toks.get(1).copied().unwrap_or("")
                            ),
                        });
                    }
                    saw_canvas = true;
                }
                "#X" => {
                    if !saw_canvas {
                        return Err(ParseError {
                            record,
                            reason: "record before the opening `#N canvas`".to_string(),
                        });
                    }
                    let selector = match toks.get(1).copied() {
                        Some(s) => s,
                        None => {
                            return Err(ParseError {
                                record,
                                reason: "`#X` record with no selector".to_string(),
                            });
                        }
                    };
                    match selector {
                        "obj" => {
                            if toks.len() < 4 {
                                return Err(ParseError {
                                    record,
                                    reason: "`#X obj` missing x/y".to_string(),
                                });
                            }
                            let name = toks.get(4).copied().unwrap_or("").to_string();
                            if toks.len() > 5 {
                                for (pos, t) in toks[5..].iter().enumerate() {
                                    if pdparse::is_nonfinite_text(t) {
                                        patch.nonfinite_args.push((
                                            node_index,
                                            pos,
                                            (*t).to_string(),
                                        ));
                                    }
                                }
                            }
                            let args = if toks.len() > 5 {
                                toks[5..]
                                    .iter()
                                    .map(|t| match t.parse::<f64>() {
                                        Ok(n) => Arg::Num(n),
                                        Err(_) => Arg::Sym((*t).to_string()),
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            let body = if (name == "dac~" || name == "print") && toks.len() > 5 {
                                toks[5..].iter().map(|t| (*t).to_string()).collect()
                            } else {
                                Vec::new()
                            };
                            patch.nodes.push(Node {
                                index: node_index,
                                kind: NodeKind::Object,
                                name,
                                args,
                                body,
                            });
                            node_index += 1;
                        }
                        "connect" => {
                            if toks.len() < 6 {
                                return Err(ParseError {
                                    record,
                                    reason: "`#X connect` needs 4 integer fields".to_string(),
                                });
                            }
                            let parse_idx = |t: &str, what: &str| -> Result<usize, ParseError> {
                                t.parse::<usize>().map_err(|_| ParseError {
                                    record,
                                    reason: format!(
                                        "`#X connect` {} `{}` is not an integer",
                                        what, t
                                    ),
                                })
                            };
                            let src_node = parse_idx(toks[2], "src-node")?;
                            let src_outlet = parse_idx(toks[3], "src-outlet")?;
                            let dst_node = parse_idx(toks[4], "dst-node")?;
                            let dst_inlet = parse_idx(toks[5], "dst-inlet")?;
                            patch.edges.push(Edge {
                                src_node,
                                src_outlet,
                                dst_node,
                                dst_inlet,
                            });
                        }
                        other if is_non_node_x_record(other, compat) => {
                            patch.ignored_records += 1;
                        }
                        "restore"
                            if nested
                                && toks.len() == 7
                                && toks[4] == "pd"
                                && toks[5] == "@hv_obj"
                                && pdparse::HV_OBJ_COLLAPSED.contains(&toks[6]) =>
                        {
                            patch.nodes.push(Node {
                                index: node_index,
                                kind: NodeKind::Object,
                                name: format!("@hv_obj {}", toks[6]),
                                args: Vec::new(),
                                body: Vec::new(),
                            });
                            node_index += 1;
                        }
                        other => {
                            patch.nodes.push(Node {
                                index: node_index,
                                kind: NodeKind::Placeholder,
                                name: other.to_string(),
                                args: Vec::new(),
                                body: if other == "msg" {
                                    toks.iter().skip(4).map(|t| (*t).to_string()).collect()
                                } else {
                                    Vec::new()
                                },
                            });
                            node_index += 1;
                        }
                    }
                }
                "#A" => {
                    patch.ignored_records += 1;
                }
                other => {
                    return Err(ParseError {
                        record,
                        reason: format!("unrecognised chunk type `{}`", other),
                    });
                }
            }
        }
        if !saw_canvas {
            return Err(ParseError {
                record: 0,
                reason: "no `#N canvas` record (not a Pd patch)".to_string(),
            });
        }
        Ok(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn tree(s: &str) -> PdFile {
        PdFile::parse("t.pd", s)
    }

    /// `to_patch(Compat::Pdparse) == parse_patch`, accept and reject alike.
    fn same(s: &str) {
        let t = tree(s).to_patch(Compat::Pdparse);
        let p = pdparse::parse_patch(s);
        assert_eq!(t, p, "to_patch != parse_patch for:\n{}", s);
    }

    fn codes(f: &PdFile) -> Vec<&'static str> {
        f.diags.iter().map(|d| d.code).collect()
    }

    fn class(it: &Item) -> String {
        match &it.kind {
            ItemKind::Obj { class, .. } => {
                class.as_ref().map(|t| t.text.clone()).unwrap_or_default()
            }
            ItemKind::Sub(c) => format!("sub{}", c),
            ItemKind::Msg { .. } => "msg".into(),
            ItemKind::Text { .. } => "text".into(),
            ItemKind::FloatAtom { .. } => "floatatom".into(),
            ItemKind::SymbolAtom { .. } => "symbolatom".into(),
        }
    }

    const NEST3: &str = "#N canvas 0 0 400 300 10;\n\
        #X obj 10 10 loadbang;\n\
        #N canvas 0 0 200 200 outer 0;\n\
        #X obj 5 5 inlet;\n\
        #N canvas 0 0 100 100 inner 0;\n\
        #X obj 1 1 inlet;\n\
        #X obj 1 30 print deep;\n\
        #X connect 0 0 1 0;\n\
        #X restore 5 40 pd inner;\n\
        #X connect 0 0 1 0;\n\
        #X restore 10 40 pd outer;\n\
        #X connect 0 0 1 0;\n";

    /// Nesting depth 3: depths, parents, kinds, per-canvas ordinals, connects per canvas.
    #[test]
    fn nesting_depth_three() {
        let f = tree(NEST3);
        assert!(f.check().is_ok(), "{:?}", f.check());
        assert_eq!(f.canvases.len(), 3);
        let d: Vec<u32> = f.canvases.iter().map(|c| c.depth).collect();
        assert_eq!(d, vec![1, 2, 3]);
        assert_eq!(f.canvases[2].parent, Some(1));
        assert_eq!(f.canvases[1].parent, Some(0));
        assert_eq!(
            f.canvases[2].kind,
            CanvasKind::Subpatch {
                name: Some("inner".into())
            }
        );
        let names = |c: usize| f.canvases[c].items.iter().map(class).collect::<Vec<_>>();
        assert_eq!(names(0), vec!["loadbang", "sub1"]);
        assert_eq!(names(1), vec!["inlet", "sub2"]);
        assert_eq!(names(2), vec!["inlet", "print"]);
        for c in 0..3 {
            assert_eq!(f.canvases[c].connects.len(), 1, "one connect per canvas");
            let k = &f.canvases[c].connects[0];
            assert_eq!((k.src, k.dst), (0, 1));
        }
        assert_eq!(f.canvases[0].children, vec![1]);
        assert_eq!(f.canvases[1].children, vec![2]);
        // restores belong to the parent; headers to their own canvas
        assert_eq!(f.records[f.canvases[2].restore.unwrap()].canvas, Some(1));
        assert_eq!(f.records[f.canvases[2].header].canvas, Some(2));
        same(NEST3);
    }

    /// `#X restore` mismatch (one too many) and an unclosed canvas: positioned errors, and the
    /// adapter still equals pdparse (which parses both flat).
    #[test]
    fn restore_mismatch_and_unclosed() {
        let extra = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X restore 0 0 pd x;\n";
        let f = tree(extra);
        assert_eq!(codes(&f), vec!["restore-mismatch"]);
        let e = f.check().unwrap_err();
        assert!(
            e[0].starts_with("t.pd:3:1: error: `#X restore` closes no open"),
            "{}",
            e[0]
        );
        same(extra);
        let open = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 s 0;\n\
                    #X obj 0 0 print;\n";
        let g = tree(open);
        assert_eq!(codes(&g), vec!["unclosed-canvas"]);
        assert_eq!(g.diags[0].pos.line, 3);
        assert_eq!(g.canvases[1].kind, CanvasKind::Unclosed);
        same(open);
        // a restore at depth 1 in a multi-canvas file, too
        let both = format!("{}#X restore 0 0 pd y;\n", NEST3);
        assert!(codes(&tree(&both)).contains(&"restore-mismatch"));
        same(&both);
    }

    /// Ordinals are PER CANVAS and the sub-canvas takes ONE ordinal in its parent, at its
    /// restore; non-ordinal records (`connect`, `coords`, `array`, `#A`, `declare`, `f`) take none.
    #[test]
    fn per_canvas_ordinals() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X text 0 0 hi;\n\
            #N canvas 0 0 1 1 (subpatch) 0;\n#X array a 4 float 2;\n#X coords 0 1 4 -1 200 140 1;\n\
            #A 0 1 2 3 4;\n#X restore 0 0 graph;\n#X msg 0 0 bang;\n#X floatatom 0 0 5 0 0 0 - - -;\n\
            #X symbolatom 0 0 10 0 0 0 - - -;\n#X obj 0 0;\n#X connect 0 0 4 0;\n";
        let f = tree(pd);
        assert!(f.check().is_ok(), "{:?}", f.check());
        let names: Vec<String> = f.canvases[0].items.iter().map(class).collect();
        assert_eq!(
            names,
            vec!["osc~", "text", "sub1", "msg", "floatatom", "symbolatom", ""]
        );
        let ords: Vec<usize> = f.canvases[0].items.iter().map(|i| i.ordinal).collect();
        assert_eq!(ords, vec![0, 1, 2, 3, 4, 5, 6]);
        assert!(f.canvases[1].items.is_empty());
        assert_eq!(f.canvases[1].kind, CanvasKind::Graph);
        assert_eq!(f.canvases[1].arrays.len(), 1);
        assert_eq!(f.canvases[1].arrays[0].data.len(), 1);
        assert!(f.canvases[1].coords.is_some());
        assert_eq!(class(f.item(0, 4).unwrap()), "floatatom");
        same(pd);
    }

    /// D1 reproduced: a `#X declare` before an object takes NO ordinal in the tree (hvcc), but
    /// one in `Compat::Pdparse` (pdparse), so the same connect reaches different boxes.
    #[test]
    fn d1_declare_ordinal_reproduced() {
        let pd = "#N canvas 0 0 1 1 10;\n#X declare -path abs;\n#X msg 0 0 bang;\n\
            #X obj 0 0 print;\n#X connect 1 0 2 0;\n#X f 12;\n";
        let f = tree(pd);
        assert_eq!(f.canvases[0].declares.len(), 1);
        assert_eq!(f.canvases[0].widths.len(), 1);
        // tree: msg = 0, print = 1 -> `connect 1 0 2 0` names a box that does not exist
        assert_eq!(class(f.item(0, 0).unwrap()), "msg");
        assert_eq!(f.item(0, 1).unwrap().width, Some(12));
        assert_eq!(codes(&f), vec!["connect-range"]);
        let p = f.to_patch(Compat::Pdparse).unwrap();
        assert_eq!(p.nodes[0].name, "declare");
        assert_eq!(p.node(2).unwrap().name, "print");
        assert_eq!(p.nodes.len(), 4, "declare, msg, print, f");
        same(pd);
    }

    /// D2 reproduced: an escaped space is ONE atom in the tree, two args in `Compat::Pdparse`.
    #[test]
    fn d2_escaped_space_reproduced() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 table bladie\\ @hv_table 4;\n\
                  #X msg 0 0 a\\ b \\$1 \\, c;\n";
        let f = tree(pd);
        match &f.canvases[0].items[0].kind {
            ItemKind::Obj { args, .. } => {
                assert_eq!(args.len(), 2);
                assert_eq!(args[0].text, "bladie @hv_table");
            }
            k => panic!("{:?}", k),
        }
        let p = f.to_patch(Compat::Pdparse).unwrap();
        assert_eq!(
            p.nodes[0].args,
            vec![
                Arg::Sym("bladie\\".into()),
                Arg::Sym("@hv_table".into()),
                Arg::Num(4.0)
            ]
        );
        assert_eq!(p.nodes[1].body, vec!["a\\", "b", "\\$1", "\\,", "c"]);
        same(pd);
    }

    /// S4 D1 fixed: under `Compat::Hvcc` a `#X declare` and an `#X f` before boxes take NO
    /// ordinal, so each `#X connect` reaches the box hvcc wires (Pdparse: the shifted one).
    #[test]
    fn s4_hvcc_d1_declare_and_f_take_no_ordinal() {
        let pd = "#N canvas 0 0 1 1 10;\n#X declare -path abs;\n#X obj 0 0 loadbang;\n\
            #X f 12;\n#X msg 0 0 bang;\n#X obj 0 0 print x;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let f = tree(pd);
        let h = f.to_patch(Compat::Hvcc).unwrap();
        let names: Vec<&str> = h.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["loadbang", "msg", "print"]);
        let ends = |p: &Patch| -> Vec<(String, String)> {
            p.edges
                .iter()
                .map(|e| {
                    (
                        p.node(e.src_node).unwrap().name.clone(),
                        p.node(e.dst_node).unwrap().name.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(
            ends(&h),
            vec![
                ("loadbang".into(), "msg".into()),
                ("msg".into(), "print".into())
            ]
        );
        assert_eq!(h.ignored_records, 2, "declare + f are ignored records");
        // the tree's own (hvcc) ordinals agree; Pdparse reproduces D1 (declare -> loadbang)
        assert_eq!(class(f.item(0, 1).unwrap()), "msg");
        let p = f.to_patch(Compat::Pdparse).unwrap();
        assert_eq!(p.nodes.len(), 5);
        assert_eq!(ends(&p)[0], ("declare".to_string(), "loadbang".to_string()));
        // inside a flattened control sub-patch, and an `#X f` after its restore (test-subpatch)
        let sub = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 s 0;\n\
            #X declare -path abs;\n#X obj 0 0 inlet;\n#X obj 0 9 print in;\n#X connect 0 0 1 0;\n\
            #X restore 0 9 pd s;\n#X f 20;\n#X msg 0 0 bang;\n#X connect 0 0 1 0;\n#X connect 2 0 1 0;\n";
        let h = tree(sub).to_patch(Compat::Hvcc).unwrap();
        assert!(h.nodes.iter().all(|n| n.name != "declare" && n.name != "f"));
        let mut e = ends(&h);
        e.sort();
        assert_eq!(
            e,
            vec![
                ("loadbang".to_string(), "print".to_string()),
                ("msg".to_string(), "print".to_string())
            ]
        );
    }

    /// The user-abstraction guard: a class with `CLASS.pd` in the patch dir or a root
    /// `declare -path` dir is reported (positioned); a `$`-class and a class with no file are not.
    #[test]
    fn user_abstraction_guard() {
        let base = std::env::var_os("KIROCREW_SCRATCH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdtree_abs_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("abs")).unwrap();
        std::fs::write(dir.join("abs/inner.pd"), "#N canvas 0 0 1 1 10;\n").unwrap();
        std::fs::write(dir.join("local.pd"), "#N canvas 0 0 1 1 10;\n").unwrap();
        let path = dir.join("p.pd");
        let path = path.to_str().unwrap();
        let pd = "#N canvas 0 0 1 1 10;\n#X declare -path abs;\n#X obj 0 0 loadbang;\n\
                  #X obj 0 0 inner;\n#X obj 0 0 local 3;\n#X obj 0 0 \\$1;\n#X obj 0 0 print;\n";
        let d = user_abstractions(&PdFile::parse(path, pd));
        let none = user_abstractions(&PdFile::parse(
            path,
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 inner;\n",
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let r: Vec<String> = d.iter().map(|x| x.render("p.pd")).collect();
        assert_eq!(r.len(), 2, "{:?}", r);
        assert!(r[0]
            .starts_with("p.pd:4:1: error: object class `inner` resolves to the user abstraction"));
        assert!(
            r[0].contains("found via `#X declare -path abs`"),
            "{}",
            r[0]
        );
        assert!(
            r[1].starts_with("p.pd:5:1: error: object class `local`"),
            "{}",
            r[1]
        );
        assert!(
            none.is_empty(),
            "no declare: abs/inner.pd is not on the search path"
        );
    }

    /// S4 D2 fixed: under `Compat::Hvcc` an escaped space keeps ONE atom, unescaped as hvcc's
    /// `split_line` does; every other escape stays raw, as in Pdparse.
    #[test]
    fn s4_hvcc_d2_escaped_space_is_one_atom() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 table bladie\\ @hv_table 4;\n\
                  #X msg 0 0 a\\ b \\$1 \\, c;\n";
        let h = tree(pd).to_patch(Compat::Hvcc).unwrap();
        assert_eq!(
            h.nodes[0].args,
            vec![Arg::Sym("bladie @hv_table".into()), Arg::Num(4.0)]
        );
        assert_eq!(h.nodes[1].body, vec!["a b", "\\$1", "\\,", "c"]);
        // a file with no D1 / D2 construct is identical under both profiles
        assert_eq!(
            tree(NEST3).to_patch(Compat::Hvcc),
            tree(NEST3).to_patch(Compat::Pdparse)
        );
    }

    /// Reject cases: `to_patch` returns pdparse's EXACT error (record number + text), flat and
    /// inside a flattened sub-patch (frame-local record numbers).
    #[test]
    fn reject_cases_equal_parse_patch() {
        let cases = [
            "#X obj 0 0 dac~;\n",
            "",
            "   \n",
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 dac~;\n#X connect 0 x 0 0;\n",
            "#N canvas 0 0 1 1 10;\n#X connect 0 0 0;\n",
            "#N canvas 0 0 1 1 10;\n#X obj 0;\n",
            "#N canvas 0 0 1 1 10;\n#X;\n",
            "#N canvas 0 0 1 1 10;\n#Z foo;\n",
            "#N struct x float y;\n#N canvas 0 0 1 1 10;\n",
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 s 0;\n\
             #X obj 0 0 inlet;\n#X obj 0 0 print;\n#X connect 0 0 9 y;\n#X restore 0 0 pd s;\n\
             #X connect 0 0 1 0;\n",
        ];
        for c in cases {
            let p = pdparse::parse_patch(c);
            assert!(p.is_err(), "case must be a reject: {:?}", c);
            same(c);
        }
        assert!(tree("#X obj 0 0 dac~;\n")
            .check()
            .unwrap_err()
            .iter()
            .any(|e| e.contains("record before the opening")));
        assert!(
            codes(&tree("#N canvas 0 0 1 1 10;\n#X connect 0 x 0 0;\n")).contains(&"bad-connect")
        );
        assert!(codes(&tree("#N canvas 0 0 1 1 10;\n#X bogus 1;\n")).contains(&"unknown-record"));
        assert!(codes(&tree("")).contains(&"no-canvas"));
    }

    /// S3 (cycle 47): the binary's entry point `parse_patch_file` == `parse_patch` on an accept
    /// case (a flattened control sub-patch) and on reject cases (same record number AND the
    /// same `Display` text `main.rs` prints after `PARSE FAILED: `). No D1 / D2 construct in them,
    /// so this holds under either profile; on a D1 file the entry point is `Compat::Hvcc` (S4).
    #[test]
    fn s3_entry_point_equals_parse_patch() {
        let accept = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 sub 0;\n\
            #X obj 0 0 inlet;\n#X obj 0 9 print sub;\n#X connect 0 0 1 0;\n#X restore 0 9 pd sub;\n\
            #X msg 0 0 1 2 \\, 3;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n";
        let p = parse_patch_file("a.pd", accept).expect("accepts");
        assert_eq!(Ok(p.clone()), pdparse::parse_patch(accept));
        assert!(p.nodes.iter().any(|n| n.name == "print"), "flattened");
        for rej in [
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 dac~;\n#X connect 0 x 0 0;\n",
            "#X obj 0 0 dac~;\n",
            "#N canvas 0 0 1 1 10;\n#Z foo;\n",
        ] {
            let a = parse_patch_file("r.pd", rej).unwrap_err();
            let b = pdparse::parse_patch(rej).unwrap_err();
            assert_eq!(a, b);
            assert_eq!(a.to_string(), b.to_string());
        }
        assert_eq!(PRODUCTION, Compat::Hvcc);
        let d1 =
            "#N canvas 0 0 1 1 10;\n#X declare -path a;\n#X obj 0 0 loadbang;\n#X obj 0 0 print;\n\
                  #X connect 0 0 1 0;\n";
        assert_eq!(
            parse_patch_file("d.pd", d1),
            tree(d1).to_patch(Compat::Hvcc)
        );
        assert_ne!(parse_patch_file("d.pd", d1), pdparse::parse_patch(d1));
    }

    /// The cycle-41 control flattening, the cycle-42 `@hv_obj` collapse and D3 (signal sub-patch
    /// parsed flat) reproduced, incl. the fixtures of pdparse's own unit tests.
    #[test]
    fn flattening_and_d3_reproduced() {
        let ctl = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 sub 0;\n\
            #X obj 50 0 inlet;\n#X obj 5 0 inlet;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n\
            #X restore 0 0 pd sub;\n#X obj 0 0 print Z;\n#X connect 0 0 1 1;\n#X connect 0 0 2 0;\n";
        assert!(!pdparse::parse_patch(ctl).unwrap().nesting.is_empty());
        same(ctl);
        let sig = ctl.replace("#X obj 0 0 print;", "#X obj 0 0 osc~;");
        assert!(
            pdparse::parse_patch(&sig).unwrap().nesting.is_empty(),
            "D3: flat"
        );
        assert_eq!(tree(&sig).canvases.len(), 2);
        same(&sig);
        let hv = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3.7;\n\
            #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 inlet;\n#X obj 0 0 outlet;\n#X connect 0 0 1 0;\n\
            #X restore 40 171 pd @hv_obj log2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        same(hv);
        same(&hv.replace("@hv_obj log2", "@hv_obj __exp"));
        same(&hv.replace("@hv_obj log2", "@hv_obj log2 3"));
        same(NEST3);
        same(&NEST3.replace("print deep", "print deep, f 9"));
        same("#N canvas 0 0 1 1 10;\n#X msg 0 0 hi \\; param 1;\n#X obj 0 0 print;\n");
        // pdparse's own top-level fixtures
        same(
            "#N canvas 643 316 211 81 10;\n#X obj 23 47 dac~;\n#X obj 23 21 osc~ 440;\n\
              #X obj 78 21 osc~ 880;\n#X connect 1 0 0 0;\n#X connect 2 0 0 1;\n",
        );
        same("#N canvas 0 0 1 1 10;\n#X obj 0 0 dac~;\n#X coords 0 1 1 0 20 20 1;\n");
        same(
            "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang, f 13;\n#X msg 0 0 inf nan;\n\
              #X obj 0 0 + inf;\n;\n",
        );
    }

    /// Diagnostics are clang-style with positions; the tree keeps record spans.
    #[test]
    fn positions_and_raw_spans() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 3 4 osc~ 440, f 7;\n  #X bogus;\n";
        let f = tree(pd);
        assert_eq!(f.raw(1), "#X obj 3 4 osc~ 440, f 7");
        let it = &f.canvases[0].items[0];
        assert_eq!(
            (it.pos.line, it.pos.col, it.x, it.y, it.width),
            (2, 1, Some(3.0), Some(4.0), Some(7))
        );
        let e = f.check().unwrap_err();
        assert_eq!(e.len(), 1);
        assert!(
            e[0].starts_with("t.pd:3:3: error: don't know how to parse `#X bogus`"),
            "{}",
            e[0]
        );
    }

    // ------------------------------------------------------------------------------------------
    // The PORTABLE corpus driver (B47). Run in the container, from ANY worktree root:
    //   cargo test --lib -- --ignored pdtree_corpus --nocapture
    // It needs no manifest: hvcc `tests/pd/**` + `pd2hv/libs/**` under PDLANG_HVCC_SRC (default:
    // the path ci/container.sh mounts), the 3 corpora resolved against the worktree root, and the
    // `@anchors` patches extracted from the working-tree `const TEST_*_PD` strings exactly as
    // `harness/sweep.py` extract_anchors does. PDTREE_REPORT=<file> writes the full report.
    // ------------------------------------------------------------------------------------------

    const HVCC_DEFAULT: &str =
        "/work/crew/workspace/owl-hvcc-migration/upstream/hvcc";

    fn walk_pd(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let mut ents: Vec<std::path::PathBuf> = match std::fs::read_dir(dir) {
            Ok(r) => r.filter_map(|e| e.ok().map(|e| e.path())).collect(),
            Err(_) => return,
        };
        ents.sort();
        for p in ents {
            if p.is_dir() {
                walk_pd(&p, out);
            } else if p.extension().map(|e| e == "pd").unwrap_or(false) {
                out.push(p);
            }
        }
    }

    /// sweep.py `CONST_RE` + its unescaping, over one source text.
    fn extract_anchors(src: &str, stem: &str, out: &mut Vec<(String, String)>) {
        let b = src.as_bytes();
        let mut i = 0;
        while let Some(off) = src[i..].find("const TEST_") {
            let s = i + off;
            i = s + 1;
            let mut j = s + "const ".len();
            let id0 = j;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] >= 0x80) {
                j += 1;
            }
            let id = &src[id0..j];
            if !(id.starts_with("TEST_") && id.ends_with("_PD") && id.len() >= "TEST_X_PD".len()) {
                continue;
            }
            let lead = ": &str = \"";
            if !src[j..].starts_with(lead) {
                continue;
            }
            let mut k = j + lead.len();
            let body0 = k;
            let mut ok = false;
            while k < b.len() {
                if b[k] == b'\\' {
                    k += 2;
                    continue;
                }
                if b[k] == b'"' {
                    ok = true;
                    break;
                }
                k += 1;
            }
            if !ok || !src[k..].starts_with("\";") {
                continue;
            }
            let body = &src[body0..k];
            // re.sub(r'\\\n\s*', '', body)
            let mut t = String::new();
            let bb = body.as_bytes();
            let mut q = 0;
            while q < bb.len() {
                if bb[q] == b'\\' && q + 1 < bb.len() && bb[q + 1] == b'\n' {
                    q += 2;
                    while q < bb.len() && (bb[q] as char).is_whitespace() {
                        q += 1;
                    }
                    continue;
                }
                let ch = body[q..].chars().next().unwrap();
                t.push(ch);
                q += ch.len_utf8();
            }
            let t = t
                .replace("\\n", "\n")
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
            out.push((format!("<anchors>/{}_{}.pd", stem, id), t));
        }
    }

    /// The patch paths of one corpus file (sweep.py `parse_corpus`: `#` comments, `expect=`,
    /// `@geom`, `as NAME`, `=>` variants; `@anchors` -> the anchor patches).
    fn corpus_paths(root: &std::path::Path, corpus: &str) -> (Vec<String>, bool) {
        let mut out = Vec::new();
        let mut anchors = false;
        let text = std::fs::read_to_string(root.join(corpus)).expect("corpus file");
        for raw in text.lines() {
            let mut line = raw.split('#').next().unwrap().trim().to_string();
            if line.is_empty() {
                continue;
            }
            if line == "@anchors" {
                anchors = true;
                continue;
            }
            if line.starts_with('@') {
                continue;
            }
            // `^(.*?)\s+expect=(error:/.*/|\S+)$`
            let mut cut = None;
            for (ix, _) in line.match_indices("expect=") {
                let pre = &line[..ix];
                if !pre.ends_with(char::is_whitespace) || pre.trim().is_empty() {
                    continue;
                }
                let rest = &line[ix + "expect=".len()..];
                let good = (rest.starts_with("error:/") && rest.ends_with('/') && rest.len() > 8)
                    || (!rest.is_empty() && !rest.contains(char::is_whitespace));
                if good {
                    cut = Some(pre.trim_end().to_string());
                    break;
                }
            }
            if let Some(c) = cut {
                line = c;
            }
            // `(?:^|\s)@geom(?:\s|$)`
            let toks: Vec<&str> = line.split_whitespace().collect();
            if let Some(g) = toks.iter().position(|t| *t == "@geom") {
                line = toks[..g].join(" ");
            }
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() >= 3 && toks[toks.len() - 2] == "as" {
                line = toks[..toks.len() - 2].join(" ");
            }
            let mut parts = vec![line.clone()];
            if let Some(ix) = line.find("=>") {
                parts = vec![
                    line[..ix].trim().to_string(),
                    line[ix + 2..].trim().to_string(),
                ];
            }
            for p in parts {
                let pp = std::path::Path::new(&p);
                let abs = if pp.is_absolute() {
                    pp.to_path_buf()
                } else {
                    root.join(pp)
                };
                out.push(abs.to_string_lossy().into_owned());
            }
        }
        (out, anchors)
    }

    fn bits_eq(a: &Result<Patch, ParseError>, b: &Result<Patch, ParseError>) -> bool {
        // `==` except that a NaN arg equals a NaN arg with the same bits (B34's `nan` rows).
        fn args(x: &[Arg], y: &[Arg]) -> bool {
            x.len() == y.len()
                && x.iter().zip(y).all(|(p, q)| match (p, q) {
                    (Arg::Num(u), Arg::Num(v)) => u.to_bits() == v.to_bits(),
                    _ => p == q,
                })
        }
        match (a, b) {
            (Ok(p), Ok(q)) => {
                p.edges == q.edges
                    && p.ignored_records == q.ignored_records
                    && p.nonfinite_args == q.nonfinite_args
                    && p.nesting == q.nesting
                    && p.nodes.len() == q.nodes.len()
                    && p.nodes.iter().zip(&q.nodes).all(|(m, n)| {
                        m.index == n.index
                            && m.kind == n.kind
                            && m.name == n.name
                            && m.body == n.body
                            && args(&m.args, &n.args)
                    })
            }
            (Err(e), Err(g)) => e == g,
            _ => false,
        }
    }

    /// A node as the S4 cross-check names it: `class|arg…` (numbers as Rust `{}`), `msg|atom…`,
    /// else the placeholder's selector (`hvcc_crosscheck.py`'s rule for hvcc's source records).
    fn node_desc(p: &Patch, i: usize) -> String {
        match p.node(i) {
            None => format!("?node{}", i),
            Some(n) => match n.kind {
                NodeKind::Object => std::iter::once(n.name.clone())
                    .chain(n.args.iter().map(|a| match a {
                        Arg::Num(x) => format!("{}", x),
                        Arg::Sym(x) => x.clone(),
                    }))
                    .collect::<Vec<_>>()
                    .join("|"),
                NodeKind::Placeholder if n.name == "msg" => std::iter::once("msg".to_string())
                    .chain(n.body.iter().cloned())
                    .collect::<Vec<_>>()
                    .join("|"),
                NodeKind::Placeholder => n.name.clone(),
            },
        }
    }

    /// The resolved edges of `p`: (src desc, outlet, dst desc, inlet).
    fn resolved(p: &Patch) -> Vec<(String, usize, String, usize)> {
        p.edges
            .iter()
            .map(|e| {
                (
                    node_desc(p, e.src_node),
                    e.src_outlet,
                    node_desc(p, e.dst_node),
                    e.dst_inlet,
                )
            })
            .collect()
    }

    /// One line explaining how `h` (Compat::Hvcc) differs from `a` (Compat::Pdparse).
    fn explain(a: &Patch, h: &Patch) -> String {
        let mut names: BTreeMap<String, i64> = BTreeMap::new();
        for n in &a.nodes {
            *names.entry(n.name.clone()).or_default() -= 1;
        }
        for n in &h.nodes {
            *names.entry(n.name.clone()).or_default() += 1;
        }
        let names: Vec<String> = names
            .iter()
            .filter(|(_, v)| **v != 0)
            .map(|(k, v)| format!("{:+} {}", v, k))
            .collect();
        let (ra, rh) = (resolved(a), resolved(h));
        let retargeted = ra.iter().zip(&rh).filter(|(x, y)| x != y).count();
        // node texts (class|args) present under one profile only (multiset difference)
        let mut texts: BTreeMap<String, i64> = BTreeMap::new();
        for n in 0..a.nodes.len() {
            *texts.entry(node_desc(a, a.nodes[n].index)).or_default() -= 1;
        }
        for n in 0..h.nodes.len() {
            *texts.entry(node_desc(h, h.nodes[n].index)).or_default() += 1;
        }
        let only = |sign: i64| -> String {
            let v: Vec<String> = texts
                .iter()
                .filter(|(_, c)| **c * sign > 0)
                .map(|(k, c)| format!("{} x{}", k, c.abs()))
                .collect();
            if v.is_empty() {
                "-".to_string()
            } else {
                v.join(", ")
            }
        };
        format!(
            "nodes {} -> {} ({}); edges {} -> {} (index tuples identical: {}; edges naming other boxes: {}); \
             ignored records {} -> {}; box texts only under Pdparse: [{}]; only under Hvcc: [{}]",
            a.nodes.len(),
            h.nodes.len(),
            if names.is_empty() {
                "same names".to_string()
            } else {
                names.join(", ")
            },
            a.edges.len(),
            h.edges.len(),
            a.edges == h.edges,
            retargeted,
            a.ignored_records,
            h.ignored_records,
            only(-1),
            only(1)
        )
    }

    #[test]
    #[ignore]
    fn pdtree_corpus() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .canonicalize()
            .expect("worktree root");
        let hvcc = std::path::PathBuf::from(
            std::env::var("PDLANG_HVCC_SRC").unwrap_or_else(|_| HVCC_DEFAULT.to_string()),
        );
        // (label, set, text) — distinct by label
        let mut sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut texts: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
        let mut add = |label: String, set: &str, data: Option<Vec<u8>>| {
            sets.entry(label.clone()).or_default().push(set.to_string());
            texts.entry(label).or_insert(data);
        };
        let mut v = Vec::new();
        walk_pd(&hvcc.join("tests/pd"), &mut v);
        let n_tests = v.len();
        for p in v.drain(..) {
            let d = std::fs::read(&p).ok();
            add(p.to_string_lossy().into_owned(), "hvcc-tests", d);
        }
        walk_pd(&hvcc.join("hvcc/interpreters/pd2hv/libs"), &mut v);
        let n_libs = v.len();
        for p in v.drain(..) {
            let d = std::fs::read(&p).ok();
            add(p.to_string_lossy().into_owned(), "hvcc-libs", d);
        }
        let mut anchors: Vec<(String, String)> = Vec::new();
        for stem in ["slice0", "pdparse"] {
            let s = std::fs::read_to_string(root.join("Project/src").join(format!("{}.rs", stem)))
                .expect("anchor source");
            extract_anchors(&s, stem, &mut anchors);
        }
        if let Ok(dir) = std::env::var("PDTREE_ANCHOR_DIR") {
            // evidence: the extracted anchor texts, to diff against sweep.py's own extraction
            std::fs::create_dir_all(&dir).expect("anchor dir");
            for (l, t) in &anchors {
                let name = l.trim_start_matches("<anchors>/");
                std::fs::write(std::path::Path::new(&dir).join(name), t).expect("write anchor");
            }
        }
        let mut per_corpus: Vec<(String, usize)> = Vec::new();
        for c in ["corpus", "corpus-errors", "corpus-negative"] {
            let (paths, has_anchors) = corpus_paths(&root, &format!("harness/{}.txt", c));
            let mut n = 0usize;
            for p in paths {
                let d = std::fs::read(&p).ok();
                add(p, c, d);
                n += 1;
            }
            if has_anchors {
                for (l, t) in &anchors {
                    add(l.clone(), c, Some(t.clone().into_bytes()));
                    n += 1;
                }
            }
            per_corpus.push((c.to_string(), n));
        }
        let mut rep: Vec<String> = Vec::new();
        let (mut files, mut nrec, mut panics) = (0usize, 0usize, 0usize);
        let mut missing: Vec<String> = Vec::new();
        let (mut ident, mut ident_bits, mut accept, mut reject) = (0usize, 0usize, 0usize, 0usize);
        let mut differ: Vec<String> = Vec::new();
        let mut nondet: Vec<String> = Vec::new();
        let mut bits_only: Vec<String> = Vec::new();
        let (mut d1, mut d2, mut d3) = (Vec::new(), Vec::new(), Vec::new());
        let mut tree_err_files = 0usize;
        let mut diag_count: BTreeMap<String, usize> = BTreeMap::new();
        let mut bs_semi: Vec<String> = Vec::new();
        // S4 (cycle 47): Compat::Hvcc vs Compat::Pdparse per file
        let mut hv_differ: Vec<String> = Vec::new();
        let mut hv_labels: Vec<String> = Vec::new();
        let mut hv_reject_change: Vec<String> = Vec::new();
        let mut conns: Vec<String> = Vec::new();
        let mut d12_labels: Vec<String> = Vec::new();
        for (label, data) in &texts {
            let set = sets[label].join(",");
            let src = match data {
                Some(d) => d,
                None => {
                    missing.push(format!("{} [{}]", label, set));
                    continue;
                }
            };
            files += 1;
            let text = String::from_utf8_lossy(src).into_owned();
            if text.contains("\\\\;") {
                bs_semi.push(label.clone());
            }
            let tr = std::panic::catch_unwind(|| PdFile::parse(label, &text));
            let f = match tr {
                Ok(f) => f,
                Err(_) => {
                    panics += 1;
                    rep.push(format!("PANIC (tree) {}", label));
                    continue;
                }
            };
            nrec += f.records.len();
            if f.errors().next().is_some() {
                tree_err_files += 1;
            }
            for d in &f.diags {
                *diag_count.entry(d.code.to_string()).or_default() += 1;
            }
            let a = std::panic::catch_unwind(|| f.to_patch(Compat::Pdparse));
            let b = std::panic::catch_unwind(|| pdparse::parse_patch(&text));
            let b2 = std::panic::catch_unwind(|| pdparse::parse_patch(&text));
            let (a, b, self_eq) = match (a, b, b2) {
                (Ok(a), Ok(b), Ok(b2)) => {
                    if !bits_eq(&b, &b2) {
                        nondet.push(label.clone());
                    }
                    let self_eq = b == b2;
                    (a, b, self_eq)
                }
                _ => {
                    panics += 1;
                    rep.push(format!("PANIC (to_patch or parse_patch) {}", label));
                    continue;
                }
            };
            if a == b {
                ident += 1;
            } else if bits_eq(&a, &b) {
                ident_bits += 1;
                bits_only.push(format!(
                    "{} [{}] (parse_patch == parse_patch: {})",
                    label, set, self_eq
                ));
            } else {
                differ.push(format!(
                    "{} [{}]\n    to_patch:    {:?}\n    parse_patch: {:?}",
                    label,
                    set,
                    a.as_ref().map(|p| p.nodes.len()),
                    b.as_ref().map(|p| p.nodes.len())
                ));
            }
            match std::panic::catch_unwind(|| f.to_patch(Compat::Hvcc)) {
                Err(_) => {
                    panics += 1;
                    rep.push(format!("PANIC (to_patch Hvcc) {}", label));
                }
                Ok(h) => {
                    if h.is_ok() != a.is_ok() {
                        hv_reject_change.push(format!("{} [{}]", label, set));
                    }
                    if !bits_eq(&h, &a) {
                        hv_labels.push(label.clone());
                        let why = match (&a, &h) {
                            (Ok(a), Ok(h)) => explain(a, h),
                            _ => format!(
                                "Pdparse {:?} / Hvcc {:?}",
                                a.as_ref().err(),
                                h.as_ref().err()
                            ),
                        };
                        hv_differ.push(format!("{} [{}]: {}", label, set, why));
                        for (tag, r) in [("Hvcc", &h), ("Pdparse", &a)] {
                            match r.as_ref().map(resolved) {
                                Ok(v) if !v.is_empty() => {
                                    conns.extend(v.iter().map(|(s, o, d, i)| {
                                        format!("{}\t{}\t{}\t{}\t{}\t{}", label, tag, s, o, d, i)
                                    }))
                                }
                                _ => conns.push(format!("{}\t{}\t-", label, tag)),
                            }
                        }
                    }
                }
            }
            match &b {
                Ok(p) => {
                    accept += 1;
                    let d1_rec = (0..f.records.len()).any(|ri| {
                        let t: Vec<&str> = f.raw(ri).split_whitespace().collect();
                        t.first() == Some(&"#X")
                            && matches!(t.get(1), Some(&"declare") | Some(&"f"))
                    });
                    if d1_rec {
                        d12_labels.push(label.clone());
                        d1.push(format!(
                            "{} [{}] {}",
                            label,
                            set,
                            if p.nesting.is_empty() {
                                "flat"
                            } else {
                                "flattened"
                            }
                        ));
                    }
                    let esc_space = f.records.iter().any(|r| {
                        matches!(r.text(1), Some("obj") | Some("msg"))
                            && r.atoms.iter().any(|t| t.esc & pdlex::ESC_SPACE != 0)
                    });
                    if esc_space {
                        d12_labels.push(label.clone());
                        d2.push(format!("{} [{}]", label, set));
                    }
                    if f.canvases.len() > 1 && p.nesting.is_empty() {
                        d3.push(format!("{} [{}]", label, set));
                    }
                }
                Err(_) => reject += 1,
            }
        }
        let in_corpora = |v: &Vec<String>| {
            v.iter()
                .filter(|s| s.contains("[corpus") || s.contains(",corpus"))
                .count()
        };
        let mut s: Vec<String> = Vec::new();
        s.push("# pdtree corpus driver (cycle 46 S2 + cycle 47 S4) -- to_patch(Compat::Pdparse) vs parse_patch; Compat::Hvcc vs Compat::Pdparse".into());
        s.push(format!(
            "hvcc root: {}  worktree root: {}",
            hvcc.display(),
            root.display()
        ));
        s.push(format!(
            "sources: hvcc-tests {}  hvcc-libs {}  anchors {}  corpus entries {:?}  distinct files {}",
            n_tests, n_libs, anchors.len(), per_corpus, texts.len()
        ));
        s.push("OwlProgram / owl-patches: NOT RUN (not mounted in ci/container.sh)".into());
        s.push(format!(
            "tree: files={} records={} panics={} missing={} files-with-tree-errors={} diags={:?}",
            files,
            nrec,
            panics,
            missing.len(),
            tree_err_files,
            diag_count
        ));
        s.push(format!(
            "compare: parse_patch accepts={} rejects={}; to_patch == parse_patch: identical={} \
             identical-bitwise-only(NaN)={} different={}; parse_patch non-deterministic={}",
            accept,
            reject,
            ident,
            ident_bits,
            differ.len(),
            nondet.len()
        ));
        s.push(format!(
            "carriers: D1 (declare / f ordinal)={} (in corpora {})  D2 (escaped space)={} (in corpora {})  \
             D3 (multi-canvas parsed flat)={} (in corpora {})",
            d1.len(), in_corpora(&d1), d2.len(), in_corpora(&d2), d3.len(), in_corpora(&d3)
        ));
        s.push(format!(
            "unreproduced-corner carriers: `\\\\;` (even backslash run before `;`) = {}",
            bs_semi.len()
        ));
        d12_labels.sort();
        d12_labels.dedup();
        s.push(format!(
            "S4 Compat::Hvcc vs Compat::Pdparse: different={} (in corpora {}); = the D1 + D2 carriers ({}): {}; \
             accept/reject changed={}",
            hv_differ.len(),
            in_corpora(&hv_differ),
            d12_labels.len(),
            hv_labels == d12_labels,
            hv_reject_change.len()
        ));
        s.push("## files (label [sets])".into());
        s.extend(sets.iter().map(|(l, v)| format!("{} [{}]", l, v.join(","))));
        s.push("## missing".into());
        s.extend(missing.iter().cloned());
        s.push("## different".into());
        s.extend(differ.iter().cloned());
        s.push(
            "## identical bitwise only (`==` false because NaN != NaN, also parse_patch vs itself)"
                .into(),
        );
        s.extend(bits_only.iter().cloned());
        s.push("## non-deterministic parse_patch".into());
        s.extend(nondet.iter().cloned());
        s.push("## D1".into());
        s.extend(d1.iter().cloned());
        s.push("## D2".into());
        s.extend(d2.iter().cloned());
        s.push("## D3".into());
        s.extend(d3.iter().cloned());
        s.push("## S4: Compat::Hvcc != Compat::Pdparse (per file: how)".into());
        s.extend(hv_differ.iter().cloned());
        s.push("## S4: accept / reject changed by Compat::Hvcc".into());
        s.extend(hv_reject_change.iter().cloned());
        s.push("## \\\\; carriers".into());
        s.extend(bs_semi.iter().cloned());
        s.extend(rep.iter().cloned());
        let txt = s.join("\n") + "\n";
        if let Ok(out) = std::env::var("PDTREE_REPORT") {
            std::fs::write(out, &txt).expect("write report");
        }
        if let Ok(out) = std::env::var("PDTREE_CONNS") {
            std::fs::write(out, conns.join("\n") + "\n").expect("write conns");
        }
        for l in s.iter().take(10) {
            println!("{}", l);
        }
        for l in &hv_differ {
            println!("  hvcc-vs-pdparse: {}", l);
        }
        assert_eq!(panics, 0, "panics");
        assert!(missing.is_empty(), "missing corpus files: {:?}", missing);
        assert!(
            differ.is_empty(),
            "to_patch != parse_patch on {} file(s)",
            differ.len()
        );
        assert_eq!(
            hv_labels, d12_labels,
            "Compat::Hvcc must differ from Compat::Pdparse on exactly the D1 + D2 carriers"
        );
        assert!(
            hv_reject_change.is_empty(),
            "Compat::Hvcc changed accept/reject"
        );
    }
}
