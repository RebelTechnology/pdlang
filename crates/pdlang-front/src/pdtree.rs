//! pdlang canvas-TREE Pd patch parser (`docs/DESIGN-parser.md` §2; the step names S2-S6 and the
//! pdparse defects D1-D3 below are that document's).
//!
//! **The production front end.** Every `.pd` the `pdlang` binary reads goes
//! through [`parse_patch_file`]: [`PdFile::parse`] then [`PdFile::to_patch`] under [`PRODUCTION`]
//! (`Compat::Hvcc`: hvcc's ordinal rule and escaped spaces).
//! `to_patch(Compat::Pdparse) == pdparse::parse_patch` holds on every reachable
//! file; the proof is the test `pdtree::tests::pdtree_corpus`
//! (`cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`, in `ci/run.sh quick`).
//! [`crate::pdparse::parse_patch`] stays: the control / lower unit tests call it.
//!
//! ## What it builds
//!
//! [`PdFile::parse`] runs [`crate::pdlex`] (Pd's own tokenizer rules) and walks the records with a
//! canvas STACK: `#N canvas` pushes a [`Canvas`], `#X restore` pops it and becomes ONE item of the
//! parent canvas. Every record is kept ([`PdFile::records`], with its file:line:col start and raw
//! byte span) and owned by exactly one canvas. Box ordinals follow the box-index rule
//! ([`boxindex::x_record`], `docs/DESIGN-parser.md` "Box indices") in the file's [`Reading`]: a box
//! record (`#X obj`, also an empty one, `#X msg`, `#X text`, `#X floatatom`, `#X symbolatom`, a
//! sub-canvas at its `#X restore`; in Pd's reading also `#X listbox` and `#X scalar`) takes the next
//! ordinal of its canvas, starting at 0; no other record does (`#X connect`, `#X array`, `#X declare`,
//! `#X coords`, `#X f`, in Pd's reading `#X xlabel` / `#X ylabel`, `#A`, `#N canvas`, in Pd's reading
//! `#N struct`). `#X connect` endpoints are resolved inside their own canvas. `#X declare`,
//! `#X coords`, `#X f`, `#X array` + its `#A` rows are kept as records of their canvas. Malformed
//! nesting, unknown chunks and bad connects become positioned [`Diag`]s (clang form,
//! `file:line:col: error: message`); the tree is still built (leniently), because the
//! [`Compat::Pdparse`] adapter must reproduce `parse_patch` even on files pdparse accepts flat.
//!
//! ## The `Compat::Pdparse` adapter
//!
//! [`PdFile::to_patch`] with [`Compat::Pdparse`] builds today's [`pdparse::Patch`] / [`ParseError`]
//! from the tree, defects included (DESIGN §2.6), numbering nodes by hvcc's reading of the
//! box-index rule as pdparse does:
//! * **D2**: a record's atoms are pdparse's legacy view of that record's RAW source span (Rust
//!   `split_whitespace`, so `bladie\ @hv_table` splits into `bladie\` + `@hv_table`; raw escapes
//!   kept: `\$1`, `\,`); the width suffix is stripped by pdparse's own textual rule;
//! * **D3**: a multi-canvas file is flattened (the control `pd` flattening, the
//!   `@hv_obj log2 / log10` collapse) only under pdparse's eligibility rule; any other is parsed
//!   FLAT over all records in file order (sub-canvas objects take root ordinals). `Compat::Hvcc`
//!   narrows it (a `~` box in a sub-canvas; `~` boxes only in the root canvas
//!   with control-only sub-canvases; DESIGN §2.14, §2.18); `Compat::Pdparse` keeps it whole.
//!
//! The canvas structure (which record opens / closes / belongs to which canvas, children in
//! restore order, depths) comes from the TREE; the flattening code is pdparse's, moved here
//! unchanged (DESIGN §2.5). Two record-boundary corners are NOT reproduced (both measured 0 in the
//! corpus, see the driver): an even run of backslashes before `;` (`\\;`: pdparse treats the `;` as
//! escaped, Pd does not), and a record whose `#N canvas` / `#X restore` keyword the two views read
//! differently (an escaped keyword byte); the adapter reports the latter as a positioned
//! `ParseError` instead of guessing.

use crate::diag::{Code, Warning};
use crate::pdlex::{self, Diag, Kind, Pos, Restored, Severity, Token};
use crate::pdparse::InletIdx;
use crate::pdparse::OutletIdx;
use crate::pdparse::{self, Arg, Edge, Node, NodeKind, ParseError, Patch};

/// Which records take a box index.
pub mod boxindex;
pub mod clone;
pub use boxindex::Reading;
use boxindex::XRecord;

pub mod elseargs;
pub mod elsedefault;
pub mod elsedollsym;
pub mod elseformat;
pub mod elsenames;
pub mod elsevar;
/// Where the lowering's nodes are in the user's files.
mod places;
/// The `#A saved` records `savestate` replays (the pd modes).
pub mod saved;
use places::Origin;
pub use places::{InstanceAt, Place};
use std::rc::Rc;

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
    /// `#X listbox` (Pd's list box: `canvas_atom` of `A_LIST`, saved like a `floatatom`). Only [`PdFile::parse`]
    /// reads it; hvcc does not parse the record ([`PdFile::parse_hvcc`]).
    ListBox {
        atoms: Vec<Token>,
    },
    /// `#X scalar TEMPLATE values...` (a data-structure scalar, `glist_scalar`): a box with no inlet or outlet.
    /// Only [`PdFile::parse`] reads it (hvcc does not parse the record).
    Scalar {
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
    pub outlet: OutletIdx,
    pub dst: usize,
    pub inlet: InletIdx,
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
    /// How the file was read: which records take a box index ([`boxindex::x_record`]).
    pub reading: Reading,
    pub records: Vec<Rec>,
    /// `canvases[0]` is the root (when there is one), then DFS pre-order (header order).
    pub canvases: Vec<Canvas>,
    /// Lexer + tree diagnostics, in source order.
    pub diags: Vec<Diag>,
}

fn diag(sev: Severity, pos: Pos, code: &'static str, message: String) -> Diag {
    Diag::positioned(sev, pos, code, message)
}

fn num(t: Option<&Token>) -> Option<f64> {
    match t.map(|t| &t.kind) {
        Some(Kind::Float(v)) => Some(*v),
        _ => None,
    }
}

/// Does a `text` box with these atoms after the class make a `text define` (`text_new`, x_text.c: no atom, a first
/// atom that is not a symbol, or the subcommand `define` / `d`)?
pub fn is_text_define_args(first: Option<&str>) -> bool {
    match first {
        None => true,
        Some(s) => s == "define" || s == "d" || s.parse::<f64>().is_ok(),
    }
}

/// Is `it` a `text define` box ([`is_text_define_args`]), the owner of the `#A` record after it?
fn item_is_text_define(it: &Item) -> bool {
    match &it.kind {
        ItemKind::Obj {
            class: Some(c),
            args,
        } => c.text == "text" && is_text_define_args(args.first().map(|t| t.text.as_str())),
        _ => false,
    }
}

impl PdFile {
    /// Build the tree as vanilla Pd reads the file (the pd modes). Never panics, never fails: problems are
    /// [`PdFile::diags`].
    pub fn parse(path: &str, text: &str) -> PdFile {
        Self::parse_for(path, text, true)
    }

    /// Build the tree as hvcc reads the file ([`Reading::Hvcc`]): [`PdFile::parse`], but `#X listbox`, `#X scalar`,
    /// `#X xlabel` and `#X ylabel` are records hvcc does not parse (an `unknown-record`, no ordinal) and `#N struct`
    /// is an `unsupported-chunk`.
    pub fn parse_hvcc(path: &str, text: &str) -> PdFile {
        Self::parse_for(path, text, false)
    }

    /// [`PdFile::parse`] in a pd mode (`pd`), else [`PdFile::parse_hvcc`].
    fn parse_for(path: &str, text: &str, pd: bool) -> PdFile {
        let reading = if pd { Reading::Pd } else { Reading::Hvcc };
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
            } else if w0.as_deref() == Some("#N")
                && w1.as_deref() != Some("canvas")
                && boxindex::n_record_ok(w1.as_deref(), reading)
            {
                // `#N struct` (Pd's reading): a template, read and ignored; before the first canvas it belongs to none.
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
                                // In Pd's reading a `pd @hv_obj <type>` box (but `log2` / `log10`) is the
                                // sub-patch Pd's `canvas_restore` makes of it once its canvas holds a box; an
                                // empty one stays an hvcc IR box, refused (`hv_ir_box_mode`).
                                Some("pd")
                                    if w(5).as_deref() == Some("@hv_obj")
                                        && !(pd
                                            && !w(6).as_deref().is_some_and(|t| {
                                                pdparse::HV_OBJ_COLLAPSED.contains(&t)
                                            })
                                            && has_box(&records, child)) =>
                                {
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
                    Some("scalar") if boxindex::x_record("scalar", reading) == XRecord::Box => {
                        // `#X scalar TEMPLATE values...`: no position atoms of its own.
                        let c = &mut canvases[cur];
                        let ord = c.items.len();
                        c.items.push(Item {
                            ordinal: ord,
                            rec: ri,
                            pos,
                            x: None,
                            y: None,
                            width: rec.width,
                            kind: ItemKind::Scalar {
                                atoms: rec.atoms.iter().skip(2).cloned().collect(),
                            },
                        });
                    }
                    Some(
                        sel @ ("obj" | "msg" | "text" | "floatatom" | "symbolatom" | "listbox"),
                    ) if boxindex::x_record(sel, reading) == XRecord::Box => {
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
                            "listbox" => ItemKind::ListBox { atoms: body },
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
                                    outlet: OutletIdx::new(outlet),
                                    dst,
                                    inlet: InletIdx::new(inlet),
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
                    // `#X xlabel` / `#X ylabel` (Pd's reading): a graph's axis labels, no box.
                    Some(sel) if boxindex::x_record(sel, reading) == XRecord::NoIndex => {}
                    // Pd's reading: a selector the canvas has no method for is Pd's post, no box; one it
                    // has a method for that is no record of a saved file is refused.
                    Some(sel) if reading == Reading::Pd => {
                        let sev = if boxindex::x_record(sel, reading) == XRecord::NoMethod {
                            Severity::Warning
                        } else {
                            Severity::Error
                        };
                        diags.push(diag(
                            sev,
                            pos,
                            "unknown-record",
                            boxindex::pd_unread_text(sel),
                        ))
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
                // Pd binds `#A` to the text define or array created last (`text_define_new` binds it, x_text.c);
                // a text define's `-k` contents are its `#A set ...` record.
                let text_rec = canvases[cur]
                    .items
                    .iter()
                    .rev()
                    .find(|it| item_is_text_define(it))
                    .map(|it| it.rec);
                let array_rec = canvases[cur].arrays.last().map(|a| a.rec);
                if matches!((text_rec, array_rec), (Some(t), a) if a.is_none_or(|a| t > a)) {
                    // the text define's contents: the control layer reads them from its node.
                } else if pd && saved::is_saved_record(&rec) {
                    // a `savestate`'s record, read by the expansion ([`saved`])
                } else {
                    match canvases[cur].arrays.last_mut() {
                        Some(a) => a.data.push(ri),
                        None => diags.push(diag(
                            Severity::Warning,
                            pos,
                            "orphan-array-data",
                            "`#A` data row with no `#X array` before it in its canvas".to_string(),
                        )),
                    }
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
        diags.sort_by_key(|d| d.pos().map_or(0, |p| p.offset));
        PdFile {
            path: path.to_string(),
            src: text.to_string(),
            reading,
            records,
            canvases,
            diags,
        }
    }

    /// The error diagnostics (warnings excluded).
    pub(crate) fn errors(&self) -> impl Iterator<Item = &Diag> {
        self.diags.iter().filter(|d| d.severity == Severity::Error)
    }

    /// `Ok` iff the file has no error diagnostic; else every error, clang-rendered.
    #[cfg(test)]
    pub fn check(&self) -> Result<(), Vec<String>> {
        let e: Vec<String> = self.errors().map(|d| d.render(&self.path)).collect();
        if e.is_empty() {
            Ok(())
        } else {
            Err(e)
        }
    }

    /// The item with `ordinal` in canvas `c`.
    #[cfg(test)]
    pub(crate) fn item(&self, c: CanvasId, ordinal: usize) -> Option<&Item> {
        self.canvases.get(c).and_then(|c| c.items.get(ordinal))
    }

    /// The raw source text of record `ri`.
    pub(crate) fn raw(&self, ri: usize) -> &str {
        let r = &self.records[ri];
        &self.src[r.start.offset..r.end]
    }

    /// Build a [`Patch`] from the tree under a compatibility profile.
    pub(crate) fn to_patch(&self, compat: Compat) -> Result<Patch, ParseError> {
        self.to_patch_ties(compat, false)
    }

    /// [`PdFile::to_patch`], with `pd_ties` choosing how a sub-patch's or abstraction's `inlet` / `outlet`
    /// objects at one x are numbered: `false` is hvcc's (file order), `true` is Pd's (the one later in the
    /// file gets the lower number, `canvas_resortinlets` / `canvas_resortoutlets`, src/g_graph.c).
    pub(crate) fn to_patch_ties(&self, compat: Compat, pd_ties: bool) -> Result<Patch, ParseError> {
        match compat {
            #[cfg(test)]
            Compat::Pdparse => legacy::to_patch(self, compat, pd_ties),
            Compat::Hvcc => legacy::to_patch(self, compat, pd_ties),
        }
    }
}

/// The `Patch` a tree is lowered to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compat {
    /// Exactly what `pdparse::parse_patch` returns today, D2 and D3 included (DESIGN §2.5 / §2.6); nodes
    /// numbered by hvcc's reading of the box-index rule, as pdparse numbers them.
    #[cfg(test)]
    Pdparse,
    /// The production lowering, every mode: nodes numbered by the tree's own
    /// [`Reading`] of the box-index rule ([`boxindex::takes_node`]); D2 fixed — an escaped space
    /// keeps ONE atom (`bladie\ @hv_table` → `bladie @hv_table`, hvcc `split_line`). Everything
    /// else (raw escapes, the `, f N` rule, D3's flat parse of a non-flattenable multi-canvas
    /// file, the control `pd` flattening, error texts) is `Pdparse`'s, unchanged.
    Hvcc,
}

/// The compatibility profile the `pdlang` binary ships with (D2 fixed).
pub(crate) const PRODUCTION: Compat = Compat::Hvcc;

/// THE front end of the `pdlang` binary: parse `text` (read from `path`, used for positions)
/// into the canvas tree and lower it to a [`Patch`] under [`PRODUCTION`]. A rejected file returns
/// the same [`ParseError`] (record number + reason) `pdparse::parse_patch` returns for it (the D1 /
/// D2 fixes change no accept / reject: measured by the corpus driver).
pub fn parse_patch_file(path: &str, text: &str) -> Result<Patch, ParseError> {
    let f = PdFile::parse_hvcc(path, text);
    let mut p = f.to_patch(PRODUCTION)?;
    p.arrays = array_decls(&f);
    Ok(p)
}

/// Every `#X array` record of `f` (all canvases, FILE order) as pd2hv
/// reads it: the name atom
/// unescaped (an escaped space kept: `array1 @hv_table`), the size atom's text, and the values of
/// every `#A` row of that array APPENDED in record order — hvcc checks that a row's start index
/// is a number and then ignores it, and skips a row any of whose values is not a number
/// (`float(f)` raising, caught by `except ValueError: continue`). `$` in the name is resolved by
/// [`load_patch_file`]'s expander before this runs ([A16]). Each array's `serial` counts the records before it
/// that take a box index, as the flattening numbers boxes for `Patch::nesting`.
pub(crate) fn array_decls(f: &PdFile) -> Vec<pdparse::ArrayDecl> {
    let is_num = |t: &str| t.parse::<f64>().is_ok();
    // per record, the number of box records before it
    let mut boxes_before = Vec::with_capacity(f.records.len());
    let mut count = 0usize;
    for r in &f.records {
        boxes_before.push(count);
        if r.text(0) == Some("#X")
            && r.text(1)
                .is_some_and(|s| boxindex::takes_node(s, f.reading))
        {
            count += 1;
        }
    }
    let mut v: Vec<(usize, pdparse::ArrayDecl)> = Vec::new();
    for c in &f.canvases {
        for (ai, a) in c.arrays.iter().enumerate() {
            // finalize_array runs at the canvas's `#X restore` or at the next `#X array`
            // of the same canvas.
            let finalized = c.restore.is_some() || ai + 1 < c.arrays.len();
            let rec = &f.records[a.rec];
            let mut values = Vec::new();
            for &ri in &a.data {
                let r = &f.records[ri];
                let idx_ok = r.text(1).map(is_num).unwrap_or(false);
                let vals: Vec<&str> = r.atoms.iter().skip(2).map(|t| t.text.as_str()).collect();
                if idx_ok && vals.iter().all(|t| is_num(t)) {
                    values.extend(vals.iter().map(|t| t.to_string()));
                }
            }
            v.push((
                a.rec,
                pdparse::ArrayDecl {
                    name: a.name.as_ref().map(|t| t.text.clone()).unwrap_or_default(),
                    size: rec.text(3).unwrap_or("").to_string(),
                    values,
                    at: format!("{}:{}:{}", f.path, rec.start.line, rec.start.col),
                    finalized,
                    serial: boxes_before[a.rec],
                },
            ));
        }
    }
    v.sort_by_key(|(r, _)| *r);
    v.into_iter().map(|(_, a)| a).collect()
}

/// hvcc source quotes [A2]-[A7] [B2]-[B6] (kept outside this repository). Is canvas `c` of `f` an ARRAY GRAPH of the root canvas -- a sub-canvas closed by `#X restore x y graph`, whose
/// parent is the root canvas, that owns nothing but its header, `#X array` records, their `#A` rows and
/// `#X coords`? pd2hv reads it as a sub-graph holding only `table` objects (no pd ordinal, scope `public`, so
/// registered in the ROOT graph whatever graph holds it, [A4] [A7] [B3]) and `#X coords` is `pass` [A5]: the
/// sub-graph adds no object, no let and no connection, and its tables are the same tables the flat parse of
/// an abstraction-free file already builds from [`array_decls`]. The control `pd` flattening of a file with a
/// user abstraction accepts such a canvas (it flattens to nothing). Under Compat::Hvcc EVERY canvas
/// holding an array, `#X coords` or closed by `graph` flattens (hvcc_quotes101.txt BE01-BE05); this predicate
/// matters only for Compat::Pdparse on the abstraction path.
pub(crate) fn is_root_array_graph(f: &PdFile, c: &Canvas) -> bool {
    if c.kind != CanvasKind::Graph || c.depth != 2 || c.parent != Some(0) || c.arrays.is_empty() {
        return false;
    }
    if !c.items.is_empty() || !c.children.is_empty() || !c.connects.is_empty() {
        return false;
    }
    let data: Vec<usize> = c
        .arrays
        .iter()
        .flat_map(|a| std::iter::once(a.rec).chain(a.data.iter().copied()))
        .collect();
    c.records.iter().all(|&ri| {
        let r = &f.records[ri];
        ri == c.header
            || data.contains(&ri)
            || (r.text(0) == Some("#X") && r.text(1) == Some("coords"))
    })
}

// ---------------------------------------------------------------------------------------------
// User abstractions, `$0` / `$N`, `#X declare -path`, as hvcc's pd2hv reads them.
// ---------------------------------------------------------------------------------------------

// The `$0` cost table, measured by RUNNING hvcc's parser
// (crates/pdlang-front/testdata/abstractions/gen_libcost.py -> libcost.rs.txt, pasted verbatim).
#[rustfmt::skip]
mod hvcc_libcost {
// GENERATED by crates/pdlang-front/testdata/abstractions/gen_libcost.py from hvcc (do not edit by hand).
// (class, graph_from_file calls one instance makes = its `$0` cost, cost depends on args,
//  names its library files look up outside their own dir = searched in the USER's paths first)
pub(crate) const HVCC_LIB_COST: &[(&str, u32, bool, &[&str])] = &[
    ("abs", 1, false, &["inlet", "outlet"]),
    ("abs~", 1, false, &["inlet~", "outlet~"]),
    ("acosh~", 1, false, &["inlet~", "outlet~"]),
    ("acos~", 1, false, &["inlet~", "outlet~"]),
    ("asinh~", 1, false, &["inlet~", "outlet~"]),
    ("asin~", 1, false, &["inlet~", "outlet~"]),
    ("atan", 1, false, &["inlet", "outlet"]),
    ("atan2", 1, false, &["inlet", "outlet"]),
    ("atan2~", 1, false, &["inlet~", "outlet~"]),
    ("atanh~", 1, false, &["inlet~", "outlet~"]),
    ("atan~", 1, false, &["inlet~", "outlet~"]),
    ("b", 1, false, &["inlet", "outlet"]),
    ("bang", 1, false, &["inlet", "outlet"]),
    ("bang~", 2, false, &["inlet", "outlet", "r"]),
    ("bendin", 9, false, &["+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("bendout", 3, false, &["+", "-", "inlet", "max", "outlet", "pack", "r", "s", "unpack"]),
    ("biquad~", 2, false, &["*", "inlet", "inlet~", "outlet", "outlet~", "r"]),
    ("bitand~", 1, false, &["inlet~", "outlet~"]),
    ("bitnot~", 1, false, &["inlet~", "outlet~"]),
    ("bitor~", 1, false, &["inlet~", "outlet~"]),
    ("bitsafe~", 1, false, &["inlet~", "outlet~"]),
    ("bitxor~", 1, false, &["inlet~", "outlet~"]),
    ("bng", 1, false, &["inlet", "outlet"]),
    ("bp~", 6, false, &["*", "+", "/", "inlet", "inlet~", "max", "min", "outlet", "outlet~", "pow", "r", "t"]),
    ("cartopol~", 1, false, &["*~", "+~", "inlet~", "outlet~"]),
    ("change", 2, false, &["!=", "inlet", "outlet", "route", "t"]),
    ("clip", 1, false, &["inlet", "max", "min", "outlet"]),
    ("clip~", 1, false, &["inlet", "inlet~", "max~", "min~", "outlet~"]),
    ("cnv", 1, false, &[]),
    ("conv~", 3, false, &["inlet", "inlet~", "loadbang", "outlet", "outlet~", "r", "symbol"]),
    ("cos", 1, false, &["inlet", "outlet"]),
    ("cosh~", 1, false, &["inlet~", "outlet~"]),
    ("cosx~", 1, false, &["inlet~", "outlet~"]),
    ("cos~", 3, false, &["*~", "+~", "-~", "inlet~", "outlet~"]),
    ("cpole~", 1, false, &["*~", "inlet~", "outlet~"]),
    ("ctlin", 18, false, &["!=", "+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("ctlout", 4, false, &["-", "inlet", "max", "outlet", "pack", "r", "s", "t", "unpack"]),
    ("cyclone/acosh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/acos~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/asinh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/asin~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/atan2~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/atanh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/atan~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/bitand~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/bitnot~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/bitor~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/bitsafe~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/bitxor~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/cartopol~", 1, false, &["*~", "+~", "inlet~", "outlet~"]),
    ("cyclone/cosh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/cosx~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/poltocar~", 1, false, &["*~", "inlet~", "outlet~"]),
    ("cyclone/sinh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/sinx~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/tanh~", 1, false, &["inlet~", "outlet~"]),
    ("cyclone/tanx~", 1, false, &["inlet~", "outlet~"]),
    ("czero_rev~", 1, false, &["*~", "+~", "-~", "inlet~", "outlet~"]),
    ("czero~", 1, false, &["*~", "+~", "-~", "inlet~", "outlet~"]),
    ("dbtopow", 1, false, &["-", "/", ">", "inlet", "min", "outlet", "pow", "t"]),
    ("dbtopow~", 2, false, &["*~", "-~", "inlet~", "outlet~"]),
    ("dbtorms", 1, false, &["-", "/", ">", "inlet", "min", "outlet", "pow", "t"]),
    ("dbtorms~", 2, false, &["*~", "-~", "inlet~", "outlet~"]),
    ("declare", 1, false, &[]),
    ("del", 2, false, &["inlet", "outlet", "t"]),
    ("delay", 1, false, &["inlet", "outlet", "t"]),
    ("delread4~", 4, false, &["*~", "+~", "-", "-~", "/", "inlet", "inlet~", "max~", "min~", "outlet", "outlet~", "r", "t"]),
    ("delread~", 3, false, &["*", "-", "/", "inlet", "max", "outlet", "outlet~", "r", "t"]),
    ("delwrite~", 3, false, &["*", "/", "inlet", "inlet~", "outlet", "r", "t"]),
    ("div", 1, false, &["inlet", "outlet"]),
    ("else/knob", 2, false, &["float", "inlet", "outlet"]),
    ("else/popmenu", 2, false, &["float", "inlet", "outlet"]),
    ("env~", 1, false, &["inlet~", "outlet"]),
    ("exp", 1, false, &["inlet", "min", "outlet"]),
    ("exp~", 1, false, &["inlet~", "outlet~"]),
    ("f", 1, false, &["inlet", "outlet"]),
    ("float", 1, false, &["inlet", "outlet"]),
    ("floatatom", 2, false, &["inlet", "outlet"]),
    ("ftom", 4, false, &["*", "+", "/", ">", "inlet", "outlet", "r", "t"]),
    ("ftom~", 1, false, &["*~", "inlet~", "max~", "outlet~"]),
    ("hip~", 8, false, &["*", "*~", "+", "-", "-~", "/", "inlet", "inlet~", "max", "min", "outlet", "outlet~", "r", "t"]),
    ("hradio", 2, false, &["inlet", "outlet"]),
    ("hsl", 2, false, &["inlet", "outlet"]),
    ("i", 3, false, &[">", "inlet", "outlet", "t"]),
    ("int", 2, false, &[">", "inlet", "outlet", "t"]),
    ("knob", 2, false, &["float", "inlet", "outlet"]),
    ("line", 14, false, &["*", "+", "-", "/", "<=", "inlet", "max", "outlet", "r", "route", "sel", "t", "unpack"]),
    ("line~", 1, false, &["inlet", "outlet~"]),
    ("list", 1, false, &["inlet", "outlet"]),
    ("loadbang", 1, false, &["outlet", "r"]),
    ("log", 1, false, &["inlet", "outlet"]),
    ("lop~", 6, false, &["*", "*~", "-", "/", "inlet", "inlet~", "max", "min", "outlet", "outlet~", "r", "t"]),
    ("lorenz~", 0, false, &[]),
    ("makenote", 7, false, &["!=", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("metro", 5, false, &["*", "/", "inlet", "max", "outlet", "r", "t"]),
    ("midiin", 1, false, &["+", "outlet", "r", "unpack"]),
    ("midiout", 3, false, &["inlet", "outlet", "r", "s"]),
    ("midirealtimein", 1, false, &["outlet", "r", "unpack"]),
    ("moses", 1, false, &[">=", "inlet", "outlet", "t"]),
    ("mtof", 1, false, &["*", "-", "/", "inlet", "outlet", "pow", "t"]),
    ("mtof~", 2, false, &["*~", "inlet~", "outlet~"]),
    ("nbx", 2, false, &["inlet", "outlet"]),
    ("noise~", 3, false, &["*", "inlet", "inlet~", "outlet", "outlet~", "r"]),
    ("notein", 9, false, &["+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("noteout", 3, false, &["-", "inlet", "max", "outlet", "pack", "r", "s", "unpack"]),
    ("osc~", 2, false, &["*~", "+~", "-~", "inlet", "inlet~", "outlet~"]),
    ("pdnam~", 1, true, &["inlet~", "outlet~"]),
    ("pgmin", 9, false, &["+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("pgmout", 3, false, &["-", "inlet", "max", "outlet", "pack", "r", "s", "unpack"]),
    ("phasor~", 1, false, &["inlet", "outlet~"]),
    ("pipe", 1, false, &["inlet", "outlet"]),
    ("poltocar~", 1, false, &["*~", "inlet~", "outlet~"]),
    ("poly", 76, false, &["!=", "&&", "+", "-", "0", "1", "2", "<", "==", ">", ">=", "inlet", "max", "min", "mod", "outlet", "pack", "r", "route", "s", "sel", "t", "table", "unpack", "x", "y"]),
    ("polytouchin", 9, false, &["+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("polytouchout", 3, false, &["-", "inlet", "max", "outlet", "pack", "r", "s", "unpack"]),
    ("popmenu", 2, false, &["float", "inlet", "outlet"]),
    ("powtodb", 1, false, &["*", "+", ">", "inlet", "max", "outlet", "t"]),
    ("powtodb~", 1, false, &["*~", "+~", "inlet~", "max~", "outlet~"]),
    ("print", 1, false, &["inlet"]),
    ("q8_rsqrt~", 1, false, &["inlet~", "outlet~"]),
    ("q8_sqrt~", 1, false, &["inlet~", "outlet~"]),
    ("random", 1, false, &["*", "inlet", "outlet"]),
    ("rmstodb", 1, false, &["*", "+", ">", "inlet", "max", "outlet", "t"]),
    ("rmstodb~", 1, false, &["*~", "+~", "inlet~", "max~", "outlet~"]),
    ("rpole~", 1, false, &["*~", "inlet~", "outlet~"]),
    ("rsqrt~", 3, false, &["*~", "+~", "-~", "inlet", "inlet~", "max~", "min~", "outlet~"]),
    ("rzero_rev~", 1, false, &["*~", "-~", "inlet~", "outlet~"]),
    ("rzero~", 1, false, &["*~", "-~", "inlet~", "outlet~"]),
    ("samphold~", 1, false, &["inlet~", "outlet~"]),
    ("samplerate~", 1, false, &["inlet", "outlet"]),
    ("sig~", 1, false, &["inlet", "outlet~"]),
    ("sin", 1, false, &["inlet", "outlet"]),
    ("sinh~", 1, false, &["inlet~", "outlet~"]),
    ("sinx~", 1, false, &["inlet~", "outlet~"]),
    ("snapshot~", 1, false, &["inlet", "inlet~", "outlet"]),
    ("spigot", 1, false, &["inlet", "outlet"]),
    ("sqrt", 1, false, &["inlet", "outlet"]),
    ("sqrt~", 3, false, &["*~", "+~", "-~", "inlet", "inlet~", "max~", "min~", "outlet~"]),
    ("stripnote", 6, false, &["!=", "==", "inlet", "outlet", "pack", "t", "unpack"]),
    ("swap", 3, false, &["inlet", "outlet", "t"]),
    ("symbol", 1, false, &["inlet", "outlet"]),
    ("symbolatom", 2, false, &["inlet", "outlet"]),
    ("tabosc4~", 2, false, &["*~", "+~", "-", "-~", "inlet", "inlet~", "outlet", "outlet~", "r"]),
    ("tabplay~", 3, false, &["-", "inlet", "max", "min", "outlet", "outlet~", "r"]),
    ("tabread", 2, false, &["-", "inlet", "max", "min", "outlet", "route", "t"]),
    ("tabread4~", 2, false, &["*~", "+~", "-", "-~", "inlet", "inlet~", "max~", "min~", "outlet", "outlet~", "r"]),
    ("tabread~", 2, false, &["-", "inlet", "inlet~", "max~", "min~", "outlet", "outlet~", "r"]),
    ("tabwrite", 1, false, &["inlet", "outlet", "route"]),
    ("tabwrite~", 4, false, &["*", "-", "/", "inlet", "inlet~", "outlet", "r", "t"]),
    ("tan", 1, false, &["inlet", "outlet"]),
    ("tanh~", 1, false, &["inlet~", "outlet~"]),
    ("tanx~", 1, false, &["inlet~", "outlet~"]),
    ("tgl", 2, false, &["==", "inlet", "outlet"]),
    ("threshold~", 1, false, &["inlet", "inlet~", "outlet"]),
    ("timer", 1, false, &["-", "/", "inlet", "outlet", "t"]),
    ("touchin", 9, false, &["+", "==", ">", "inlet", "max", "outlet", "r", "t", "unpack"]),
    ("touchout", 3, false, &["-", "inlet", "max", "outlet", "pack", "r", "s", "unpack"]),
    ("until", 9, false, &["+", "<", ">", ">=", "inlet", "outlet", "t"]),
    ("vcf~", 13, false, &["*~", "+", "+~", "-", "-~", "/", "/~", ">=", "inlet", "inlet~", "max~", "min~", "outlet", "outlet~", "r", "t"]),
    ("vd~", 4, false, &["*~", "+~", "-", "-~", "/", "inlet", "inlet~", "max~", "min~", "outlet", "outlet~", "r", "t"]),
    ("vradio", 2, false, &["inlet", "outlet"]),
    ("vsl", 2, false, &["inlet", "outlet"]),
    ("wrap", 1, false, &["-", "inlet", "outlet", "t"]),
    ("wrap~", 1, false, &["-~", "inlet~", "outlet~"]),
];
// hvcc's programmatic classes (__PD_CLASSES incl. binops, [A17]): no `$0` cost.
pub(crate) const HVCC_PD_CLASSES: &[&str] = &[
    "!=", "!=~", "%", "&", "&&", "*", "*~", "+",
    "+~", "-", "-~", "/", "/~", "<", "<<", "<=",
    "<=~", "<~", "==", "==~", ">", ">=", ">=~", ">>",
    ">~", "adc~", "catch~", "cyclone/!=~", "cyclone/<=~", "cyclone/<~", "cyclone/==~", "cyclone/>=~",
    "cyclone/>~", "cyclone/equals~", "cyclone/greaterthaneq~", "cyclone/greaterthan~", "cyclone/lessthaneq~", "cyclone/lessthan~", "cyclone/notequals~", "dac~",
    "equals~", "expr", "expr~", "greaterthaneq~", "greaterthan~", "inlet", "inlet~", "lessthaneq~",
    "lessthan~", "max", "max~", "min", "min~", "mod", "notequals~", "outlet",
    "outlet~", "pack", "pd", "pow", "pow~", "r", "receive", "receive~",
    "route", "r~", "s", "sel", "select", "send", "send~", "s~",
    "t", "table", "throw~", "trigger", "unpack", "|", "||",
];
}
pub(crate) use hvcc_libcost::{HVCC_LIB_COST, HVCC_PD_CLASSES};

/// Why [`load_patch_file`] did not produce a [`Patch`].
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    /// The ROOT file is rejected by the parse itself (same [`ParseError`] as `parse_patch_file`).
    Parse(ParseError),
    /// The front end refuses to load it as hvcc would: each refusal placed in its file (the root's or an
    /// abstraction's), printed in clang's form (`file:line:col: error: message`).
    Refused(Vec<Diag>),
}

/// The refusals of a [`LoadError::Refused`] as they print, one per line.
pub fn refusal_lines(ds: &[Diag]) -> String {
    ds.iter()
        .map(Diag::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the loader did (for the corpus driver and the unit tests).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoadInfo {
    /// User-abstraction instances inlined (nested ones included).
    pub instances: usize,
    /// Every abstraction file loaded, in parse order (one entry per instance).
    pub files: Vec<String>,
    /// `$` atoms resolved at parse time (object class / args, array names, atom boxes).
    pub(crate) resolved_atoms: usize,
    /// The `$0` of every user-abstraction instance, in parse order (root = 1001 is not listed): hvcc's
    /// counter in hvcc mode, Pd's (the root + k for the k-th instance) in the pd modes.
    pub(crate) dollar_zeros: Vec<u32>,
    /// `#X coords` records dropped from inlined abstraction files (graph-on-parent is
    /// display-only for hvcc, fm1 [G1]).
    pub(crate) dropped_coords: usize,
    /// The warnings of the load, named, each placed ([`Warning::at`]: its file, line and column, made by
    /// [`Warning::in_file`]) and its text starting `<file>:<line>:<col>: ` (`libpd` / `pdlang` mode: every
    /// `#X connect` dropped because a box, outlet or inlet it names does not exist, [`bad_connects`], and every
    /// `#X connect` repeating an earlier one of its canvas, [`dup_connects`], and every `#X` record of a selector
    /// the canvas has no method for, [`boxindex::XRecord::NoMethod`]; a box using a `$0` number as a value), in
    /// parse order per file. The loader prints nothing: its callers print or collect these.
    pub warnings: Vec<Warning>,
    /// hvcc mode's refusals of the same `#X connect`s (hvcc fails on them), placed in their files. They are
    /// reported only when nothing else refuses the patch first (`compile::build` checks them after the lowering), so
    /// every diagnostic hvcc mode gave before for such a patch is unchanged.
    pub hvcc_refusals: Vec<Diag>,
    /// The box of every `#X obj` node of the loaded patch, by node index: its file, line and column, box text,
    /// canvas position, sub-patch path and abstraction instance chain (the driver places a lowering message
    /// naming the node there). A node whose box is not found has none.
    pub places: std::collections::BTreeMap<usize, Place>,
}

/// Classes whose `$` args are NOT resolved in the ROOT file in hvcc mode (the pre-S6 refusal stays): a signal
/// delay-line name (corpus-errors row `herr33_h4_dollar`; what hvcc names the table then is not measured). libpd /
/// pdlang mode resolves them like any arg.
/// `print` LEFT this list -- its label is resolved like any arg, as
/// hvcc does (measured, ctlstrict/logs/labels_hvcc.log: `print a\$1` -> `a0`,
/// `print a\$0` -> `a1001` at the root).
const DOLLAR_HELD: &[&str] = &["delwrite~", "delread~", "delread4~", "vd~"];

/// Which creation arguments of a vanilla class are names its Pd constructor only binds or looks up (a send /
/// receive name, a delay line, a table, a value, a GUI's send / receive / label): a `$0` there makes the name
/// unique to its canvas and no number of it reaches the patch's output, so it gets no `dollar-zero-value`
/// warning. Every other class's argument is a value.
#[derive(Clone, Copy)]
enum NameArgs {
    /// The first argument.
    First,
    /// Every argument (Pd 0.56's table signal objects take a list of table names, `arrayvec_init`).
    All,
    /// An IEM GUI's send, receive and label names, the three arguments from this index (`iemgui_new_getnames`).
    Iem(usize),
    /// `array` / `text`: `define`'s first symbol after its flags, else the name after the sub-command (or the
    /// struct and field of `-s`).
    ArrayText,
}

/// The classes with name arguments, each with its constructor in Pd 0.56-5's source (at f009fd8d).
const DOLLAR_ZERO_NAMES: &[(&[&str], NameArgs, &str)] = &[
    (
        &["s", "send"],
        NameArgs::First,
        "src/x_connective.c:286 send_new",
    ),
    (
        &["r", "receive"],
        NameArgs::First,
        "src/x_connective.c:348 receive_new",
    ),
    (
        &["v", "value"],
        NameArgs::First,
        "src/x_connective.c:1653 value_new",
    ),
    (
        &["s~", "send~"],
        NameArgs::First,
        "src/d_global.c:25 sigsend_new",
    ),
    (
        &["r~", "receive~"],
        NameArgs::First,
        "src/d_global.c:120 sigreceive_new",
    ),
    (
        &["catch~"],
        NameArgs::First,
        "src/d_global.c:249 sigcatch_new",
    ),
    (
        &["throw~"],
        NameArgs::First,
        "src/d_global.c:338 sigthrow_new",
    ),
    (
        &["delwrite~"],
        NameArgs::First,
        "src/d_delay.c:90 sigdelwrite_new",
    ),
    (
        &["delread~"],
        NameArgs::First,
        "src/d_delay.c:224 sigdelread_new",
    ),
    (
        &["delread4~", "vd~"],
        NameArgs::First,
        "src/d_delay.c:330 sigvd_new",
    ),
    (
        &["tabread"],
        NameArgs::First,
        "src/d_array.c:828 tabread_new",
    ),
    (
        &["tabread4"],
        NameArgs::First,
        "src/d_array.c:896 tabread4_new",
    ),
    (
        &["tabwrite"],
        NameArgs::First,
        "src/d_array.c:951 tabwrite_new",
    ),
    (
        &["tabosc4~"],
        NameArgs::First,
        "src/d_osc.c:439 tabosc4_tilde_new",
    ),
    (&["table"], NameArgs::First, "src/x_array.c:67 table_new"),
    (
        &["namecanvas"],
        NameArgs::First,
        "src/x_misc.c:141 namecanvas_new",
    ),
    (
        &[
            "tabread~",
            "tabread4~",
            "tabwrite~",
            "tabplay~",
            "tabsend~",
            "tabreceive~",
        ],
        NameArgs::All,
        "src/d_array.c:129 arrayvec_init",
    ),
    (
        &["array"],
        NameArgs::ArrayText,
        "src/x_array.c:842 arrayobj_new, 101 array_define_new, 380 the clients' `-s`",
    ),
    (
        &["text"],
        NameArgs::ArrayText,
        "src/x_text.c:1836 text_new, 268 text_define_new, 627 text_client_argparse",
    ),
    (&["bng"], NameArgs::Iem(4), "src/g_bang.c:378"),
    (&["tgl", "toggle"], NameArgs::Iem(2), "src/g_toggle.c:341"),
    (
        &["nbx", "my_numbox"],
        NameArgs::Iem(6),
        "src/g_numbox.c:701",
    ),
    (
        &["hsl", "vsl", "hslider", "vslider"],
        NameArgs::Iem(6),
        "src/g_slider.c:717",
    ),
    (
        &[
            "hradio",
            "vradio",
            "rdb",
            "radiobut",
            "radiobutton",
            "hdl",
            "vdl",
        ],
        NameArgs::Iem(4),
        "src/g_radio.c:631",
    ),
    (&["vu"], NameArgs::Iem(1), "src/g_vumeter.c:530"),
    (
        &["cnv", "my_canvas"],
        NameArgs::Iem(3),
        "src/g_mycanvas.c:269",
    ),
    (
        &["else/canvas.setname"],
        NameArgs::First,
        "ELSE Source/Control/canvas.setname.c:62 canvas_setname_new",
    ),
];

/// Whether creation argument `i` of a `class` box with arguments `args` (resolved) is a name only
/// ([`DOLLAR_ZERO_NAMES`]). The bare `canvas.setname` is ELSE's only where the compile loads ELSE
/// ([`elsevar::is_canvas_setname_class`]).
fn dollar_zero_name_arg(class: &str, args: &[String], i: usize) -> bool {
    let class = if elsevar::is_canvas_setname_class(class) {
        "else/canvas.setname"
    } else {
        class
    };
    let Some((_, how, _)) = DOLLAR_ZERO_NAMES
        .iter()
        .find(|(cs, _, _)| cs.contains(&class))
    else {
        return false;
    };
    match *how {
        NameArgs::First => i == 0,
        NameArgs::All => true,
        NameArgs::Iem(at) => (at..at + 3).contains(&i),
        NameArgs::ArrayText => {
            let sub = args.first().map(String::as_str);
            let named = matches!(sub, Some("d" | "define"));
            if named || sub.is_none_or(|s| s.parse::<f64>().is_ok()) {
                // `define` is also the box with no sub-command (no argument, or a number first: `arrayobj_new`,
                // `text_new`); flags first (`-yrange` / `-pix` take two numbers)
                let mut j = usize::from(named);
                while let Some(a) = args.get(j).filter(|a| a.starts_with('-')) {
                    j += if a == "-yrange" || a == "-pix" { 3 } else { 1 };
                }
                i == j
            } else if args.get(1).map(String::as_str) == Some("-s") {
                i == 2 || i == 3
            } else {
                i == 1
            }
        }
    }
}

/// The `$<digits>` indices of the raw token `raw`'s escaped dollars (`\$0-x` -> `[0]`), in order.
fn escaped_dollars(raw: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(at) = rest.find("\\$") {
        rest = &rest[at + 2..];
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if let Ok(m) = rest[..n].parse() {
            out.push(m);
        }
        rest = &rest[n..];
    }
    out
}

/// THE front end of the `pdlang` binary: [`parse_patch_file`], plus
/// hvcc's abstraction loading and parse-time `$` resolution (DESIGN-parser §2.3 / §2.4):
/// * every `#X obj` class is looked up as hvcc does ([A4] [A8]): `CLASS.pd` in the directory of
///   the file being parsed, then in every search path LAST ADDED FIRST (`search_paths[0]` = the
///   root file's dir; a ROOT-canvas `#X declare -path D` of the ROOT file appends `root/D` when
///   it is a directory, in record order, [A3] [A15]). A user abstraction shadows every built-in
///   (hvcc's rule; `libpd` / `pdlang` mode: [`load_patch_file_mode`]).
///   A file already on the call stack is REFUSED: hvcc's guard ([A20]) never fires in the pinned
///   hvcc and it fails at Python's recursion limit (`recursion_check.py`).
/// * `$0` = hvcc's counter: 1001 for the root, +1 per `graph_from_file` in parse order ([A2]
///   [A5]) — every user abstraction AND every hvcc library abstraction instance (`HVCC_LIB_COST`,
///   measured from hvcc itself, nested library files included). `libpd` / `pdlang` mode counts as Pd
///   does (src/g_canvas.c 495-506): the root and each user-abstraction instance only, the library cost
///   never.
/// * `\$N` in an object's class / args, an `#X array` name, an atom box's args and an `@hv_obj`
///   restore's args is replaced by `str(graph_args[N])` (`[$0] + the instance's resolved args`),
///   else `0` ([A16]); message boxes and comments are untouched (run-time, [A23]).
/// * each instance is inlined as a sub-canvas (its own records, `$`-resolved) closed by an
///   `#X restore x y pd` in the parent, then flattened by the existing control `pd` flattening
///   (inlet / outlet ranked by x, [A19]); its canvas depth is the parent's + 1 ([A21] [A22]).
///
/// A file with no user abstraction and no `$` to resolve takes EXACTLY the
/// [`parse_patch_file`] path (byte-identical output). Anything not modelled is refused with a
/// positioned error (never dropped): a `pd @hv_obj` box of a type pdlang does not collapse, an
/// hvcc IR object, at the box ([`hv_ir_box`]), an abstraction pdlang cannot flatten (a sub-canvas
/// not closed by `pd` / `graph`, a `pd @hv_obj log2` / `log10` box with arguments), recursion, a `@hv_arg` default, a `$` value that does not
/// splice as one plain atom, an ambiguous `$1` / `$10` replacement, a user file shadowing a name
/// an hvcc library abstraction looks up, a class whose `$0` cost depends on its args.
pub fn load_patch_file(path: &str, text: &str) -> Result<Patch, LoadError> {
    load_patch_file_info(path, text).map(|(p, _)| p)
}

/// [`load_patch_file`] plus what it did.
pub fn load_patch_file_info(path: &str, text: &str) -> Result<(Patch, LoadInfo), LoadError> {
    load_with(path, text, false, Vec::new())
}

/// [`load_patch_file_info`] with the class lookup of `compat`. In
/// `libpd` / `pdlang` mode a box whose name vanilla Pd 0.56-5 creates ([`crate::vanilla_classes`]) is that
/// built-in class and is never inlined from a `NAME.pd` (Pd's order, measured in libpd), and an hvcc library
/// abstraction's look-up of such a
/// name in the user's search paths is not refused; every other name follows hvcc's lookup above. hvcc mode
/// is exactly [`load_patch_file_info`] (hvcc's abstraction-first rule). The driver and the render
/// commands load through this; every other caller keeps hvcc's rule.
pub fn load_patch_file_mode(
    path: &str,
    text: &str,
    compat: crate::pdparse::CompatMode,
) -> Result<(Patch, LoadInfo), LoadError> {
    load_patch_file_include(path, text, compat, &[])
}

/// [`load_patch_file_mode`] plus the command line's `-I <dir>` abstraction folders, in
/// command-line order (DESIGN-parser §2.20). A dir that is not a directory is ignored (clang, hvcc's
/// `add_absolute_search_directory`, Pd's failed open). With no dir this is exactly [`load_patch_file_mode`].
/// * hvcc mode follows hvcc's `-p` (`pd2hv.py` adds each before `graph_from_file` appends the root dir): the
///   dirs come FIRST in hvcc's `search_paths`, so a class is looked up in the file's own dir, the root file's
///   `declare -path` dirs (last first), the root dir, then the `-I` dirs LAST FIRST.
/// * `libpd` / `pdlang` mode follows Pd 0.56-5's global search path (`libpd_add_to_search_path`,
///   `canvas_path_iterate`): after every lookup of today the `-I` dirs in ORDER; and a root `declare -path D`
///   that is not a folder of the root dir is the first `-I` dir holding `D` (`canvas_path`).
pub fn load_patch_file_include(
    path: &str,
    text: &str,
    compat: crate::pdparse::CompatMode,
    include: &[String],
) -> Result<(Patch, LoadInfo), LoadError> {
    let dirs: Vec<std::path::PathBuf> = include
        .iter()
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_dir())
        .collect();
    let pd_reading = compat.rules().atom_reading() == crate::compat::AtomReading::PdBinbuf;
    load_with(path, text, pd_reading, dirs)
}

/// libpd / pdlang mode: vanilla Pd's `page` is an alias of `pd` (src/g_canvas.c:2188, `class_addcreator` of
/// `subcanvas_new`), so a sub-canvas closed by `#X restore x y page ...` is read as one closed by `#X restore x y pd
/// ...`: the fifth word of each such record becomes `pd`. A text without one is returned as it is.
pub(crate) fn pd_page_restores(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("page") {
        return std::borrow::Cow::Borrowed(text);
    }
    // The byte range of the fifth word of a record that reads `#X restore x y page`, if it is one.
    let page_word = |rec: &str, at: usize| -> Option<(usize, usize)> {
        let mut words = Vec::with_capacity(5);
        let mut start = None;
        for (i, c) in rec.char_indices().chain(std::iter::once((rec.len(), ' '))) {
            if c.is_whitespace() {
                if let Some(s) = start.take() {
                    words.push((s, i));
                    if words.len() == 5 {
                        break;
                    }
                }
            } else if start.is_none() {
                start = Some(i);
            }
        }
        let w = |k: usize| words.get(k).map(|&(s, e)| &rec[s..e]);
        let fifth = w(4)?;
        (w(0) == Some("#X") && w(1) == Some("restore") && (fifth == "page" || fifth == "page,"))
            .then(|| (at + words[4].0, at + words[4].0 + 4))
    };
    let b = text.as_bytes();
    let mut spans = Vec::new();
    let mut start = 0;
    for i in 0..=b.len() {
        if i == b.len() || (b[i] == b';' && (i == 0 || b[i - 1] != b'\\')) {
            if let Some(s) = page_word(&text[start..i], start) {
                spans.push(s);
            }
            start = i + 1;
        }
    }
    if spans.is_empty() {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (s, e) in spans {
        out.push_str(&text[at..s]);
        out.push_str("pd");
        at = e;
    }
    out.push_str(&text[at..]);
    std::borrow::Cow::Owned(out)
}

/// What follows the box text in the refusal of an hvcc IR box ([`hv_ir_box`]).
pub const HV_IR_OBJECT_REFUSAL: &str =
    "an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not \
     hvcc's internal IR (a `pd @hv_obj` box is supported only as hvcc's `log2` / `log10`)";

/// The refusal of the first `pd @hv_obj <type>` box of `f`, in file order, whose `<type>` is not one pdlang collapses
/// ([`pdparse::HV_OBJ_COLLAPSED`]; with or without arguments, a `log2` / `log10` box is read as it always was). pd2hv
/// makes such a box a Heavy object of `<type>`, an object of hvcc's internal IR, which is a non-goal: pdlang reads the
/// box's canvas as a sub-patch and keeps no type for it, so a later check would trip over it with a text that does not
/// name it. A box inside another `pd @hv_obj` canvas is not a box of the patch (pd2hv ignores the contents). The
/// position is the `pd` atom of the box's `#X restore` record (as a box's class atom places a lowering message).
/// `pd`: libpd / pdlang mode's wording ([`PD_HV_IR_OBJECT_REFUSAL`]).
pub(crate) fn hv_ir_box_mode(f: &PdFile, pd: bool) -> Option<Diag> {
    let is_hv = |c: CanvasId| matches!(f.canvases[c].kind, CanvasKind::HvObj { .. });
    let inside_hv = |c: &Canvas| {
        let mut p = c.parent;
        while let Some(q) = p {
            if is_hv(q) {
                return true;
            }
            p = f.canvases[q].parent;
        }
        false
    };
    let ri = f
        .canvases
        .iter()
        .filter(|c| match &c.kind {
            CanvasKind::HvObj { ty, .. } => {
                !ty.as_deref()
                    .is_some_and(|t| pdparse::HV_OBJ_COLLAPSED.contains(&t))
                    && !inside_hv(c)
            }
            _ => false,
        })
        .filter_map(|c| c.restore)
        .min()?;
    let r = &f.records[ri];
    let text: Vec<&str> = r.atoms.iter().skip(4).map(|t| t.text.as_str()).collect();
    let d = diag(
        Severity::Error,
        r.atoms.get(4).map(|t| t.start).unwrap_or(r.start),
        "hv-ir-object",
        format!(
            "`{}`: {}",
            text.join(" "),
            if pd {
                PD_HV_IR_OBJECT_REFUSAL
            } else {
                HV_IR_OBJECT_REFUSAL
            }
        ),
    );
    Some(d.code(if pd {
        Code::ClassNotLowered
    } else {
        Code::HvccIrObject
    }))
}

/// [`hv_ir_box_mode`] with hvcc mode's text.
#[cfg(test)]
pub(crate) fn hv_ir_box(f: &PdFile) -> Option<Diag> {
    hv_ir_box_mode(f, false)
}

/// libpd / pdlang mode's [`HV_IR_OBJECT_REFUSAL`]: the same refusal, said as what Pd makes of the box. Only a box
/// whose canvas holds no box (nothing, or comments only) gets it: one holding a box is compiled as Pd's sub-patch
/// ([`HV_OBJ_SUBPATCH_TEXT`]).
pub const PD_HV_IR_OBJECT_REFUSAL: &str =
    "a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but \
     `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c \
     `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than \
     compile it as one";

/// libpd / pdlang mode: what follows the box text in the `hv-obj-subpatch` warning, at the first `pd @hv_obj
/// <type>` box of a file whose canvas holds a box.
pub const HV_OBJ_SUBPATCH_TEXT: &str =
    "compiled as Pd compiles it, a sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`), from the boxes \
     its canvas holds, not as the hvcc IR object it names";

/// Does canvas `c` hold a box directly (records of `records`): an object, message, atom box, array, scalar or a nested
/// canvas (its `#X restore` record is one of `c`'s)? A comment (`#X text`), a wire or `#X coords` is no box.
fn has_box(records: &[Rec], c: CanvasId) -> bool {
    records.iter().any(|r| {
        r.canvas == Some(c)
            && r.text(0) == Some("#X")
            && matches!(
                r.text(1),
                Some(
                    "obj"
                        | "msg"
                        | "floatatom"
                        | "symbolatom"
                        | "listbox"
                        | "array"
                        | "scalar"
                        | "restore"
                )
            )
    })
}

/// libpd / pdlang mode: the `hv-obj-subpatch` warning of `f`, at the first `pd @hv_obj <type>` box in file order
/// that Pd's reading made a sub-patch ([`has_box`]), with how many more the file holds.
fn hv_obj_subpatch_warning(f: &PdFile) -> Option<(usize, Warning)> {
    let rs: Vec<usize> = f
        .canvases
        .iter()
        .filter(|c| matches!(&c.kind, CanvasKind::Subpatch { name } if name.as_deref() == Some("@hv_obj")))
        .filter_map(|c| c.restore)
        .collect();
    let ri = *rs.iter().min()?;
    let r = &f.records[ri];
    let pos = r.atoms.get(4).map(|t| t.start).unwrap_or(r.start);
    let text: Vec<&str> = r.atoms.iter().skip(4).map(|t| t.text.as_str()).collect();
    let more = match rs.len() - 1 {
        0 => String::new(),
        n => format!(" (and {} more such box(es) of this file)", n),
    };
    Some((
        pos.offset,
        Warning::in_file(
            crate::diag::HV_OBJ_SUBPATCH,
            &f.path,
            pos.line,
            pos.col,
            format_args!("`{}`: {}{}", text.join(" "), HV_OBJ_SUBPATCH_TEXT, more),
        ),
    ))
}

/// The not-lowered text of class `c` in libpd / pdlang mode: docs/VANILLA-SCOPE.md's reason for an excluded or a
/// deferred vanilla class, "not lowered yet" for another vanilla class, and Pd's own outcome for a class vanilla Pd
/// does not have.
pub fn pd_class_text(c: &str) -> String {
    if let Some((why, _)) = PD_EXCLUDED.iter().find(|(_, cs)| cs.contains(&c)) {
        format!(
            "class `{c}` is not lowered by pdlang: {why}, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, \
             \"Excluded\")"
        )
    } else if PD_DEFERRED.contains(&c) {
        format!(
            "class `{c}` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until \
             the core objects are built (docs/VANILLA-SCOPE.md, \"Deferred\")"
        )
    } else if crate::vanilla_classes::is_vanilla_class(c) {
        format!("class `{c}` is not lowered by pdlang yet (a vanilla Pd class)")
    } else {
        format!(
            "class `{c}` is not lowered by pdlang: it is not a vanilla Pd class (vanilla Pd without the library that \
             defines it posts \"{c} ... couldn't create\" and keeps an empty box)"
        )
    }
}

/// Whether [`pd_class_text`] of `c` says only that the class is not lowered: not that it is outside pdlang's scope,
/// as it says of an excluded or a deferred class.
pub fn pd_class_not_lowered(c: &str) -> bool {
    !PD_EXCLUDED.iter().any(|(_, cs)| cs.contains(&c)) && !PD_DEFERRED.contains(&c)
}

/// docs/VANILLA-SCOPE.md's "Excluded" table by class (a row's first word): (why, classes).
pub const PD_EXCLUDED: &[(&str, &[&str])] = &[
    (
        "it needs the Pd editor, the keyboard or a dialog",
        &["savepanel", "pdcontrol", "namecanvas"],
    ),
    (
        "it needs the file system",
        &[
            "file",
            "textfile",
            "qlist",
            "soundfiler",
            "readsf~",
            "writesf~",
        ],
    ),
    (
        "it draws data structures, which need the canvas and its scalars",
        &[
            "struct",
            "template",
            "drawpolygon",
            "drawcurve",
            "filledpolygon",
            "filledcurve",
            "plot",
            "drawtext",
            "drawsymbol",
            "drawnumber",
            "pointer",
            "vpointer",
            "get",
            "set",
            "element",
            "getsize",
            "setsize",
            "append",
            "scalar",
        ],
    ),
    (
        "it needs sockets, a child process or wall-clock time",
        &["netsend", "netreceive", "cputime", "realtime", "pd~"],
    ),
    (
        "it writes the host process's standard output, which a compiled patch does not own",
        &["stdout"],
    ),
    (
        "it is libpd's own receive hook, not a Pd object",
        &["libpd_receive"],
    ),
    (
        "it carries multichannel signals, and pdlang's signal connections are mono",
        &["snake~", "snake_in~", "snake_out~"],
    ),
];

/// docs/VANILLA-SCOPE.md's "Deferred" table: the `extra/` externals.
pub const PD_DEFERRED: &[&str] = &[];

fn load_with(
    path: &str,
    text: &str,
    builtin_first: bool,
    include: Vec<std::path::PathBuf>,
) -> Result<(Patch, LoadInfo), LoadError> {
    let text: &str = &if builtin_first {
        pd_page_restores(text)
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    let root = Rc::new(PdFile::parse_for(path, text, builtin_first));
    let mut base = root
        .to_patch_ties(PRODUCTION, builtin_first)
        .map_err(LoadError::Parse)?;
    base.arrays = array_decls(&root);
    if builtin_first {
        pdparse::pd_atom_names(&mut base);
    }
    let dir = std::path::Path::new(path)
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_default();
    // hvcc's `-p` dirs precede the root dir in `search_paths` (§2.20); Pd's global path is
    // searched after everything else, in order (`global`).
    let (search, global) = if builtin_first {
        (vec![dir.clone()], include)
    } else {
        let mut s = include;
        s.push(dir.clone());
        (s, Vec::new())
    };
    let mut ex = Expander {
        counter: 1000,
        root_dir: dir,
        global,
        search,
        stack: vec![canon(std::path::Path::new(path))],
        errs: Vec::new(),
        info: LoadInfo::default(),
        argdep: None,
        first_abs: None,
        builtin_first,
        chain: Rc::new(Vec::new()),
        zero_args: Vec::new(),
        zero_warned: Default::default(),
    };
    // the user-file record each record of the inlined text came from, by its offset there
    let mut origins: Vec<(usize, Origin)> = Vec::new();
    // the root patch's canvas environment: the `$0` `expand` takes, no arguments
    let virt = elseargs::in_instance(ex.counter + 1, Vec::new(), || {
        ex.expand(&root, &[], true, &mut origins)
    });
    if !ex.errs.is_empty() {
        return Err(LoadError::Refused(ex.errs));
    }
    if virt.is_none() {
        let none = Rc::new(Vec::new());
        ex.info.places = places::build(&base, &root, |ri| {
            Some(Origin {
                file: root.clone(),
                rec: ri,
                chain: none.clone(),
            })
        });
        return Ok((base, ex.info));
    }
    let virt = virt.expect("changed");
    let by_offset: std::collections::HashMap<usize, Origin> = origins.into_iter().collect();
    let vf = PdFile::parse_for(path, &virt, builtin_first);
    // A canvas of the inlined text is an abstraction instance when its `#X restore` came from the abstraction's
    // `#X obj` box ([`Expander::instance`]); a `[pd]` sub-patch's came from its own `#X restore`.
    let abs: Vec<bool> = vf
        .canvases
        .iter()
        .map(|c| {
            c.restore
                .and_then(|ri| by_offset.get(&vf.records[ri].start.offset))
                .map(|o| !matches!(o.file.records[o.rec].role, Role::Restore(_)))
                .unwrap_or(false)
        })
        .collect();
    let mut patch = if ex.info.instances > 0 {
        match legacy::flattened_with_arrays(&vf, PRODUCTION, builtin_first, &abs) {
            Ok(Some(p)) => p,
            Err(e) => return Err(LoadError::Parse(e)),
            Ok(None) => {
                // Under Compat::Hvcc an `#X array`, `#A`, `#X coords` or a `graph` canvas does
                // not stop the flattening (hvcc_quotes101.txt BE01-BE05), so this text names only what does (pdtree.rs `legacy::nested`).
                let (msg, at, file) = ex.first_abs.clone().expect("an instance");
                return Err(LoadError::Refused(vec![diag(
                    Severity::Error,
                    at,
                    "abstraction-unflattenable",
                    format!(
                        "{}: pdlang inlines a user abstraction only where the `pd` flattening \
                         applies (every sub-canvas closed by `#X restore x y pd ...` or `graph`, \
                         and every `pd @hv_obj log2` / `log10` box bare: no argument, no sub-canvas \
                         inside), so this patch is refused",
                        msg
                    ),
                )
                .in_file(&file)]));
            }
        }
    } else {
        vf.to_patch_ties(PRODUCTION, builtin_first)
            .map_err(LoadError::Parse)?
    };
    // The `#X array` records of the `$`-resolved file ([A16], [P3]).
    patch.arrays = array_decls(&vf);
    if builtin_first {
        pdparse::pd_atom_names(&mut patch);
    }
    ex.info.places = places::build(&patch, &vf, |ri| {
        by_offset.get(&vf.records[ri].start.offset).cloned()
    });
    Ok((patch, ex.info))
}

/// hvcc's `libs/pd/poly.pd`, byte for byte: hvcc builds a `poly` box from it, as from a user abstraction.
const EMBEDDED_POLY: &str = include_str!("hvcc_poly.pd");

/// The path the embedded `poly.pd` goes by in the expansion and in diagnostics: no such directory exists, so the
/// body's own class lookups (its dir first, then the search paths) find nothing there.
const EMBEDDED_POLY_PATH: &str = "/<hvcc libs/pd>/poly.pd";

/// The text of the abstraction file `p`: the embedded `poly.pd` for [`EMBEDDED_POLY_PATH`], else the file.
fn read_abstraction(p: &std::path::Path) -> std::io::Result<String> {
    if p == std::path::Path::new(EMBEDDED_POLY_PATH) {
        Ok(EMBEDDED_POLY.to_string())
    } else {
        std::fs::read_to_string(p)
    }
}

fn canon(p: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// hvcc's `$0` cost of one instance of `class` that is NOT a user abstraction
/// ([`HVCC_LIB_COST`]; programmatic classes, float literals and unknown classes cost 0).
pub(crate) fn hvcc_lib_cost(class: &str) -> Option<(u32, bool, &'static [&'static str])> {
    HVCC_LIB_COST
        .iter()
        .find(|(n, ..)| *n == class)
        .map(|(_, c, a, f)| (*c, *a, *f))
}

// ---------------------------------------------------------------------------------------------
// What the public driver (`crates/pdlang-driver/src/driver/`) asks the
// front end BEFORE it lowers: which object classes does the file use that pdlang has never heard
// of, and where is the object / connection a lowering message talks about. Nothing here is called
// by `load_patch_file` or by the `render-emit-*` commands, so their output is unchanged.
// ---------------------------------------------------------------------------------------------

/// The object classes of vanilla Pure Data (the core objects of Pd 0.54 and the `extra/`
/// externals that ship with it) that are NOT hvcc's: with [`HVCC_PD_CLASSES`] and the names in
/// [`HVCC_LIB_COST`] (hvcc's whole surface, measured from its sources by `gen_libcost.py`) this is
/// the set of classes the driver calls KNOWN (hvcc's surface is a subset of vanilla's).
/// A known class pdlang cannot lower yet is "unsupported"; a class in none of the sets is
/// "unknown" (a typo, or a third-party external, which is a non-goal).
#[rustfmt::skip]
pub(crate) const VANILLA_PD_CLASSES: &[&str] = &[
    // control
    "bang", "b", "float", "f", "symbol", "int", "i", "send", "s", "receive", "r", "select", "sel",
    "route", "pack", "unpack", "trigger", "t", "spigot", "moses", "until", "print", "makefilename",
    "change", "swap", "value", "v", "delay", "del", "metro", "line", "timer", "cputime",
    "realtime", "pipe", "makenote", "stripnote", "poly", "bag", "random", "loadbang",
    "declare", "namecanvas", "pdcontrol", "key", "keyup", "keyname", "openpanel", "savepanel",
    "list", "array", "text", "qlist", "textfile", "binfile", "oscformat", "oscparse", "netsend",
    "netreceive", "file", "clone", "pd", "inlet", "outlet", "table", "tabread", "tabwrite",
    "tabread4", "tabplay", "tabreceive", "tabsend", "soundfiler", "stdout",
    // arithmetic and maths
    "+", "-", "*", "/", "pow", "==", "!=", ">", "<", ">=", "<=", "&", "&&", "|", "||", "%", "<<",
    ">>", "mod", "div", "wrap", "abs", "sqrt", "exp", "log", "sin", "cos", "tan", "atan", "atan2",
    "mtof", "ftom", "powtodb", "dbtopow", "rmstodb", "dbtorms", "max", "min", "clip", "expr",
    // MIDI and system
    "midiin", "midiout", "noteout", "notein", "ctlin", "ctlout", "pgmin", "pgmout", "bendin",
    "bendout", "touchin", "touchout", "polytouchin", "polytouchout", "midirealtimein",
    "midiclkin", "sysexin",
    // data structures
    "struct", "pointer", "get", "set", "element", "getsize", "setsize", "append", "scalar", "plot",
    "drawpolygon", "filledpolygon", "drawcurve", "filledcurve", "drawnumber", "drawsymbol",
    // GUI
    "bng", "tgl", "nbx", "hsl", "vsl", "hradio", "vradio", "vu", "cnv",
    // signal
    "osc~", "phasor~", "cos~", "tabosc4~", "noise~", "*~", "+~", "-~", "/~", "max~",
    "min~", "clip~", "wrap~", "abs~", "sqrt~", "rsqrt~", "q8_sqrt~", "q8_rsqrt~", "exp~", "log~",
    "pow~", "mtof~", "ftom~", "dbtorms~", "rmstodb~", "powtodb~", "dbtopow~", "lop~", "hip~",
    "bp~", "vcf~", "slop~", "biquad~", "rpole~", "rzero~", "rzero_rev~", "cpole~", "czero~",
    "czero_rev~", "env~", "snapshot~", "sig~", "line~", "vline~", "delwrite~", "delread~",
    "delread4~", "vd~", "tabwrite~", "tabread~", "tabread4~", "tabsend~", "tabreceive~",
    "tabplay~", "adc~", "dac~", "block~", "switch~", "fft~", "ifft~", "rfft~", "rifft~", "framp~",
    "print~", "readsf~", "writesf~", "bang~", "samplerate~", "samphold~", "catch~", "throw~",
    "send~", "receive~", "s~", "r~", "expr~", "fexpr~", "inlet~", "outlet~",
    // extra/ externals shipped with Pd
    "sigmund~", "bonk~", "fiddle~", "choice", "loop~", "lrshift~", "pique", "pd~",
];

/// `true` when `class` is in hvcc's surface or in vanilla Pd (see [`VANILLA_PD_CLASSES`]), or is
/// a name vanilla Pd 0.56-5 creates ([`crate::vanilla_classes::is_vanilla_class`]): such a box is
/// refused by the lowering, never reported as an unknown class.
pub(crate) fn is_known_class(class: &str) -> bool {
    HVCC_PD_CLASSES.contains(&class)
        || HVCC_LIB_COST.iter().any(|(n, ..)| *n == class)
        || VANILLA_PD_CLASSES.contains(&class)
        || crate::vanilla_classes::is_vanilla_class(class)
}

/// Levenshtein distance of two class names (bytes: the names are ASCII in practice).
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur.push(sub.min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The known class closest to `class` (clang's "did you mean"): within 2 edits, 1 for a name of
/// 3 bytes or fewer; ties go to hvcc's surface, then to the shorter name, then alphabetically.
/// It scans every known class, so a caller asks it only for the boxes it reports.
pub fn suggest_class(class: &str, user_classes: &[String]) -> Option<String> {
    let limit = if class.len() <= 3 { 1 } else { 2 };
    let hvcc =
        |n: &str| HVCC_PD_CLASSES.contains(&n) || HVCC_LIB_COST.iter().any(|(m, ..)| *m == n);
    HVCC_PD_CLASSES
        .iter()
        .copied()
        .chain(HVCC_LIB_COST.iter().map(|(n, ..)| *n))
        .chain(VANILLA_PD_CLASSES.iter().copied())
        .chain(user_classes.iter().map(|s| s.as_str()))
        .filter(|n| *n != class && !n.contains(' '))
        .map(|n| (edit_distance(class, n), !hvcc(n), n.len(), n))
        .filter(|(d, ..)| *d <= limit)
        .min()
        .map(|(.., n)| n.to_string())
}

/// An object box whose class is neither in hvcc's surface nor in vanilla Pd nor a user
/// abstraction of the patch ([`unknown_classes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownClass {
    /// The class as written (unescaped).
    pub class: String,
    /// Line:column of the class atom.
    pub pos: Pos,
    /// The canvas the box is in, and its ordinal there (Pd's "object N").
    pub canvas: CanvasId,
    pub ordinal: usize,
    /// Canvas coordinates of the box.
    pub x: Option<f64>,
    pub y: Option<f64>,
}

/// Every `#X obj` of `f` (all canvases) whose class is not known: neither in hvcc's surface, nor
/// in vanilla Pd, nor one of `user_classes` (the stems of the abstraction files the loader found).
/// An empty box, a number, a `$` class and a class written with an `@hv_` prefix are skipped.
pub fn unknown_classes(f: &PdFile, user_classes: &[String]) -> Vec<UnknownClass> {
    let mut out = Vec::new();
    for c in &f.canvases {
        for it in &c.items {
            let ItemKind::Obj {
                class: Some(tok), ..
            } = &it.kind
            else {
                continue;
            };
            if tok.kind != Kind::Symbol || tok.text.starts_with("@hv_") {
                continue;
            }
            let cls = tok.text.as_str();
            if is_known_class(cls) || user_classes.iter().any(|u| u == cls) {
                continue;
            }
            out.push(UnknownClass {
                class: cls.to_string(),
                pos: tok.start,
                canvas: c.id,
                ordinal: it.ordinal,
                x: it.x,
                y: it.y,
            });
        }
    }
    out
}

/// Where in the ROOT canvas of a file something is (the driver's lowering messages speak of
/// `node N`, hvcc's object ordinal, and of connections between ordinals).
impl PdFile {
    /// `true` when ordinals of the root canvas are also the lowering's node numbers: a root
    /// canvas with no sub-patch box (a flattened or inlined one renumbers the nodes).
    pub fn root_is_flat(&self) -> bool {
        self.canvases
            .first()
            .is_some_and(|c| c.items.iter().all(|i| !matches!(i.kind, ItemKind::Sub(_))))
    }

    /// The item with ordinal `n` in the root canvas.
    pub fn root_item(&self, n: usize) -> Option<&Item> {
        self.canvases.first()?.items.get(n)
    }

    /// The class of an `#X obj` item (`None` for any other item or an empty box).
    pub fn item_class(item: &Item) -> Option<&str> {
        match &item.kind {
            ItemKind::Obj {
                class: Some(tok), ..
            } => Some(tok.text.as_str()),
            _ => None,
        }
    }

    /// The first `#X obj` of the root canvas whose class is `class`.
    pub fn root_item_of_class(&self, class: &str) -> Option<&Item> {
        self.canvases
            .first()?
            .items
            .iter()
            .find(|i| Self::item_class(i) == Some(class))
    }

    /// The `#X connect` of the root canvas from ordinal `src` to ordinal `dst`, inlet `inlet`.
    pub fn root_connect(&self, src: usize, dst: usize, inlet: InletIdx) -> Option<&Connect> {
        self.canvases
            .first()?
            .connects
            .iter()
            .find(|c| c.src == src && c.dst == dst && c.inlet == inlet)
    }

    /// Line `line` (1-based) of the source, without its line ending.
    pub fn source_line(&self, line: u32) -> Option<&str> {
        let n = (line as usize).checked_sub(1)?;
        self.src
            .split('\n')
            .nth(n)
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
    }
}

/// Classes of vanilla Pd / hvcc whose outlets are ALL signal outlets. A deliberately short list:
/// `snapshot~`, `env~`, `bang~`, `sigmund~` and the like have control outlets and are not in it.
#[rustfmt::skip]
const SIGNAL_OUTLET_CLASSES: &[&str] = &[
    "osc~", "phasor~", "noise~", "cos~", "tabosc4~", "sig~", "*~", "+~", "-~", "/~", "max~", "min~",
    "clip~", "wrap~", "abs~", "sqrt~", "rsqrt~", "q8_sqrt~", "q8_rsqrt~", "exp~", "log~", "pow~",
    "mtof~", "ftom~", "dbtorms~", "rmstodb~", "powtodb~", "dbtopow~", "lop~", "hip~", "bp~", "vcf~",
    "slop~", "biquad~", "rpole~", "rzero~", "rzero_rev~", "cpole~", "czero~", "czero_rev~", "line~",
    "vline~", "delread~", "delread4~", "vd~", "tabread~", "tabread4~", "adc~", "r~", "receive~",
    "catch~", "==~", "!=~", ">~", "<~", ">=~", "<=~", "fft~", "ifft~", "rfft~", "rifft~", "framp~",
];

/// Classes of vanilla Pd / hvcc with NO signal inlet: every inlet takes messages only. Again short
/// and certain (a class whose first inlet can take a signal in some form is not in it).
#[rustfmt::skip]
const CONTROL_INLET_CLASSES: &[&str] = &[
    "print", "f", "float", "i", "int", "symbol", "bang", "b", "sel", "select", "route", "pack",
    "unpack", "trigger", "t", "spigot", "moses", "until", "makefilename", "change", "swap", "value",
    "v", "delay", "del", "metro", "line", "timer", "pipe", "makenote", "stripnote", "poly", "bag",
    "random", "loadbang", "list", "send", "s", "receive", "r", "+", "-", "*", "/", "pow", "==",
    "!=", ">", "<", ">=", "<=", "&", "&&", "|", "||", "%", "<<", ">>", "mod", "div", "wrap", "abs",
    "sqrt", "exp", "log", "sin", "cos", "tan", "atan", "atan2", "mtof", "ftom", "powtodb", "dbtopow",
    "rmstodb", "dbtorms", "max", "min", "clip", "midiin", "midiout", "noteout", "notein", "ctlin",
    "ctlout", "pgmin", "pgmout", "bendin", "bendout", "touchin", "touchout", "tabread", "tabwrite",
    "tabread4", "tabplay", "tabsend", "tabreceive", "bng", "tgl", "nbx", "hsl", "vsl", "hradio",
    "vradio", "cnv",
];

/// A connection from a signal outlet to an inlet that takes messages only (Pd refuses it at load:
/// "can't connect signal outlet to control inlet").
#[derive(Debug, Clone, PartialEq)]
pub struct SignalIntoControl {
    /// The `#X connect` record.
    pub pos: Pos,
    pub canvas: CanvasId,
    pub src: usize,
    pub outlet: OutletIdx,
    pub src_class: String,
    pub dst: usize,
    pub inlet: InletIdx,
    /// The destination box as written: its class and arguments (`print c06`), or `message box`.
    pub dst_text: String,
    pub dst_x: Option<f64>,
    pub dst_y: Option<f64>,
}

/// Every connection of `f` (all canvases) from a signal outlet of a class in
/// [`SIGNAL_OUTLET_CLASSES`] to a class in [`CONTROL_INLET_CLASSES`] or a message box.
/// `user_classes` (abstraction names) shadow the built-ins and are skipped.
pub fn signal_into_control(f: &PdFile, user_classes: &[String]) -> Vec<SignalIntoControl> {
    let mut out = Vec::new();
    for c in &f.canvases {
        for k in &c.connects {
            let (Some(s), Some(d)) = (c.items.get(k.src), c.items.get(k.dst)) else {
                continue;
            };
            let Some(sc) = PdFile::item_class(s) else {
                continue;
            };
            if !SIGNAL_OUTLET_CLASSES.contains(&sc) || user_classes.iter().any(|u| u == sc) {
                continue;
            }
            let dst_text = match &d.kind {
                ItemKind::Obj {
                    class: Some(t),
                    args,
                } => {
                    if !CONTROL_INLET_CLASSES.contains(&t.text.as_str())
                        || user_classes.contains(&t.text)
                    {
                        continue;
                    }
                    let mut s = t.text.clone();
                    for a in args {
                        s.push(' ');
                        s.push_str(&a.text);
                    }
                    s
                }
                ItemKind::Msg { .. } => "message box".to_string(),
                _ => continue,
            };
            out.push(SignalIntoControl {
                pos: k.pos,
                canvas: c.id,
                src: k.src,
                outlet: k.outlet,
                src_class: sc.to_string(),
                dst: k.dst,
                inlet: k.inlet,
                dst_text,
                dst_x: d.x,
                dst_y: d.y,
            });
        }
    }
    out
}

/// hvcc's lets of each of its library abstractions (`libs/pd/<class>.pd`'s root-canvas `inlet(~)` /
/// `outlet(~)` objects), generated from the pinned hvcc by crates/pdlang-front/testdata/badconn/gen_hvlets.py.
#[allow(unreachable_pub)] // the generated file declares `pub` items
mod hvcc_liblets {
    include!("../testdata/badconn/hvlets.rs.txt");
}

/// `(inlets, outlets)` hvcc gives its library abstraction `class` (`None`: not one).
fn hvcc_lib_lets(class: &str) -> Option<(usize, usize)> {
    let t = hvcc_liblets::HVCC_LIB_LETS;
    t.binary_search_by(|(n, _, _)| n.as_bytes().cmp(class.as_bytes()))
        .ok()
        .map(|i| (t[i].1, t[i].2))
}

/// Vanilla Pd 0.56-5's inlet / outlet counts of every class it creates with no
/// arguments, as measured in libpd by the inventory `harness/forms/vanilla-0.56-5.tsv` (
/// its `inlets` / `outlets` columns; a two-word row such as `list split` is keyed by both words).
const VANILLA_FORMS_TSV: &str = include_str!("../../../harness/forms/vanilla-0.56-5.tsv");

/// The inventory's `name -> (inlets, outlets)` map ([`VANILLA_FORMS_TSV`], rows Pd creates).
fn vanilla_port_table() -> &'static std::collections::HashMap<String, (usize, usize)> {
    static T: std::sync::OnceLock<std::collections::HashMap<String, (usize, usize)>> =
        std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut lines = VANILLA_FORMS_TSV.lines();
        let head: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        let col = |n: &str| head.iter().position(|h| *h == n);
        let mut m = std::collections::HashMap::new();
        if let (Some(cn), Some(cp), Some(ci), Some(co)) =
            (col("name"), col("pd"), col("inlets"), col("outlets"))
        {
            for l in lines {
                let f: Vec<&str> = l.split('\t').collect();
                let get = |i: usize| f.get(i).copied().unwrap_or("");
                if get(cp) != "created" {
                    continue;
                }
                if let (Ok(i), Ok(o)) = (get(ci).parse::<usize>(), get(co).parse::<usize>()) {
                    m.insert(get(cn).to_string(), (i, o));
                }
            }
        }
        m
    })
}

/// Classes whose inlet / outlet counts depend on their arguments in a way [`vanilla_ports`] does not
/// model (expressions, data-structure fields, sound-file channels, iemgui send / receive names,
/// multichannel `snake~`, `clone`, `pipe`): a connection to them is never checked.
const PORTS_UNMODELLED: &[&str] = &[
    "expr",
    "expr~",
    "fexpr~",
    "clone",
    "pipe",
    "readsf~",
    "writesf~",
    "sigmund~",
    "bonk~",
    "fiddle~",
    "fiddle",
    "pd~",
    "bng",
    "cnv",
    "my_canvas",
    "nbx",
    "my_numbox",
    "hradio",
    "vradio",
    "rdb",
    "radiobut",
    "radiobutton",
    "hdl",
    "vdl",
    "hsl",
    "vsl",
    "hslider",
    "vslider",
    "tgl",
    "toggle",
    "vu",
    "get",
    "set",
    "append",
    "getsize",
    "setsize",
    "element",
    "pointer",
    "vpointer",
    "struct",
    "snake~",
    "snake_in~",
    "snake_out~",
    "array",
    "text",
    "file",
    "scalar",
];

/// `(inlets, outlets)` of a vanilla Pd 0.56-5 box `class args...`, or `None` when it is not
/// modelled (an unknown class: Pd gives a box it cannot create as many dummy lets as its connections need,
/// `src/g_editor.c` `canvas_connect`). The no-argument counts are the inventory's ([`vanilla_port_table`]);
/// the classes whose counts follow their arguments are modelled from Pd's constructors (`src/x_connective.c`
/// `trigger_new`, `pack_new`, `unpack_new`, `select_new`, `route_new`; `src/x_connective.c` / `src/x_misc.c`
/// `send_new`, `receive_new`, `value_new`; `src/d_dac.c` `dac_new`, `adc_new`; the MIDI input boxes,
/// [`midi_in_ports`]), the subcommand classes
/// (`list split`, `array get`, `text define`, ...) by their two-word row.
pub(crate) fn vanilla_ports(class: &str, args: &[&str]) -> Option<(usize, usize)> {
    let t = vanilla_port_table();
    if class == "text" && args.first() == Some(&"sequence") {
        return Some(text_sequence_ports(&args[1..]));
    }
    if let Some(a0) = args.first() {
        if let Some(&p) = t.get(&format!("{} {}", class, a0)) {
            return Some(p);
        }
    }
    let n = args.len();
    let p = match class {
        "trigger" | "t" => (1, if n == 0 { 2 } else { n }),
        "pack" => (if n == 0 { 2 } else { n }, 1),
        "unpack" => (1, if n == 0 { 2 } else { n }),
        "select" | "sel" | "route" => {
            if n <= 1 {
                (2, 2)
            } else {
                (1, n + 1)
            }
        }
        "dac~" => (if n == 0 { 2 } else { n }, 0),
        "adc~" => (1, if n == 0 { 2 } else { n }),
        "send" | "s" => (if n == 0 { 2 } else { 1 }, 0),
        "receive" | "r" => (if n == 0 { 1 } else { 0 }, 1),
        "value" | "v" => (if n == 0 { 2 } else { 1 }, 1),
        "notein" | "ctlin" | "pgmin" | "bendin" | "touchin" | "polytouchin" => {
            return midi_in_ports(class, args)
        }
        // `list` with a first word that is not a subcommand is `list append` (the table's `list` row).
        "list" => return t.get("list").copied(),
        c if PORTS_UNMODELLED.contains(&c) => return None,
        c => return t.get(c).copied(),
    };
    Some(p)
}

/// The ports of a MIDI input box (src/x_midi.c at f009fd8d: `notein_new`, `ctlin_new`, `pgmin_new`, `bendin_new`,
/// `touchin_new`, `polytouchin_new`). Each class is `CLASS_NOINLET`; its channel outlet exists only for channel 0
/// (omni). `ctlin` (`A_GIMME`) reads a controller number (none: -1) and a channel with `atom_getfloatarg`, which gives
/// a symbol 0, and has its controller-number outlet only with no controller number and channel 0. The others take an
/// `A_DEFFLOAT` channel: a symbol argument fails the creation (`pd_typedmess`'s "bad arguments"), and Pd then gives the
/// box dummy lets, so it is not modelled (`None`), as is an argument holding a `$`, whose value is not known here.
fn midi_in_ports(class: &str, args: &[&str]) -> Option<(usize, usize)> {
    if args.iter().take(2).any(|a| a.contains('$')) {
        return None;
    }
    // Pd stores an atom's float as a `t_float` (f32).
    let float = |a: &str| pdlex::pd_float_text(a).map(|v| v as f32);
    if class == "ctlin" {
        let arg = |k: usize| args.get(k).map_or(0.0, |a| float(a).unwrap_or(0.0));
        // `int ctlno = atom_getfloatarg(...)`: a C conversion, truncating towards zero.
        let ctlno = if args.is_empty() { -1 } else { arg(0) as i32 };
        let omni = arg(1) as i32 == 0;
        let outs = 1 + usize::from(omni && ctlno < 0) + usize::from(omni);
        return Some((0, outs));
    }
    let channel = match args.first() {
        None => 0.0,
        Some(a) => float(a)?,
    };
    let lets = if class == "notein" || class == "polytouchin" {
        3
    } else {
        2
    };
    Some((0, lets - usize::from(channel != 0.0)))
}

/// `text sequence`'s ports from its arguments after `sequence` (`text_sequence_new`, src/x_text.c:1517-1584 at
/// f009fd8d): two inlets; a list outlet unless `-g`, a wait outlet with `-g`, `-w sym` or `-w n` (n > 0), and the
/// end outlet.
fn text_sequence_ports(args: &[&str]) -> (usize, usize) {
    let num = |s: &str| s.parse::<f64>().ok();
    // `text_client_argparse`: `-s struct field`, or a name.
    let mut i = match args.first() {
        Some(&"-s") if args.len() >= 3 => 3,
        Some(s) if num(s).is_none() => 1,
        _ => 0,
    };
    let (mut global, mut wait) = (false, false);
    while let Some(s) = args
        .get(i)
        .filter(|s| num(s).is_none() && s.starts_with('-'))
    {
        let left = args.len() - i;
        match *s {
            "-w" if left >= 2 => {
                wait = match num(args[i + 1]) {
                    Some(v) => v as i32 > 0,
                    None => true,
                };
                i += 1;
            }
            "-g" => global = true,
            "-t" if left >= 3 => i += 2,
            _ => {}
        }
        i += 1;
    }
    let outs = usize::from(!global) + usize::from(global || wait) + 1;
    (2, outs)
}

/// What is missing at one end of a bad `#X connect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BadEnd {
    /// The source box (`#X connect` field 1) is not in its canvas, which has `have` boxes.
    SrcBox { have: usize },
    /// The destination box (field 3) is not in its canvas.
    DstBox { have: usize },
    /// The source box has only `have` outlets.
    Outlet { class: String, have: usize },
    /// The destination box has only `have` inlets.
    Inlet { class: String, have: usize },
}

/// A `#X connect` that vanilla Pd 0.56-5 refuses at load (`canvas_connect`: "connection
/// failed"; the patch still loads without it) because a box, an outlet or an inlet it names does not exist.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BadConnect {
    /// The `#X connect` record (index into [`PdFile::records`]).
    pub(crate) rec: usize,
    pub(crate) pos: Pos,
    pub(crate) canvas: CanvasId,
    pub(crate) connect: Connect,
    pub(crate) what: BadEnd,
}

impl BadConnect {
    /// What is missing, in words (`f` is the file the connect is in).
    pub(crate) fn describe(&self, f: &PdFile) -> String {
        let k = &self.connect;
        let canvas = match f.canvases.get(self.canvas).map(|c| &c.kind) {
            Some(CanvasKind::Subpatch { name: Some(n) }) => format!("sub-patch `{}`", n),
            Some(CanvasKind::Root) | None => "patch".to_string(),
            Some(_) => "sub-patch".to_string(),
        };
        let what = match &self.what {
            BadEnd::SrcBox { have } => format!(
                "source object {} does not exist (the {} has {} object(s))",
                k.src, canvas, have
            ),
            BadEnd::DstBox { have } => format!(
                "destination object {} does not exist (the {} has {} object(s))",
                k.dst, canvas, have
            ),
            BadEnd::Outlet { class, have } => format!(
                "[{}] (object {}) has no outlet {} (it has {})",
                class, k.src, k.outlet, have
            ),
            BadEnd::Inlet { class, have } => format!(
                "[{}] (object {}) has no inlet {} (it has {})",
                class, k.dst, k.inlet, have
            ),
        };
        format!(
            "`#X connect {} {} {} {}`: {}",
            k.src, k.outlet, k.dst, k.inlet, what
        )
    }
}

/// The text of a box for a message (`osc~`, `message box`, `pd sub`).
fn item_text(f: &PdFile, it: &Item) -> String {
    match &it.kind {
        ItemKind::Obj { class: Some(c), .. } => c.text.clone(),
        ItemKind::Obj { class: None, .. } => "empty box".to_string(),
        ItemKind::Msg { .. } => "message box".to_string(),
        ItemKind::Text { .. } => "comment".to_string(),
        ItemKind::FloatAtom { .. } => "floatatom".to_string(),
        ItemKind::SymbolAtom { .. } => "symbolatom".to_string(),
        ItemKind::ListBox { .. } => "listbox".to_string(),
        ItemKind::Scalar { .. } => "scalar".to_string(),
        ItemKind::Sub(c) => match f.canvases.get(*c).map(|c| &c.kind) {
            Some(CanvasKind::Subpatch { name: Some(n) }) => format!("pd {}", n),
            Some(CanvasKind::Graph) => "graph".to_string(),
            _ => "pd".to_string(),
        },
    }
}

/// `(inlets, outlets)` of a canvas as a box: its `inlet` / `inlet~` and `outlet` / `outlet~` objects.
fn canvas_lets(c: &Canvas) -> (usize, usize) {
    let count = |names: &[&str]| {
        c.items
            .iter()
            .filter(|it| {
                matches!(&it.kind, ItemKind::Obj { class: Some(t), .. } if names.contains(&t.text.as_str()))
            })
            .count()
    };
    (count(&["inlet", "inlet~"]), count(&["outlet", "outlet~"]))
}

/// `(inlets, outlets)` of an atom box (`#X floatatom` / `symbolatom` / `listbox`; `atoms` are the record's fields
/// after x / y: width, low, high, label position, label, receive name, send name, ...), as Pd 0.56-5 makes it
/// (`canvas_atom`, src/g_text.c): an inlet only without a receive name and an outlet only without a send name. A
/// name field reads through `gatom_unescapit`: a missing field, a float or a `-` is no name; any other symbol
/// (`-x` is the name `x`, a `$0-x` a name once expanded) is one. `None` when a name is a bare `$N`, which Pd
/// expands to the instance's argument at load (a float or a symbol, not known here).
fn atom_box_ports(atoms: &[Token]) -> Option<(usize, usize)> {
    let named = |i: usize| -> Option<bool> {
        match atoms.get(i) {
            None => Some(false),
            Some(t) => match t.kind {
                Kind::Float(_) => Some(false),
                Kind::Dollar(_) => None,
                _ => Some(t.text != "-"),
            },
        }
    };
    let (receive, send) = (named(5)?, named(6)?);
    Some((usize::from(!receive), usize::from(!send)))
}

/// What [`bad_connects`] learns of a class from the loader: `Some(lets)` when it is a user
/// abstraction (`Some(None)`: unreadable), `None` for any other class.
pub(crate) type AbsLets = Option<Option<(usize, usize)>>;

/// Every `#X connect` of `f` (all its canvases) that names a box, an outlet or an inlet that
/// does not exist, as vanilla Pd 0.56-5 sees it (`canvas_connect`). `abstraction` gives the `(inlets, outlets)`
/// of a class that is a user abstraction in this mode's lookup (`Some(None)`: an abstraction that cannot be
/// read), `None` for any other class. In a file read as Pd reads it ([`Reading::Pd`]) an atom box has the ports
/// [`atom_box_ports`] gives; under [`Reading::Hvcc`] (hvcc keeps an atom box's edges whatever its names) it has
/// none modelled. A box whose counts are not modelled ([`vanilla_ports`], an atom box in hvcc mode or with a
/// `$N` name, an `@hv_obj` box, an empty box) is never an outlet / inlet finding. A file holding a record the tree does not
/// number but Pd might (an `unknown-record` error, e.g. `#X listbox` under [`PdFile::parse_hvcc`], `#X bng` under
/// [`PdFile::parse`]) is not checked at all: its ordinals may not be Pd's. An `unknown-record` warning (Pd's reading:
/// a selector the canvas has no method for) takes no index in Pd either: such a file is checked.
pub(crate) fn bad_connects(f: &PdFile, abstraction: &dyn Fn(&str) -> AbsLets) -> Vec<BadConnect> {
    let mut out = Vec::new();
    if f.errors().any(|d| d.id == Some("unknown-record")) {
        return out;
    }
    let ports = |it: &Item| -> Option<(usize, usize)> {
        match &it.kind {
            ItemKind::Obj {
                class: Some(c),
                args,
            } => {
                if c.text.contains('$') {
                    return None;
                }
                if let Some(a) = abstraction(&c.text) {
                    return a;
                }
                let a: Vec<&str> = args.iter().map(|t| t.text.as_str()).collect();
                vanilla_ports(&c.text, &a)
            }
            ItemKind::FloatAtom { atoms }
            | ItemKind::SymbolAtom { atoms }
            | ItemKind::ListBox { atoms }
                if f.reading == Reading::Pd =>
            {
                atom_box_ports(atoms)
            }
            ItemKind::Msg { .. } => Some((1, 1)),
            ItemKind::Text { .. } | ItemKind::Scalar { .. } => Some((0, 0)),
            ItemKind::Sub(c) => match f.canvases.get(*c) {
                Some(
                    cv @ Canvas {
                        kind: CanvasKind::Subpatch { .. } | CanvasKind::Graph,
                        ..
                    },
                ) => Some(canvas_lets(cv)),
                _ => None,
            },
            _ => None,
        }
    };
    for c in &f.canvases {
        let n = c.items.len();
        for k in &c.connects {
            let what = if k.src >= n {
                Some(BadEnd::SrcBox { have: n })
            } else if k.dst >= n {
                Some(BadEnd::DstBox { have: n })
            } else {
                let (s, d) = (&c.items[k.src], &c.items[k.dst]);
                match (ports(s), ports(d)) {
                    (Some((_, o)), _) if k.outlet >= OutletIdx::new(o) => Some(BadEnd::Outlet {
                        class: item_text(f, s),
                        have: o,
                    }),
                    (_, Some((i, _))) if k.inlet >= InletIdx::new(i) => Some(BadEnd::Inlet {
                        class: item_text(f, d),
                        have: i,
                    }),
                    _ => None,
                }
            };
            if let Some(what) = what {
                out.push(BadConnect {
                    rec: k.rec,
                    pos: k.pos,
                    canvas: c.id,
                    connect: k.clone(),
                    what,
                });
            }
        }
    }
    out.sort_by_key(|b| b.pos.offset);
    out
}

/// A `#X connect` record that repeats an earlier one of the same canvas (same source, outlet,
/// sink and inlet). Vanilla Pd 0.56-5 refuses it at load (`canvas_connect`: `canvas_isconnected`, "io pair
/// already connected", then "connection failed") and keeps the first; hvcc keeps both.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DupConnect {
    /// The repeated `#X connect` record (index into [`PdFile::records`]).
    pub(crate) rec: usize,
    pub(crate) pos: Pos,
    pub(crate) canvas: CanvasId,
    pub(crate) connect: Connect,
    /// The position of the first record of the pair, which Pd keeps.
    pub(crate) first: Pos,
}

impl DupConnect {
    /// The repeat, in words.
    pub(crate) fn describe(&self) -> String {
        let k = &self.connect;
        format!(
            "`#X connect {} {} {} {}` repeats the connection made at line {} (\"io pair already connected\")",
            k.src, k.outlet, k.dst, k.inlet, self.first.line
        )
    }
}

/// Every `#X connect` record of `f` (all its canvases) identical to an earlier one of its canvas,
/// in parse order. `bad` are `f`'s [`bad_connects`]: a repeat of a refused connect is itself refused there (Pd
/// finds no connection to repeat, and the same missing end), so it is never listed here. Only records read from
/// the file are seen: an edge pdlang makes itself is never a repeat.
pub(crate) fn dup_connects(f: &PdFile, bad: &[BadConnect]) -> Vec<DupConnect> {
    let refused: std::collections::HashSet<usize> = bad.iter().map(|b| b.rec).collect();
    let mut out = Vec::new();
    for c in &f.canvases {
        let mut seen: std::collections::HashMap<(usize, OutletIdx, usize, InletIdx), Pos> =
            std::collections::HashMap::new();
        for k in &c.connects {
            if refused.contains(&k.rec) {
                continue;
            }
            let key = (k.src, k.outlet, k.dst, k.inlet);
            match seen.get(&key) {
                Some(first) => out.push(DupConnect {
                    rec: k.rec,
                    pos: k.pos,
                    canvas: c.id,
                    connect: k.clone(),
                    first: *first,
                }),
                None => {
                    seen.insert(key, k.pos);
                }
            }
        }
    }
    out.sort_by_key(|d| d.pos.offset);
    out
}

/// What a file's `@hv_arg` lines mean for a missing creation argument.
#[derive(Clone, Copy)]
enum HvArg<'a> {
    /// The file declares none: a missing `$N` is `0`.
    No,
    /// The file declares some that [`hv_arg_defaults`] does not model: a missing `$N` is refused.
    Refuse,
    /// The defaults of the file's root canvas, by `$N - 1`. hvcc keeps them on the root canvas's graph only: a
    /// sub-patch gets none (`&[]`), and a missing `$N` there, or past the declared ones, is `0`.
    Defaults(&'a [String]),
}

/// The `@hv_arg` defaults of `f` when all of them are modelled: every declaration is in the root canvas, optional
/// (`false`), of type `int` with an integer default, and they number `$1` .. `$n` once each. hvcc's default is
/// `str(int(Decimal(text)))` for an `int` ([`HeavyObject.force_arg_type`]); other types print differently
/// (`float 0` is `0.0`) and are not modelled.
fn hv_arg_defaults(f: &PdFile) -> Option<Vec<String>> {
    let src = f.src.as_bytes();
    let mut found: Vec<(usize, String)> = Vec::new();
    for r in &f.records {
        if !r.atoms.iter().any(|t| t.text == "@hv_arg") {
            continue;
        }
        let at = |i: usize| r.atoms.get(i).map(|t| t.raw(src).into_owned());
        if r.canvas != Some(0)
            || at(0).as_deref() != Some("#X")
            || at(1).as_deref() != Some("text")
            || at(4).as_deref() != Some("@hv_arg")
            || r.atoms.len() != 10
            || at(7).as_deref() != Some("int")
            || at(9).as_deref() != Some("false")
        {
            return None;
        }
        let idx: usize = at(5)?.strip_prefix("\\$")?.parse().ok()?;
        let d: i64 = at(8)?.parse().ok()?;
        found.push((idx, d.to_string()));
    }
    found.sort();
    found
        .iter()
        .enumerate()
        .all(|(i, (idx, _))| *idx == i + 1)
        .then(|| found.into_iter().map(|(_, d)| d).collect())
}

/// Whether every `$<digits>` of the raw token `raw` is `$0` (and it has at least one): the only `$` form hvcc mode
/// resolves in a root-file delay-line name.
fn only_dollar_zero(raw: &str) -> bool {
    let b = raw.as_bytes();
    let mut any = false;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if &raw[i + 1..j] != "0" {
                return false;
            }
            any = true;
            i = j;
        } else {
            i += 1;
        }
    }
    any
}

/// One `$` atom resolved as hvcc's `__resolve_object_args` does ([A16]), on the RAW token text:
/// for each distinct `$(\d+)` found, every `\$m` is replaced by `vals[m]` (missing: `0`, or an `@hv_arg` default).
/// `Ok(None)`: nothing to replace. Errors: the `$1` / `$10` prefix ambiguity (hvcc iterates a
/// Python set), a missing arg where the file has an `@hv_arg` default that is not modelled.
/// The tail of [`resolve_raw`]'s refusal of a restore record's `$N` with no argument (hvcc mode's words; the
/// expander rewords it for libpd / pdlang mode).
const HV_OBJ_RESTORE_MISSING_ARG: &str =
    "; in an `@hv_obj` restore hvcc then passes `None` (the object's default), which pdlang does not model";

fn resolve_raw(
    raw: &str,
    vals: &[String],
    hv_arg: HvArg,
    missing_ok: bool,
) -> Result<Option<String>, String> {
    let b = raw.as_bytes();
    let mut ms: Vec<String> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let m = raw[i + 1..j].to_string();
            if !ms.contains(&m) {
                ms.push(m);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let present: Vec<&String> = ms
        .iter()
        .filter(|m| raw.contains(&format!("\\${}", m)))
        .collect();
    if present.is_empty() {
        return Ok(None);
    }
    for a in &ms {
        for c in &ms {
            if a != c && c.starts_with(a.as_str()) && raw.contains(&format!("\\${}", a)) {
                return Err(format!(
                    "`{}` holds both `${}` and `${}`: hvcc's textual replacement of one is a \
                     prefix of the other and its order is unspecified (a Python set)",
                    raw, a, c
                ));
            }
        }
    }
    let mut out = raw.to_string();
    for m in &ms {
        let x: Option<usize> = m.parse().ok();
        let v = match x.and_then(|x| vals.get(x)) {
            Some(v) => v.clone(),
            None if !missing_ok => {
                return Err(format!(
                    "`{}`: `${}` has no argument{}",
                    raw, m, HV_OBJ_RESTORE_MISSING_ARG
                ))
            }
            None => match hv_arg {
                HvArg::Refuse => {
                    return Err(format!(
                    "`{}`: `${}` has no argument and the file declares `@hv_arg` defaults, which \
                         pdlang does not model",
                    raw, m
                ))
                }
                HvArg::Defaults(d) => x
                    .and_then(|x| x.checked_sub(1))
                    .and_then(|x| d.get(x))
                    .cloned()
                    .unwrap_or_else(|| "0".to_string()),
                HvArg::No => "0".to_string(),
            },
        };
        out = out.replace(&format!("\\${}", m), &v);
    }
    Ok(Some(out))
}

/// One `$` atom resolved as Pd does at load (libpd / pdlang mode), on the RAW token text. A whole `\$N` (Pd's
/// `A_DOLLAR`) is [`resolve_raw`]'s. In any other atom holding a `\$<digit>` (an `A_DOLLSYM`), each `\$` takes
/// the longest number after it, read as `strtol` reads it (an optional sign, then digits), and becomes that
/// argument's text; a number past the arguments stays as `\$<number>` (src/m_binbuf.c `binbuf_expanddollsym`
/// with `tonew` set, `binbuf_realizedollsym`), a `\$` with no number after it stays as it is. So `\$1-\$10` with
/// eleven arguments is the first's text, `-` and the tenth's, and with none it stays `\$1-\$10`. An atom whose
/// only `\$<number>` is past the arguments is [`resolve_raw`]'s instead (`0`, where Pd keeps it): a root
/// `[delwrite~ \$1-d]` or `[s \$1-stop]` is then the plain name `0-d`, which the lowering of a named object takes
/// (it refuses a name holding a `$`). `missing_ok` false: a number past the arguments is refused as
/// [`resolve_raw`] refuses it. An atom with an escaped dollar (`\\\$0-x`) is Pd's atom of it
/// ([`pd_restored_escaped`]): the plain symbol `$0-x`, unexpanded, or beside a `\$<digit>` every `$` expanded
/// (`\\\$0-\$1` is `\$0-\$1`'s result); one whose symbol holds a space, backslash, `;` or `,` is left as written.
fn resolve_raw_pd(
    raw: &str,
    vals: &[String],
    hv_arg: HvArg,
    missing_ok: bool,
) -> Result<Option<String>, String> {
    resolve_raw_pd_at(raw, vals, hv_arg, missing_ok, false)
}

/// [`resolve_raw_pd`], where `keep_lone_past` keeps an atom's only `\$<number>` past the arguments as written
/// (Pd's result) instead of taking [`resolve_raw`]'s `0`.
fn resolve_raw_pd_at(
    raw: &str,
    vals: &[String],
    hv_arg: HvArg,
    missing_ok: bool,
    keep_lone_past: bool,
) -> Result<Option<String>, String> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let whole = raw
        .strip_prefix("\\$")
        .is_some_and(|d| !d.is_empty() && digits(d) == d.len() && d.parse::<u32>().is_ok());
    if whole {
        return resolve_raw(raw, vals, hv_arg, missing_ok);
    }
    if !raw
        .match_indices("\\$")
        .any(|(i, _)| raw.as_bytes().get(i + 2).is_some_and(u8::is_ascii_digit))
    {
        return Ok(None);
    }
    if let Some(r) = pd_restored_escaped(raw) {
        return match r {
            Restored::Symbol(s) if bare_symbol(&s) => Ok(Some(s)),
            Restored::DollSym(s) if bare_symbol(&s) => {
                let all = s.replace('$', "\\$");
                Ok(Some(
                    resolve_raw_pd(&all, vals, hv_arg, missing_ok)?.unwrap_or(all),
                ))
            }
            _ => Ok(None),
        };
    }
    let mut out = String::new();
    let mut rest = raw;
    let (mut refs, mut past) = (0, false);
    while let Some(at) = rest.find("\\$") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        let sign = usize::from(tail.starts_with(['+', '-']));
        let nd = digits(&tail[sign..]);
        if nd == 0 {
            out.push_str("\\$");
            rest = tail;
            continue;
        }
        // `(int)strtol(...)`: saturated to a `long`, then its low 32 bits
        let n: i128 = tail[sign..sign + nd]
            .parse::<i128>()
            .unwrap_or(i128::MAX)
            .min(i64::MAX as i128 + 1);
        let n = if tail.starts_with('-') { -n } else { n };
        let argno = n.clamp(i64::MIN as i128, i64::MAX as i128) as i64 as i32;
        refs += 1;
        match usize::try_from(argno).ok().and_then(|k| vals.get(k)) {
            Some(v) => out.push_str(v),
            None if !missing_ok => {
                return Err(format!(
                    "`{}`: `${}` has no argument{}",
                    raw, argno, HV_OBJ_RESTORE_MISSING_ARG
                ))
            }
            None => {
                past = true;
                out.push_str(&format!("\\${}", argno))
            }
        }
        rest = &tail[sign + nd..];
    }
    if refs == 1 && past && !keep_lone_past {
        return resolve_raw(raw, vals, hv_arg, missing_ok);
    }
    out.push_str(rest);
    Ok((out != raw).then_some(out))
}

/// Does the raw token `raw` hold a `$<digit>` with no backslash before it (file text `a$1`: a hand-written file, Pd
/// saves `a\$1`)?
fn has_bare_dollar(raw: &str) -> bool {
    let b = raw.as_bytes();
    (0..b.len()).any(|i| {
        b[i] == b'$'
            && b.get(i + 1).is_some_and(u8::is_ascii_digit)
            && (i == 0 || b[i - 1] != b'\\')
    })
}

/// Does [`resolve_obj_pd`] read raw token `raw`'s bare dollars as Pd's load does: it holds a `$<digit>` with no
/// backslash before it and no backslash but those before a `$`?
fn pd_reads_bare(raw: &str) -> bool {
    has_bare_dollar(raw)
        && !raw
            .match_indices('\\')
            .any(|(i, _)| raw.as_bytes().get(i + 1) != Some(&b'$'))
}

/// The `$<digits>` indices the box's creation expands in raw `#X obj` argument `raw` (libpd / pdlang mode,
/// [`resolve_obj_pd`]): with a bare dollar Pd reads, every `$`, escaped or not, except that a whole `$N` atom
/// with N > 0 is Pd's load-time 0 and expands nothing; else the escaped ones ([`escaped_dollars`]).
fn pd_load_dollars(raw: &str) -> Vec<usize> {
    if !pd_reads_bare(raw) {
        return escaped_dollars(raw);
    }
    if let Some(d) = raw
        .strip_prefix('$')
        .filter(|d| d.bytes().all(|c| c.is_ascii_digit()))
    {
        return if d.bytes().all(|c| c == b'0') {
            vec![0]
        } else {
            Vec::new()
        };
    }
    escaped_dollars(&raw.replace("\\$", "$").replace('$', "\\$"))
}

/// One `#X obj` atom as Pd reads it at load (libpd / pdlang mode), on the RAW token text. Pd evaluates the file's
/// records with no arguments (src/m_binbuf.c `binbuf_evalfile`: `binbuf_eval(b, 0, 0, 0)`; an abstraction's
/// arguments reach only its boxes' creation), so a `$<digit>` with no backslash before it ([`has_bare_dollar`]) is
/// read then, in a root patch and an abstraction alike: a whole `$N` atom (`A_DOLLAR`) is the float 0 for N > 0
/// (Pd posts "$N: argument number out of range") and the canvas's `$0` for N = 0; in any other atom (`A_DOLLSYM`)
/// a `$N` with N > 0 makes Pd post "<atom>: argument number out of range" and keep the atom as written, which the
/// box's creation then expands as it expands `a\$1` (an atom with only `$0` is expanded at once, to the same text).
/// So such an atom is [`resolve_raw_pd`]'s result for its spelling with every `$` escaped, except that a lone
/// `$<number>` past the arguments stays as written (`\$1`, Pd's `$1`; never [`resolve_raw`]'s `0`). pdlang does not
/// post Pd's load-time error. An atom that also holds another backslash (`\\\$0-x`, `\,`) is left as written.
fn resolve_obj_pd(
    raw: &str,
    vals: &[String],
    hv_arg: HvArg,
    missing_ok: bool,
) -> Result<Option<String>, String> {
    if !pd_reads_bare(raw) {
        return resolve_raw_pd(raw, vals, hv_arg, missing_ok);
    }
    if let Some(d) = raw
        .strip_prefix('$')
        .filter(|d| d.bytes().all(|c| c.is_ascii_digit()))
    {
        return if d.bytes().all(|c| c == b'0') {
            resolve_raw("\\$0", vals, hv_arg, missing_ok)
        } else {
            Ok(Some("0".to_string()))
        };
    }
    let mut esc = String::with_capacity(raw.len() + 4);
    let mut prev = None;
    for c in raw.chars() {
        if c == '$' && prev != Some('\\') {
            esc.push('\\');
        }
        esc.push(c);
        prev = Some(c);
    }
    Ok(Some(
        resolve_raw_pd_at(&esc, vals, hv_arg, missing_ok, true)?.unwrap_or(esc),
    ))
}

/// hvcc mode's refusal of a send / receive name or a `sel` / `select` case of the box `class` whose atom `text`
/// holds a `$<digit>` with no backslash before it ([`has_bare_dollar`]): hvcc's load keeps it as written, as
/// [`resolve_raw`] does, and hvcc's build of such a box fails.
fn hv_bare_dollar_refusal(class: &str, text: &str) -> Option<String> {
    if !has_bare_dollar(text) {
        return None;
    }
    match class {
        "s" | "send" | "r" | "receive" => Some(format!(
            "control send / receive name `{}` (a `$`, backslash or quote in the name) is not supported",
            text
        )),
        "sel" | "select" => Some(format!(
            "`{}` case `{}` (a `$`, backslash or quote) is not supported",
            class, text
        )),
        _ => None,
    }
}

/// Pd's atom for a raw box token holding an escaped dollar (`\\\$0-x`), `binbuf_text` then `binbuf_restore`
/// (src/m_binbuf.c, [`crate::pdlex::restored`]): with no other dollar it is the plain symbol (`$0-x`), which Pd
/// never expands; beside a `\$<digit>` (`\\\$0-\$1`) it is a dollar symbol whose every `$` expands (`$0-$1`).
/// `None` for a token without an escaped dollar.
fn pd_restored_escaped(raw: &str) -> Option<Restored> {
    if raw.contains("\\\\\\$") {
        crate::pdlex::restore_raw(raw)
    } else {
        None
    }
}

/// Is raw token `raw` one whose dollars Pd keeps as text ([`pd_restored_escaped`]'s plain symbol)?
fn pd_literal_dollars(raw: &str) -> bool {
    matches!(pd_restored_escaped(raw), Some(Restored::Symbol(_)))
}

/// Can `s` be written back into a record as its raw token unchanged (no space, backslash, `;` or `,`)?
fn bare_symbol(s: &str) -> bool {
    !s.bytes()
        .any(|c| c <= b' ' || matches!(c, b'\\' | b';' | b','))
}

/// A value that can be spliced into a record as ONE plain Pd atom.
fn plain_value(v: &str) -> bool {
    !v.is_empty()
        && v.bytes()
            .all(|c| c > b' ' && c < 0x7f && !matches!(c, b'\\' | b'$' | b';' | b','))
}

/// The `$1..` of an instance [`Expander::instance_of`] makes.
enum InstanceArgs<'a> {
    /// The box's own creation arguments: the resolved text of its atoms (`None`: as written).
    Box(&'a [Option<String>]),
    /// A list the caller made, each one plain atom.
    Given(Vec<String>),
}

struct Expander {
    counter: u32,
    /// hvcc's `search_paths` (the root file's dir, after hvcc mode's `-I` dirs, then the declared dirs).
    search: Vec<std::path::PathBuf>,
    /// The root file's dir: a `declare -path` is relative to it ([A15], DESIGN-parser §2.20).
    root_dir: std::path::PathBuf,
    /// `libpd` / `pdlang` mode's `-I` dirs, Pd's global search path: searched after `search`, in
    /// order (DESIGN-parser §2.20). Empty in hvcc mode (its `-I` dirs are in `search`).
    global: Vec<std::path::PathBuf>,
    /// Canonical paths of the files on the call stack (root first).
    stack: Vec<std::path::PathBuf>,
    errs: Vec<Diag>,
    info: LoadInfo,
    /// A class whose `$0` cost depends on its args was instantiated (name, where).
    argdep: Option<String>,
    /// The first inlined instance: (`CLASS` (user abstraction FILE), its box, the file holding it).
    first_abs: Option<(String, Pos, String)>,
    /// `libpd` / `pdlang` mode's lookup ([`load_patch_file_mode`]): a name vanilla Pd creates is
    /// the built-in class, never a `NAME.pd`.
    builtin_first: bool,
    /// The abstraction boxes of the instance being expanded, from the root file down ([`Origin::chain`]).
    chain: Rc<Vec<InstanceAt>>,
    /// Which `$N` of the next instance [`Expander::expand`] takes carry a `$0` number of its parent (index `N`;
    /// an argument written with `$0`, or with a `$M` that carries one): set just before the call.
    zero_args: Vec<bool>,
    /// The boxes (file, record offset) already given a `dollar-zero-value` warning: once per box, however many
    /// instances of its abstraction there are.
    zero_warned: std::collections::HashSet<(String, usize)>,
}

impl Expander {
    /// libpd / pdlang mode: the `dollar-zero-value` warning of the `#X obj` record `ri` of `f`, a box of the
    /// vanilla or unknown class `class` whose atoms `zero_at` (by atom index, the class at 4) carry a `$0` number,
    /// when one of its arguments is not a name ([`dollar_zero_name_arg`]) or its class is the number: pdlang counts
    /// `$0` as Pd does but from 1001, Pd from the canvases made before the patch, so the number that reaches the
    /// output differs by one constant. Once per box.
    fn dollar_zero_value(
        &mut self,
        f: &PdFile,
        ri: usize,
        class: &str,
        zero_at: &[bool],
        new_raw: &[Option<String>],
    ) {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let raw = |k: usize| r.atoms[k].raw(src).into_owned();
        let args: Vec<String> = (5..r.atoms.len())
            .map(|k| new_raw[k].clone().unwrap_or_else(|| raw(k)))
            .collect();
        // a box whose class is the number (`[$0]`) is Pd's float box holding it
        let value = (zero_at[4] && class.parse::<f64>().is_ok())
            || (5..r.atoms.len()).any(|k| zero_at[k] && !dollar_zero_name_arg(class, &args, k - 5));
        if !value || !self.zero_warned.insert((f.path.clone(), r.start.offset)) {
            return;
        }
        let written: Vec<String> = (4..r.atoms.len())
            .map(|k| raw(k).replace("\\$", "$"))
            .collect();
        let resolved: Vec<String> = std::iter::once(class.to_string()).chain(args).collect();
        self.info.warnings.push(Warning::in_file(
            crate::diag::DOLLAR_ZERO_VALUE,
            &f.path,
            r.start.line,
            r.start.col,
            format_args!(
                "`{}` uses a `$0` number as a value (`{}` here): pdlang counts `$0` from 1001, Pd from \
                 the canvases made before the patch",
                written.join(" "),
                resolved.join(" ")
            ),
        ));
    }

    fn err(&mut self, f: &PdFile, pos: Pos, code: &'static str, msg: String) {
        self.errs
            .push(diag(Severity::Error, pos, code, msg).in_file(&f.path));
    }

    /// hvcc's `find_abstraction_path` ([A4]): the file's own dir, then the search paths last
    /// added first; then (pd modes) the `-I` dirs in order (DESIGN-parser §2.20).
    ///
    /// hvcc mode only: a `poly` box no file names is hvcc's own `libs/pd/poly.pd`, the embedded text
    /// ([`EMBEDDED_POLY_PATH`]); a `poly.pd` found on the way wins, as in hvcc.
    fn find(&self, local: &std::path::Path, class: &str) -> Option<std::path::PathBuf> {
        let name = format!("{}.pd", class);
        std::iter::once(local.to_path_buf())
            .chain(self.search.iter().rev().cloned())
            .chain(self.global.iter().cloned())
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
            .or_else(|| {
                (!self.builtin_first && class == "poly")
                    .then(|| std::path::PathBuf::from(EMBEDDED_POLY_PATH))
            })
    }

    /// For [`bad_connects`], the `(inlets, outlets)` of `class` when it is a user abstraction in
    /// this mode's lookup (as [`Expander::expand`] decides it: `block~` and, in a pd mode, a vanilla class never
    /// are): its file's root-canvas `inlet` / `inlet~` and `outlet` / `outlet~` objects (`Some(None)`: unreadable).
    fn abs_ports(&self, local: &std::path::Path, class: &str) -> AbsLets {
        if class == "block~"
            || (self.builtin_first && crate::vanilla_classes::is_vanilla_class(class))
        {
            return None;
        }
        let p = self.find(local, class)?;
        Some(read_abstraction(&p).ok().map(|t| {
            let af = PdFile::parse_for(&p.display().to_string(), &t, self.builtin_first);
            af.canvases.first().map(canvas_lets).unwrap_or((0, 0))
        }))
    }

    /// The `$`-resolved, inlined text of `f` (`None` when nothing changes). `args` are the
    /// instance's resolved creation args (empty for the root); `$0` is taken here. `origins` gets, for every record
    /// of the text (changed or not), its offset there and the record of the user's file it came from.
    fn expand(
        &mut self,
        f: &Rc<PdFile>,
        args: &[String],
        is_root: bool,
        origins: &mut Vec<(usize, Origin)>,
    ) -> Option<String> {
        // An hvcc IR box is refused at the box, before anything of this file is expanded or checked.
        if let Some(d) = hv_ir_box_mode(f, self.builtin_first) {
            self.errs.push(d.in_file(&f.path));
            return None;
        }
        self.counter += 1;
        let zero = self.counter;
        // which `$N` of this file carry a `$0` number (`$0` itself, and an argument the parent built from one)
        let zero_args = std::mem::take(&mut self.zero_args);
        let carries_zero = |m: usize| m == 0 || zero_args.get(m).copied().unwrap_or(false);
        // the `#A saved` records this instance's `savestate` boxes get
        let saved_here = saved::take_next();
        let mut vals = vec![zero.to_string()];
        vals.extend(args.iter().cloned());
        let hv_arg = f
            .records
            .iter()
            .any(|r| r.atoms.iter().any(|t| t.text == "@hv_arg"));
        let hv_defaults = if hv_arg { hv_arg_defaults(f) } else { None };
        let src = f.src.as_bytes();
        let local = std::path::Path::new(&f.path)
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_default();
        let mut out = String::new();
        let mut changed = false;
        // A `#X connect` naming a box, outlet or inlet that does not exist. Pd drops it with
        // "connection failed" and loads the patch (`canvas_connect`): the pd modes drop it with a warning. hvcc
        // reports an error and fails (pd2hv's ERROR_UNABLE_TO_CONNECT_OBJECTS, or hv2ir's "connects to out-of-range
        // let" for a missing inlet of a primitive): hvcc mode refuses,
        // with hvcc's own lets for an hvcc library abstraction (`list` has 3 outlets there, Pd's `list append` one:
        // crates/pdlang-front/testdata/forms-probes/probes/f85_la18.pd compiles in hvcc).
        let bad = bad_connects(f, &|class| self.abs_ports(&local, class));
        let mut dropped = std::collections::HashSet::new();
        // the pd modes' warnings of this file, by source offset (bad and repeated connects, in parse order)
        let mut warns: Vec<(usize, Warning)> = Vec::new();
        for b in &bad {
            let what = b.describe(f);
            if self.builtin_first {
                warns.push((
                    b.pos.offset,
                    Warning::in_file(
                        crate::diag::DROPPED_CONNECTION,
                        &f.path,
                        b.pos.line,
                        b.pos.col,
                        format_args!(
                            "{}; the connection is dropped, as vanilla Pd drops it (\"connection failed\")",
                            what
                        ),
                    ),
                ));
                dropped.insert(b.rec);
            } else {
                // hvcc's lets: a user abstraction's file, else hvcc's own library abstraction file
                // (HVCC_LIB_LETS), else Pd's ([`vanilla_ports`]: hvcc's native heavy objects).
                let local_abs = |c: &str| self.abs_ports(&local, c).is_some();
                let hv = match &b.what {
                    BadEnd::Outlet { class, have } if !local_abs(class) => hvcc_lib_lets(class)
                        .map(|(_, o)| (b.connect.outlet < OutletIdx::new(o), o, *have)),
                    BadEnd::Inlet { class, have } if !local_abs(class) => hvcc_lib_lets(class)
                        .map(|(i, _)| (b.connect.inlet < InletIdx::new(i), i, *have)),
                    _ => None,
                };
                let what = match hv {
                    Some((true, _, _)) => continue,
                    Some((false, n, pd)) if n != pd => {
                        let mut h = b.clone();
                        match &mut h.what {
                            BadEnd::Outlet { have, .. } | BadEnd::Inlet { have, .. } => *have = n,
                            _ => {}
                        }
                        h.describe(f)
                    }
                    _ => what,
                };
                self.info.hvcc_refusals.push(
                    diag(
                        Severity::Error,
                        b.pos,
                        "connect-missing",
                        format!("{}: hvcc refuses the patch", what),
                    )
                    .code(Code::BadConnection)
                    .in_file(&f.path),
                );
            }
        }
        // A `#X connect` repeating an earlier one of its canvas. Pd refuses it ("io pair already
        // connected", then "connection failed") and keeps the first: the pd modes drop the repeat with a warning.
        // hvcc keeps both: hvcc mode keeps both.
        if self.builtin_first {
            for d in dup_connects(f, &bad) {
                warns.push((
                    d.pos.offset,
                    Warning::in_file(
                        crate::diag::REPEATED_CONNECTION,
                        &f.path,
                        d.pos.line,
                        d.pos.col,
                        format_args!(
                            "{}; the repeat is dropped, as vanilla Pd drops it (\"connection failed\")",
                            d.describe()
                        ),
                    ),
                ));
                dropped.insert(d.rec);
            }
            // A `#X` selector the canvas has no method for: Pd posts "no method", makes no box and loads the rest.
            for d in f
                .diags
                .iter()
                .filter(|d| d.id == Some("unknown-record") && d.severity == Severity::Warning)
            {
                let pos = d.pos().expect("a tree diagnostic is positioned");
                warns.push((
                    pos.offset,
                    Warning::in_file(
                        crate::diag::UNKNOWN_RECORD,
                        &f.path,
                        pos.line,
                        pos.col,
                        d.text(),
                    ),
                ));
            }
            // once per file, however many instances of it the patch holds
            warns.extend(hv_obj_subpatch_warning(f).filter(|(_, w)| {
                !self
                    .info
                    .warnings
                    .iter()
                    .any(|x| x.name == w.name && x.text == w.text)
            }));
        }
        warns.sort_by_key(|w| w.0);
        self.info.warnings.extend(warns.into_iter().map(|w| w.1));
        // libpd / pdlang mode: the `#A saved` records of this file, by the instance box each restores ([`saved`])
        let mut saved_of = if self.builtin_first {
            self.saved_records(f, &local, &vals)
        } else {
            saved::Saved::default()
        };
        for (ri, r) in f.records.iter().enumerate() {
            if dropped.contains(&ri) || saved_of.records.contains(&ri) {
                changed = true;
                continue;
            }
            let raw = f.raw(ri);
            let w = |i: usize| r.text(i);
            let in_root_canvas = r.canvas == Some(0);
            let hv_mode = match (&hv_defaults, hv_arg) {
                (_, false) => HvArg::No,
                (None, true) => HvArg::Refuse,
                (Some(d), true) if in_root_canvas => HvArg::Defaults(d),
                (Some(_), true) => HvArg::Defaults(&[]),
            };
            let sel = if w(0) == Some("#X") { w(1) } else { None };
            // which atoms hvcc resolves at parse time in this record
            // an atom box: `#X <class> x y width min max flag label receive send ...`
            let atom_box = matches!(sel, Some("floatatom" | "symbolatom" | "listbox"));
            let first_resolved = match sel {
                Some("obj") => 4,
                Some("floatatom") | Some("symbolatom") => 1,
                // libpd / pdlang mode: Pd's `canvas_atom` realises a list box's names as an atom box's (hvcc does
                // not read `#X listbox`)
                Some("listbox") if self.builtin_first => 1,
                Some("array") => 2,
                Some("restore") if w(5) == Some("@hv_obj") => 7,
                _ => usize::MAX,
            };
            let last_resolved = match sel {
                Some("array") => 3,
                _ => r.atoms.len(),
            };
            // Inside an inlined ABSTRACTION file a delay-line name is resolved like any arg (hvcc's rule,
            // fm1 [D6]): its `$0-x` names one table per instance, which the delay plan needs. In the ROOT
            // file, hvcc mode resolves a delay-line name's `$0` to the root's value too (hvcc's root graph args are
            // `[$0]`, PdParser.py `graph_from_file`; a sub-canvas inherits them, `graph_from_canvas`), but holds any
            // other `$` form (`$1`, `$0` beside `$1`) so the delay plan refuses it with its own text. In libpd /
            // pdlang mode the root's `$0` in a delay-line name is resolved like any other atom (Pd's `$0` is the
            // canvas's, src/g_canvas.c `canvas_realizedollar`).
            let held = is_root
                && !self.builtin_first
                && sel == Some("obj")
                && w(4).map(|c| DOLLAR_HELD.contains(&c)).unwrap_or(false);
            // `#X coords` (graph-on-parent) in any canvas of an inlined
            // ABSTRACTION file is display-only for hvcc (fm1/hvcc_quotes.txt [G1]: `pass`):
            // it is dropped from the inlined text, so the abstraction flattens as if it had none. It
            // takes no ordinal ([Q9]), so no index moves. The ROOT file's own records are untouched
            // (a GOP sub-canvas there keeps its historical path, byte-identical).
            if !is_root && sel == Some("coords") {
                changed = true;
                self.info.dropped_coords += 1;
                continue;
            }
            // resolve the atoms (raw text), as hvcc
            let mut new_raw: Vec<Option<String>> = vec![None; r.atoms.len()];
            for (k, t) in r.atoms.iter().enumerate() {
                if k < first_resolved || k >= last_resolved {
                    continue;
                }
                let mut tr = t.raw(src).into_owned();
                if held && k > 4 && !only_dollar_zero(&tr) {
                    continue;
                }
                // libpd / pdlang mode: an atom box's label, receive or send field read as Pd's `gatom_unescapit`
                // reads it (src/g_text.c:627-631 at f009fd8d): without a leading `-`, each `#` (how Pd before 0.52
                // saved a `$`) becomes `$`, then realised against the canvas below as `canvas_realizedollar`
                // realises it; a field with the `-` keeps its `#` (`-#0-x` is the name `#0-x`), the `-` dropped
                // later by `pdparse::pd_atom_names`.
                let bashed = self.builtin_first
                    && atom_box
                    && (8..=10).contains(&k)
                    && !tr.starts_with('-')
                    && tr.contains('#');
                if bashed {
                    tr = tr.replace('#', "\\$");
                }
                let resolve = match (self.builtin_first, sel) {
                    (true, Some("obj")) => resolve_obj_pd,
                    (true, _) => resolve_raw_pd,
                    (false, _) => resolve_raw,
                };
                match resolve(&tr, &vals, hv_mode, sel != Some("restore")) {
                    Ok(Some(v)) => {
                        new_raw[k] = Some(v);
                        self.info.resolved_atoms += 1;
                    }
                    // a bashed name with no `$<number>` to realise keeps its `$` (`a#b` is Pd's `a$b`)
                    Ok(None) if bashed => new_raw[k] = Some(tr),
                    Ok(None) => {}
                    // libpd / pdlang mode: a restore's `$N` with no argument said as Pd's outcome (m_binbuf.c).
                    Err(m) if self.builtin_first && m.ends_with(HV_OBJ_RESTORE_MISSING_ARG) => {
                        let lead = &m[..m.len() - HV_OBJ_RESTORE_MISSING_ARG.len()];
                        let k: String = lead
                            .rsplit_once("`$")
                            .map(|(_, r)| {
                                r.chars()
                                    .take_while(|c| c.is_ascii_alphanumeric())
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.err(
                            f,
                            t.start,
                            "dollar-unresolved",
                            format!(
                                "{} (Pd posts \"${}: argument number out of range\" and uses 0); pdlang does not \
                                 model a `$N` with no argument in a `pd @hv_obj` box",
                                lead, k
                            ),
                        )
                    }
                    Err(m) => self.err(f, t.start, "dollar-unresolved", m),
                }
                if !self.builtin_first && sel == Some("obj") && k > 4 {
                    let class = new_raw[4]
                        .clone()
                        .unwrap_or_else(|| r.atoms[4].raw(src).into_owned());
                    let text = new_raw[k]
                        .clone()
                        .unwrap_or_else(|| t.raw(src).into_owned());
                    if let Some(m) = hv_bare_dollar_refusal(&class, &text) {
                        self.err(f, t.start, "dollar-unresolved", m);
                    }
                }
            }
            let text_of = |k: usize, new_raw: &Vec<Option<String>>| -> String {
                new_raw[k]
                    .clone()
                    .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
            };
            // `#X declare -path D` in the ROOT canvas of the ROOT file ([A15]).
            if is_root && in_root_canvas && sel == Some("declare") && w(2) == Some("-path") {
                if let Some(d) = w(3) {
                    let p = self.root_dir.join(d);
                    if p.is_dir() {
                        self.search.push(p);
                    } else if let Some(g) =
                        self.global.iter().map(|g| g.join(d)).find(|g| g.is_dir())
                    {
                        // Pd modes: Pd's `canvas_path` tries `D` in each global path (§2.20)
                        self.search.push(g);
                    }
                }
            }
            let mut inlined: Option<(String, Vec<(usize, Origin)>)> = None;
            // the record that replaces an ELSE `args` box ([`Expander::else_args`]), or the records of the
            // sub-patch that replaces an ELSE `default` or `var` box ([`Expander::else_default`],
            // [`Expander::else_var`]), or the record that replaces a `canvas.edit` box, or the record(s) that replace
            // a `receiver` or `sender` box ([`Expander::else_names`])
            let mut replaced: Option<String> = None;
            if sel == Some("obj") && r.atoms.len() > 4 && r.role == Role::Plain {
                let class = text_of(4, &new_raw).replace("\\ ", " ");
                // hvcc's call-stack guard ([A20]) never fires in the pinned hvcc: PdGraph.__init__
                // overwrites `_PdGraph__pd_path` with `Path()`, so a recursive abstraction recurses
                // until Python's limit and hvcc reports an error (recursion_check.py measures it,
                // for a self-recursion AND for a `print.pd` wrapper of the built-in `print`).
                let found =
                    if self.builtin_first && crate::vanilla_classes::is_vanilla_class(&class) {
                        // Pd's built-in class wins over a same-named abstraction (pd modes)
                        None
                    } else {
                        self.find(&local, &class)
                    };
                let on_stack = found
                    .as_ref()
                    .map(|p| self.stack.contains(&canon(p)))
                    .unwrap_or(false);
                // the class and creation arguments (by atom index) written with a `$` that carries a `$0` number:
                // in the pd modes also a bare `$`, which Pd's load expands as the escaped one, but not an atom
                // whose every `$` is escaped, which Pd keeps as it is
                let pd = self.builtin_first;
                let zero_at: Vec<bool> = r
                    .atoms
                    .iter()
                    .enumerate()
                    .map(|(k, t)| {
                        let raw = t.raw(src);
                        k > 3
                            && if pd {
                                !pd_literal_dollars(&raw)
                                    && pd_load_dollars(&raw).into_iter().any(carries_zero)
                            } else {
                                escaped_dollars(&raw).into_iter().any(carries_zero)
                            }
                    })
                    .collect();
                if found.is_none() && self.builtin_first && zero_at.contains(&true) {
                    self.dollar_zero_value(f, ri, &class, &zero_at, &new_raw);
                }
                // an instance's `$N` carries the `$0` number its box argument N was written with
                self.zero_args = std::iter::once(true)
                    .chain(zero_at.iter().skip(5).copied())
                    .collect();
                if self.builtin_first && class == clone::CLASS {
                    // refused (errs): keep going to report every problem
                    inlined = Some(
                        self.clone_box(f, ri, &new_raw, &zero_at, &local, &mut saved_of)
                            .unwrap_or_default(),
                    );
                } else if found.is_none() && self.builtin_first && elseargs::is_args_class(&class) {
                    replaced = self.else_args(f, ri, &new_raw);
                } else if found.is_none()
                    && self.builtin_first
                    && elsedefault::is_default_class(&class)
                {
                    replaced = self.else_default(f, ri, &new_raw);
                } else if found.is_none() && self.builtin_first && elsevar::is_var_class(&class) {
                    replaced = self.else_var(f, ri, &new_raw);
                } else if found.is_none()
                    && self.builtin_first
                    && elsevar::is_canvas_edit_class(&class)
                {
                    replaced = self.else_canvas_edit(f, ri, &new_raw);
                } else if found.is_none()
                    && self.builtin_first
                    && (elsenames::is_receiver_class(&class) || elsenames::is_sender_class(&class))
                {
                    replaced = self.else_names(f, ri, &new_raw);
                } else if found.is_none()
                    && self.builtin_first
                    && elsedollsym::is_dollsym_class(&class)
                {
                    replaced = self.else_dollsym(f, ri, &new_raw);
                } else if found.is_none()
                    && self.builtin_first
                    && class != elseformat::FORMAT_CLASS
                    && elseformat::is_format_class(&class)
                {
                    // the bare `format` with ELSE loaded: spelt as the control layer lowers it
                    let text = |k: usize| {
                        new_raw[k]
                            .clone()
                            .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
                    };
                    let args: Vec<String> = (5..r.atoms.len()).map(text).collect();
                    replaced = Some(elseformat::replacement(&text(2), &text(3), &args));
                } else if class == "block~" {
                    // hvcc ignores `block~` BEFORE the abstraction lookup ([A7]): no `$0`
                } else if on_stack {
                    self.err(
                        f,
                        r.start,
                        "abstraction-recursion",
                        format!(
                            "object class `{}` is the abstraction `{}` itself or one of its \
                             callers: {}, so the recursion is refused",
                            class,
                            found.as_ref().expect("found").display(),
                            if self.builtin_first {
                                "vanilla Pd nests it until its object loading depth limit and then \
                                 creates nothing more (\"maximum object loading depth 1000 reached\", \
                                 src/m_class.c `new_anything`)"
                            } else {
                                "hvcc recurses into it until Python's recursion limit and fails (its \
                                 call-stack guard compares against an empty path)"
                            }
                        ),
                    );
                } else if let Some(file) = found {
                    if file == std::path::Path::new(EMBEDDED_POLY_PATH) {
                        // the embedded body names classes a user file in the search paths would replace
                        if let Some((_, _, fall)) = hvcc_lib_cost(&class) {
                            self.check_fallthrough(f, r.start, &class, fall);
                        }
                    }
                    saved::set_next(saved_of.by_box.remove(&ri).unwrap_or_default());
                    inlined = self.instance(f, ri, &file, &class, &new_raw);
                    saved::take_next();
                    if inlined.is_none() {
                        // refused (errs) — keep going to report every problem
                        inlined = Some((String::new(), Vec::new()));
                    }
                } else if let Some((cost, argdep, fall)) = hvcc_lib_cost(&class) {
                    // hvcc builds such a class from its library files, each a `$0`; Pd makes no canvas
                    // environment for a class it does not load from a file, so the pd modes count nothing
                    if !self.builtin_first {
                        self.counter += cost;
                        if argdep && self.argdep.is_none() {
                            self.argdep = Some(class.clone());
                        }
                    }
                    self.check_fallthrough(f, r.start, &class, fall);
                }
            } else if matches!(sel, Some("floatatom") | Some("symbolatom")) {
                let s = sel.expect("sel");
                if let Some((cost, _, fall)) = hvcc_lib_cost(s) {
                    if !self.builtin_first {
                        self.counter += cost;
                    }
                    self.check_fallthrough(f, r.start, s, fall);
                }
            }
            let restores = !saved_here.is_empty()
                && sel == Some("obj")
                && r.role == Role::Plain
                && r.atoms.len() > 4
                && text_of(4, &new_raw) == "savestate";
            match inlined {
                Some((t, inner)) => {
                    changed = true;
                    let at = out.len();
                    origins.extend(inner.into_iter().map(|(o, x)| (at + o, x)));
                    out.push_str(&t);
                }
                None => {
                    origins.push((
                        out.len(),
                        Origin {
                            file: f.clone(),
                            rec: ri,
                            chain: self.chain.clone(),
                        },
                    ));
                    if let Some(rep) = replaced {
                        changed = true;
                        // a replacement of several records (a sub-patch): every record but its closing
                        // `#X restore`, which makes it a `[pd]` sub-patch and not an instance, comes from the box
                        let at = out.len();
                        let starts: Vec<usize> =
                            rep.match_indices(";\n").map(|(k, _)| at + k + 2).collect();
                        for &s in starts.iter().take(starts.len().saturating_sub(1)) {
                            origins.push((
                                s,
                                Origin {
                                    file: f.clone(),
                                    rec: ri,
                                    chain: self.chain.clone(),
                                },
                            ));
                        }
                        out.push_str(&rep);
                    } else if new_raw.iter().any(Option::is_some) {
                        changed = true;
                        let base = r.start.offset;
                        let mut s = String::new();
                        let mut at = base;
                        for (k, t) in r.atoms.iter().enumerate() {
                            if let Some(v) = &new_raw[k] {
                                s.push_str(&f.src[at..t.start.offset]);
                                s.push_str(v);
                                at = t.end;
                            }
                        }
                        s.push_str(&f.src[at..r.end]);
                        out.push_str(&s);
                    } else {
                        out.push_str(raw);
                    }
                    out.push_str(";\n");
                    if restores {
                        changed = true;
                        out.push_str(&saved::saved_text(&saved_here));
                    }
                }
            }
        }
        if changed {
            Some(out)
        } else {
            None
        }
    }

    /// libpd / pdlang mode: the record that replaces the ELSE `args` box at record `ri` of `f` (its atoms resolved
    /// in `new_raw`), from the arguments of the instance it reads ([`elseargs::replacement`]); `None`, with an error,
    /// when a box wired into it may send it something other than a bang, which replaces the arguments at run time.
    fn else_args(&mut self, f: &PdFile, ri: usize, new_raw: &[Option<String>]) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let canvas = r.canvas.and_then(|c| f.canvases.get(c));
        let me = canvas.and_then(|c| c.items.iter().find(|it| it.rec == ri));
        if let (Some(c), Some(me)) = (canvas, me) {
            for k in c.connects.iter().filter(|k| k.dst == me.ordinal) {
                let Some(s) = c.items.get(k.src) else {
                    continue;
                };
                let bangs = match &s.kind {
                    ItemKind::Obj {
                        class: Some(sc),
                        args,
                    } => {
                        let a: Vec<&str> = args.iter().map(|t| t.text.as_str()).collect();
                        elseargs::bang_only_source(&sc.text, &a, k.outlet)
                    }
                    _ => false,
                };
                if !bangs {
                    self.err(
                        f,
                        r.atoms[4].start,
                        "else-args-input",
                        format!(
                            "`{}` gets messages from outlet {} of `{}`: pdlang lowers ELSE's `args` only for a bang \
                             into it (from `loadbang`, `lb`, `loadbanger`, `bng` or a `trigger` bang outlet); any \
                             other message replaces the arguments it sends (ELSE's args.c `args_list`), which is not \
                             modelled",
                            class,
                            k.outlet,
                            item_text(f, s)
                        ),
                    );
                    return None;
                }
            }
        }
        let atoms: Vec<String> = (5..r.atoms.len()).map(text).collect();
        let frames: Vec<Vec<String>> = elseargs::instance_frames()
            .into_iter()
            .map(|e| e.args)
            .collect();
        Some(elseargs::replacement(
            &text(2),
            &text(3),
            &atoms,
            &frames,
            r.width,
        ))
    }

    /// libpd / pdlang mode: the records of the sub-patch that replaces the ELSE `default` box at record `ri` of `f`
    /// (its atoms resolved in `new_raw`; [`elsedefault::replacement`]); `None`, with an error, when its right inlet
    /// is connected: a message there replaces the stored message at run time.
    fn else_default(
        &mut self,
        f: &PdFile,
        ri: usize,
        new_raw: &[Option<String>],
    ) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let canvas = r.canvas.and_then(|c| f.canvases.get(c));
        let me = canvas.and_then(|c| c.items.iter().find(|it| it.rec == ri));
        if let (Some(c), Some(me)) = (canvas, me) {
            if let Some(k) = c
                .connects
                .iter()
                .find(|k| k.dst == me.ordinal && k.inlet == InletIdx::new(1))
            {
                let from = c
                    .items
                    .get(k.src)
                    .map(|s| item_text(f, s))
                    .unwrap_or_default();
                self.err(
                    f,
                    r.atoms[4].start,
                    "else-default-input",
                    format!(
                        "`{}` gets messages into its right inlet from outlet {} of `{}`: pdlang lowers ELSE's \
                         `default` only with its right inlet unconnected; a message there replaces the message it \
                         sends on a bang (ELSE's default.c `default_proxy_anything`), which is not modelled",
                        class, k.outlet, from
                    ),
                );
                return None;
            }
        }
        let atoms: Vec<String> = (5..r.atoms.len()).map(text).collect();
        Some(elsedefault::replacement(&text(2), &text(3), &atoms))
    }

    /// The boxes wired into the box at record `ri` of `f`: each wire's source item and outlet.
    fn sources(f: &PdFile, ri: usize) -> Vec<(&Item, usize)> {
        let r = &f.records[ri];
        let Some(c) = r.canvas.and_then(|c| f.canvases.get(c)) else {
            return Vec::new();
        };
        let Some(me) = c.items.iter().find(|it| it.rec == ri) else {
            return Vec::new();
        };
        c.connects
            .iter()
            .filter(|k| k.dst == me.ordinal)
            .filter_map(|k| c.items.get(k.src).map(|s| (s, k.outlet.index())))
            .collect()
    }

    /// libpd / pdlang mode: the records of the sub-patch that replaces the ELSE `var` box at record `ri` of `f` (its
    /// atoms resolved in `new_raw`; [`elsevar::var_replacement`]); `None`, with an error, for a box with no name or
    /// wired from a source that may send it a symbol or a selector other than bang, float and list
    /// ([`elsevar::var_input_refusal`], [`elsevar::msg_refusal`]).
    fn else_var(&mut self, f: &PdFile, ri: usize, new_raw: &[Option<String>]) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let names: Vec<String> = (5..r.atoms.len()).map(text).collect();
        if names.is_empty() {
            self.err(
                f,
                r.atoms[4].start,
                "else-var-name",
                format!(
                    "`{}` has no name: pdlang lowers ELSE's `var` only with value names as its arguments; with \
                     none it refers to the value named by the empty symbol (ELSE's var.c `var_new`), which is not \
                     modelled",
                    class
                ),
            );
            return None;
        }
        let mut ok = true;
        for (s, outlet) in Self::sources(f, ri) {
            let why = match &s.kind {
                ItemKind::Obj {
                    class: Some(sc),
                    args,
                } => {
                    let a: Vec<&str> = args.iter().map(|t| t.text.as_str()).collect();
                    elsevar::var_input_refusal(Some(&sc.text), &a, OutletIdx::new(outlet))
                }
                ItemKind::Msg { atoms } => elsevar::msg_refusal(atoms),
                ItemKind::SymbolAtom { .. } => Some("a symbol".to_string()),
                _ => None,
            };
            if let Some(why) = why {
                self.err(
                    f,
                    r.atoms[4].start,
                    "else-var-input",
                    format!(
                        "`{}` gets {} from outlet {} of `{}`: pdlang lowers ELSE's `var` only for bangs, floats \
                         and lists of floats into it; a symbol sets its first value to 0 and any other selector \
                         has no method (ELSE's var.c has `var_bang` and `var_list` only), which is not modelled",
                        class,
                        why,
                        outlet,
                        item_text(f, s)
                    ),
                );
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        Some(elsevar::var_replacement(&text(2), &text(3), &names))
    }

    /// libpd / pdlang mode: the record that replaces the ELSE `canvas.edit` box at record `ri` of `f`
    /// ([`elsevar::canvas_edit_replacement`]); `None`, with an error, when a box wired into it may send it
    /// anything but a bang.
    fn else_canvas_edit(
        &mut self,
        f: &PdFile,
        ri: usize,
        new_raw: &[Option<String>],
    ) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let mut ok = true;
        for (s, outlet) in Self::sources(f, ri) {
            let bangs = match &s.kind {
                ItemKind::Obj {
                    class: Some(sc),
                    args,
                } => {
                    let a: Vec<&str> = args.iter().map(|t| t.text.as_str()).collect();
                    elseargs::bang_only_source(&sc.text, &a, OutletIdx::new(outlet))
                }
                ItemKind::Msg { atoms } => {
                    atoms.len() == 1 && atoms[0].kind == Kind::Symbol && atoms[0].text == "bang"
                }
                _ => false,
            };
            if !bangs {
                self.errs.push(
                    diag(
                        Severity::Error,
                        r.atoms[4].start,
                        "else-canvas-edit-input",
                        format!(
                            "`{}` gets messages from outlet {} of `{}`: pdlang lowers ELSE's `canvas.edit` only \
                             for a bang into it (from `loadbang`, `lb`, `loadbanger`, `bng`, a `trigger` bang \
                             outlet or a `bang` message box); ELSE's canvas.edit.c has no method for anything else",
                            class,
                            outlet,
                            item_text(f, s)
                        ),
                    )
                    .code(Code::NoMethod)
                    .in_file(&f.path),
                );
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        Some(elsevar::canvas_edit_replacement(&text(2), &text(3)))
    }

    /// libpd / pdlang mode: the record(s) that replace the ELSE `receiver` or `sender` box at record `ri` of `f` (its
    /// atoms resolved in `new_raw`) by vanilla `[r]` / `[s]` boxes of the names it binds or sends to
    /// ([`elsenames::bound_names`], [`elsenames::receiver_replacement`], [`elsenames::sender_replacement`]); a
    /// receiver with a box wired into it by an [`elsenames::RECEIVER_CLASS`] box of its names and the canvas
    /// environment a symbol into it is realised against ([`elsenames::receiver_box`]), which the control layer
    /// lowers. `None`, with an error, for a box wired into a sender's name inlets, a name that is not one plain symbol,
    /// or a fed receiver's environment argument the box cannot carry.
    fn else_names(
        &mut self,
        f: &Rc<PdFile>,
        ri: usize,
        new_raw: &[Option<String>],
    ) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let receiver = elsenames::is_receiver_class(&class);
        let what = if receiver { "receiver" } else { "sender" };
        let mut ok = true;
        let canvas = r.canvas.and_then(|c| f.canvases.get(c));
        let me = canvas.and_then(|c| c.items.iter().find(|it| it.rec == ri));
        let fed = match (canvas, me) {
            (Some(c), Some(me)) => receiver && elsenames::fed(c, me.ordinal),
            _ => false,
        };
        if let (Some(c), Some(me), false) = (canvas, me, receiver) {
            for k in c.connects.iter().filter(|k| k.dst == me.ordinal) {
                if k.inlet == InletIdx::new(0) {
                    continue;
                }
                let from = c
                    .items
                    .get(k.src)
                    .map(|s| item_text(f, s))
                    .unwrap_or_default();
                let msg = format!(
                    "`{}` gets messages into its inlet {} from outlet {} of `{}`: pdlang lowers ELSE's `sender` \
                     only with nothing wired into its name inlets (1 and 2); a symbol there sets the name it \
                     sends to (ELSE's sender.c `symbolinlet_new`), which is not modelled",
                    class, k.inlet, k.outlet, from
                );
                // one error per box: the first wire refused names it
                self.err(f, r.atoms[4].start, "else-sender-name", msg);
                ok = false;
                break;
            }
        }
        let mut atoms = Vec::new();
        for (k, (t, resolved)) in r.atoms.iter().zip(new_raw).enumerate().skip(5) {
            match elsenames::atom(&t.raw(src), resolved.as_deref()) {
                Some(a) => atoms.push(a),
                None => {
                    self.err(
                        f,
                        t.start,
                        "else-names-arg",
                        format!(
                            "creation argument `{}` of `{}` is not one float or symbol once Pd has loaded the box: \
                             pdlang lowers ELSE's `{}` only for those",
                            text(k),
                            class,
                            what
                        ),
                    );
                    return None;
                }
            }
        }
        let creation = elsenames::creation(&atoms);
        let frames = elseargs::instance_frames();
        let names = elsenames::bound_names(&creation, &frames, r.canvas.unwrap_or(0));
        for (n, written) in names.iter().zip(&creation.names) {
            if !elsenames::plain_name(n) {
                self.err(
                    f,
                    r.atoms[4].start,
                    "else-names-name",
                    format!(
                        "`{}` names `{}` (realised `{}`), which is not one plain symbol: pdlang lowers ELSE's `{}` \
                         only with names it can write as a vanilla `{}` box's argument",
                        class,
                        written,
                        n,
                        what,
                        if receiver { "r" } else { "s" }
                    ),
                );
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        if fed {
            // `receiver_proxy_symbol` realises a symbol against the walked root and prefixes it with the box's own
            // canvas: what reaches the inlet only the control layer knows
            let (Some(own), Some(env)) =
                (frames.last(), elsenames::walked(&frames, creation.depth))
            else {
                return None;
            };
            if let Some(a) = env.args.iter().find(|a| !elsedollsym::writable(a)) {
                self.err(
                    f,
                    r.atoms[4].start,
                    "else-receiver-env",
                    format!(
                        "`{}` has a box wired into its inlet and realises a symbol there against a canvas whose \
                         creation argument `{}` is not one float or plain symbol: pdlang lowers ELSE's `receiver` fed \
                         a symbol only against arguments of those",
                        class, a
                    ),
                );
                return None;
            }
            let prefix = creation
                .local
                .then(|| elsenames::local_prefix(own.zero, r.canvas.unwrap_or(0)));
            return Some(elsenames::receiver_box(
                &text(2),
                &text(3),
                &names,
                env,
                prefix.as_deref(),
            ));
        }
        Some(if receiver {
            elsenames::receiver_replacement(&text(2), &text(3), &names)
        } else {
            elsenames::sender_replacement(&text(2), &text(3), &names)
        })
    }

    /// libpd / pdlang mode: the record that replaces the ELSE `dollsym` box at record `ri` of `f` (its atoms resolved
    /// in `new_raw`) by a box of the canvas environment its depth walks to and its stored symbol, realised
    /// ([`elsedollsym::replacement`]); `None`, with an error, for a creation argument that is not one float or
    /// symbol, a stored symbol that is not one plain symbol once realised, or an environment argument the box cannot
    /// carry.
    fn else_dollsym(
        &mut self,
        f: &PdFile,
        ri: usize,
        new_raw: &[Option<String>],
    ) -> Option<String> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let class = text(4);
        let mut atoms = Vec::new();
        for (k, (t, resolved)) in r.atoms.iter().zip(new_raw).enumerate().skip(5) {
            match elsenames::atom(&t.raw(src), resolved.as_deref()) {
                Some(a) => atoms.push(a),
                None => {
                    self.err(
                        f,
                        t.start,
                        "else-dollsym-arg",
                        format!(
                            "creation argument `{}` of `{}` is not one float or symbol once Pd has loaded the box: \
                             pdlang lowers ELSE's `dollsym` only for those",
                            text(k),
                            class
                        ),
                    );
                    return None;
                }
            }
        }
        let (depth, sym) = elsedollsym::creation(&atoms);
        let frames = elseargs::instance_frames();
        let env = elsenames::walked(&frames, depth)?.clone();
        if let Some(a) = env.args.iter().find(|a| !elsedollsym::writable(a)) {
            self.err(
                f,
                r.atoms[4].start,
                "else-dollsym-env",
                format!(
                    "`{}` realises its symbols against a canvas whose creation argument `{}` is not one float or \
                     plain symbol: pdlang lowers ELSE's `dollsym` only against arguments of those",
                    class, a
                ),
            );
            return None;
        }
        let stored = sym.as_deref().map(|s| elsenames::realize(s, &env));
        if let (Some(s), Some(w)) = (stored.as_deref(), sym.as_deref()) {
            if !s.is_empty() && !elsedollsym::stored_writable(s) {
                self.err(
                    f,
                    r.atoms[4].start,
                    "else-dollsym-name",
                    format!(
                        "`{}` stores `{}` (realised `{}`), which is not one plain symbol: pdlang lowers ELSE's \
                         `dollsym` only for symbols that realise to one",
                        class, w, s
                    ),
                );
                return None;
            }
        }
        Some(elsedollsym::replacement(
            &text(2),
            &text(3),
            &env,
            stored.as_deref(),
        ))
    }

    /// hvcc's library abstraction `class` looks `fall` up outside its own dir, i.e. in the
    /// user's search paths first ([A4]): a user file of that name would change it — refused. In a pd mode a
    /// vanilla `class` is Pd's built-in (a C class, e.g. `poly` in src/x_midi.c), which loads no file: nothing
    /// a user file names can change it.
    fn check_fallthrough(&mut self, f: &PdFile, pos: Pos, class: &str, fall: &[&str]) {
        if self.builtin_first && crate::vanilla_classes::is_vanilla_class(class) {
            return;
        }
        for name in fall {
            if self.builtin_first && crate::vanilla_classes::is_vanilla_class(name) {
                // In a pd mode such a name is Pd's built-in, never the user's file
                continue;
            }
            if let Some(d) = self
                .search
                .iter()
                .chain(self.global.iter())
                .find(|d| d.join(format!("{}.pd", name)).is_file())
                .cloned()
            {
                self.err(
                    f,
                    pos,
                    "abstraction-shadows-library",
                    format!(
                        "hvcc's library abstraction `{}` looks up `{}` in the user's search \
                         paths before its own library, so it would load `{}`; pdlang lowers \
                         `{}` from hvcc's own library text and does not model that",
                        class,
                        name,
                        d.join(format!("{}.pd", name)).display(),
                        class
                    ),
                );
            }
        }
    }

    /// Inline one user-abstraction instance: `#N canvas` (its header) + its resolved records +
    /// `#X restore x y pd`, with the origin of each of its records ([`Expander::expand`]; the restore's is the box,
    /// record `ri` of `f`). `None` when refused (errors recorded).
    fn instance(
        &mut self,
        f: &Rc<PdFile>,
        ri: usize,
        file: &std::path::Path,
        class: &str,
        new_raw: &[Option<String>],
    ) -> Option<(String, Vec<(usize, Origin)>)> {
        self.instance_of(f, ri, file, class, InstanceArgs::Box(new_raw))
    }

    /// [`Expander::instance`] with the instance's `$1..` given by `args`: the box's own arguments (their resolved
    /// text `new_raw`, each checked to be one plain atom), or a list the caller made ([`clone`]).
    fn instance_of(
        &mut self,
        f: &Rc<PdFile>,
        ri: usize,
        file: &std::path::Path,
        class: &str,
        args: InstanceArgs,
    ) -> Option<(String, Vec<(usize, Origin)>)> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let fname = file.display().to_string();
        // The instance's canvas is one deeper than the file holding its box (`stack`: the root and the abstractions
        // being expanded); the expansion recurses once per level, so a deeper one is refused at its box.
        if let Some(why) = pdparse::canvas_limit(self.stack.len() as u32 + 1, 0) {
            self.err(
                f,
                r.start,
                "canvas-depth",
                format!("abstraction `{}` (`{}`): {}", class, fname, why),
            );
            return None;
        }
        if let Some(name) = self.argdep.clone() {
            self.err(
                f,
                r.start,
                "dollar-zero-unknown",
                format!(
                    "the `$0` of abstraction `{}` depends on hvcc's library instance count, and \
                     the earlier `{}` has an argument-dependent count (not modelled)",
                    class, name
                ),
            );
            return None;
        }
        let text = match read_abstraction(file) {
            Ok(t) => t,
            Err(e) => {
                self.err(
                    f,
                    r.start,
                    "abstraction-unreadable",
                    format!(
                        "abstraction `{}` (`{}`) cannot be read: {}",
                        class, fname, e
                    ),
                );
                return None;
            }
        };
        let text = if self.builtin_first {
            pd_page_restores(&text).into_owned()
        } else {
            text
        };
        let af = Rc::new(PdFile::parse_for(&fname, &text, self.builtin_first));
        // In a pd mode a connect to a missing box is dropped with a warning (`expand`), not refused.
        let es: Vec<Diag> = af
            .errors()
            .filter(|d| !(self.builtin_first && d.id == Some("connect-range")))
            .map(|d| d.clone().in_file(&af.path))
            .collect();
        if !es.is_empty() {
            self.err(
                f,
                r.start,
                "abstraction-malformed",
                format!(
                    "object class `{}` resolves to the user abstraction `{}`, which is malformed:",
                    class, fname
                ),
            );
            self.errs.extend(es);
            return None;
        }
        let new_raw = match args {
            InstanceArgs::Box(new_raw) => new_raw,
            InstanceArgs::Given(given) => {
                return self.instance_body(f, ri, file, class, af, fname, given)
            }
        };
        let mut args: Vec<String> = Vec::new();
        for (t, nr) in r.atoms.iter().zip(new_raw.iter()).skip(5) {
            let v = nr.clone().unwrap_or_else(|| t.raw(src).into_owned());
            if !plain_value(&v) {
                self.err(
                    f,
                    t.start,
                    "abstraction-arg",
                    format!(
                        "creation argument `{}` of abstraction `{}` is not one plain atom (a \
                         space, backslash, `$`, `;` or `,` in it is not modelled)",
                        v, class
                    ),
                );
                return None;
            }
            args.push(v);
        }
        self.instance_body(f, ri, file, class, af, fname, args)
    }

    /// The instance of [`Expander::instance_of`] once its file `af` (read from `file`, named `fname`) is parsed and
    /// its `$1..` are `args`.
    #[allow(clippy::too_many_arguments)]
    fn instance_body(
        &mut self,
        f: &Rc<PdFile>,
        ri: usize,
        file: &std::path::Path,
        class: &str,
        af: Rc<PdFile>,
        fname: String,
        args: Vec<String>,
    ) -> Option<(String, Vec<(usize, Origin)>)> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        if self.first_abs.is_none() {
            // the position is in the file that holds the box (root: the user's file)
            self.first_abs = Some((
                format!("`{}` (user abstraction `{}`)", class, fname),
                r.start,
                f.path.clone(),
            ));
        }
        self.info.instances += 1;
        if file != std::path::Path::new(EMBEDDED_POLY_PATH) {
            // `files` is the dependency list of the depfile: the embedded text is no file
            self.info.files.push(fname.clone());
        }
        self.info.dollar_zeros.push(self.counter + 1);
        self.stack.push(canon(file));
        let outer = self.chain.clone();
        let mut chain = outer.as_ref().clone();
        if let Some(t) = r.atoms.get(4) {
            chain.push(InstanceAt {
                text: places::box_text(f, ri),
                file: f.path.clone(),
                line: t.start.line,
                col: t.start.col,
            });
        }
        self.chain = Rc::new(chain);
        let mut origins = Vec::new();
        let body = elseargs::in_instance(self.counter + 1, args.clone(), || {
            self.expand(&af, &args, false, &mut origins)
        });
        self.chain = outer.clone();
        self.stack.pop();
        // An unchanged body is its records joined as `expand` writes them: `origins` holds for it too.
        let body_text = body.unwrap_or_else(|| {
            (0..af.records.len())
                .map(|i| format!("{};\n", af.raw(i)))
                .collect()
        });
        origins.push((
            body_text.len(),
            Origin {
                file: f.clone(),
                rec: ri,
                chain: outer,
            },
        ));
        let x = r
            .atoms
            .get(2)
            .map(|t| t.raw(src).into_owned())
            .unwrap_or_default();
        let y = r
            .atoms
            .get(3)
            .map(|t| t.raw(src).into_owned())
            .unwrap_or_default();
        Some((
            format!("{}#X restore {} {} pd;\n", body_text, x, y),
            origins,
        ))
    }

    /// libpd / pdlang mode: the sub-patch that replaces the `clone` box at record `ri` of `f` (its atoms resolved in
    /// `new_raw`, those carrying a `$0` number marked in `zero_at`), with the origin of each of its records:
    /// [`clone`]. The instances are [`Expander::instance_of`]'s, each its own `$0`; every other record comes from the
    /// box but the closing `#X restore`, which has no origin, so the sub-patch is a plain `[pd]`, not an instance.
    /// The box's `#A saved` records in `saved` (the file's, [`saved::Saved`]) go to its instances' `savestate`
    /// boxes, and its last `#A set` record's phase starts the round-robin phase. `None` when refused (errors
    /// recorded).
    fn clone_box(
        &mut self,
        f: &Rc<PdFile>,
        ri: usize,
        new_raw: &[Option<String>],
        zero_at: &[bool],
        local: &std::path::Path,
        saved: &mut saved::Saved,
    ) -> Option<(String, Vec<(usize, Origin)>)> {
        let r = &f.records[ri];
        let src = f.src.as_bytes();
        let text = |k: usize| {
            new_raw[k]
                .clone()
                .unwrap_or_else(|| r.atoms[k].raw(src).into_owned())
        };
        let at = r.atoms[4].start;
        let refuse = |me: &mut Self, pos: Pos, (code, msg): clone::Refusal| {
            me.errs.push(
                diag(Severity::Error, pos, "clone", msg)
                    .code(code)
                    .about_class(clone::CLASS)
                    .in_file(&f.path),
            );
        };
        let atoms: Vec<String> = (5..r.atoms.len()).map(text).collect();
        let spec = match clone::read(&atoms) {
            Ok(s) => s,
            Err(e) => {
                refuse(self, at, e);
                return None;
            }
        };
        let x = text(2);
        let y = text(3);
        let from_box = |chain: &Rc<Vec<InstanceAt>>| Origin {
            file: f.clone(),
            rec: ri,
            chain: chain.clone(),
        };
        let header = "#N canvas 0 0 450 300 10;\n";
        let spec = match spec {
            clone::Read::Empty => {
                return Some((
                    format!("{}#X restore {} {} pd;\n", header, x, y),
                    vec![(0, from_box(&self.chain))],
                ))
            }
            clone::Read::Spec(s) => s,
        };
        let name = &spec.name;
        if crate::vanilla_classes::is_vanilla_class(name) {
            refuse(
                self,
                at,
                (
                    Code::BadArgument,
                    format!(
                        "clone: `{}` is not an abstraction but a built-in class: vanilla Pd posts \"clone: can't \
                         clone '{}' because it's not an abstraction\" and creates no box",
                        name, name
                    ),
                ),
            );
            return None;
        }
        let Some(file) = self.find(local, name) else {
            refuse(
                self,
                at,
                (
                    Code::BadArgument,
                    format!(
                        "clone: abstraction `{}` was not found: vanilla Pd posts \"clone: can't create subpatch \
                         '{}'\" and creates no box",
                        name, name
                    ),
                ),
            );
            return None;
        };
        if self.stack.contains(&canon(&file)) {
            self.err(
                f,
                r.start,
                "abstraction-recursion",
                format!(
                    "object class `{}` is the abstraction `{}` itself or one of its callers: vanilla Pd nests it \
                     until its object loading depth limit and then creates nothing more (\"maximum object loading \
                     depth 1000 reached\", src/m_class.c `new_anything`), so the recursion is refused",
                    name,
                    file.display()
                ),
            );
            return None;
        }
        for (i, v) in spec.args.iter().enumerate() {
            if !plain_value(v) {
                self.err(
                    f,
                    r.atoms[5 + spec.args_at + i].start,
                    "abstraction-arg",
                    format!(
                        "creation argument `{}` of abstraction `{}` is not one plain atom (a space, backslash, \
                         `$`, `;` or `,` in it is not modelled)",
                        v, name
                    ),
                );
                return None;
            }
        }
        // the abstraction's ports; a file that cannot be read or parsed is refused by its first instance
        let ports = read_abstraction(&file).ok().map(|t| {
            let af = PdFile::parse_for(&file.display().to_string(), &pd_page_restores(&t), true);
            let boxes: Vec<(&str, f64)> = af
                .canvases
                .first()
                .map(|c| {
                    c.items
                        .iter()
                        .filter_map(|it| match &it.kind {
                            ItemKind::Obj { class: Some(t), .. }
                                if matches!(
                                    t.text.as_str(),
                                    "inlet" | "inlet~" | "outlet" | "outlet~"
                                ) =>
                            {
                                Some((t.text.as_str(), it.x.unwrap_or(0.0)))
                            }
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            clone::port_kinds(&boxes)
        });
        let (ins, outs) = ports.unwrap_or((vec![false], Vec::new()));
        // a message box wired into a control inlet of the clone that sends a method the expansion does not build;
        // one that sends a method of the round-robin phase, or any other source (its messages are known only at run
        // time), makes the router build the phase. What the router's paths do with a bang depends on every source,
        // so the message boxes are read before any is refused. What is wired into a signal inlet reaches the
        // instances through the sub-patch's `inlet~` (`clone::router`).
        let mut phase = false;
        let mut run_time_sources: Vec<String> = Vec::new();
        let mut boxes: Vec<(Pos, Vec<Vec<String>>)> = Vec::new();
        let canvas = r.canvas.and_then(|c| f.canvases.get(c));
        if let Some(c) = canvas {
            let me = c.items.iter().find(|it| it.rec == ri).map(|it| it.ordinal);
            let control = |k: &Connect| ins.get(k.inlet.index()) != Some(&true);
            for k in c
                .connects
                .iter()
                .filter(|k| Some(k.dst) == me && control(k))
            {
                let Some(ItemKind::Msg { atoms }) = c.items.get(k.src).map(|s| &s.kind) else {
                    phase = true;
                    if let Some(s) = c.items.get(k.src) {
                        let named = format!("`{}` (line {})", written_box(f, s.rec), s.pos.line);
                        if !run_time_sources.contains(&named) {
                            run_time_sources.push(named);
                        }
                    }
                    continue;
                };
                let local_part = atoms.split(|t| t.kind == Kind::EscSemi).next();
                let messages: Vec<Vec<String>> = local_part
                    .unwrap_or_default()
                    .split(|t| t.kind == Kind::EscComma)
                    .map(|m| m.iter().map(|t| t.text.clone()).collect())
                    .collect();
                phase |= clone::sends_phase(&messages);
                boxes.push((c.items[k.src].pos, messages));
            }
        }
        let paths = clone::Paths::of(
            boxes.iter().map(|(_, m)| m.as_slice()),
            !run_time_sources.is_empty(),
        );
        for (pos, messages) in &boxes {
            if let Some(e) = clone::message_refusal(messages, paths) {
                refuse(self, *pos, e);
                return None;
            }
        }
        // the phase Pd holds once the file is read: n-1 unless an `#A set` record moved it (`clone_set`)
        let held = saved.clone_phase.remove(&ri).unwrap_or(spec.n as i64 - 1);
        let router = clone::router(
            &ins,
            &outs,
            spec.n,
            spec.start,
            phase.then_some(held),
            paths,
        );
        let mut records = saved.take_clone(ri, spec.n).into_iter();
        let mut out = String::from(header);
        let mut origins = vec![(0, from_box(&self.chain))];
        for rec in &router.head {
            origins.push((out.len(), from_box(&self.chain)));
            out.push_str(rec);
            out.push_str(";\n");
        }
        for j in 0..spec.n {
            // `$0` is the instance's own; `$1` its number (no `$0` in it), then the box's arguments as written
            self.zero_args = std::iter::once(true)
                .chain((!spec.suppress).then_some(false))
                .chain(
                    (0..spec.args.len())
                        .map(|i| zero_at.get(5 + spec.args_at + i).copied().unwrap_or(false)),
                )
                .collect();
            // the instance's `#A saved` records, which Pd sends while the file is read, before any loadbang
            saved::set_next(records.next().unwrap_or_default());
            let made = self.instance_of(
                f,
                ri,
                &file,
                name,
                InstanceArgs::Given(spec.instance_args(j)),
            );
            saved::take_next();
            let (t, inner) = made?;
            let base = out.len();
            origins.extend(inner.into_iter().map(|(o, x)| (base + o, x)));
            out.push_str(&t);
        }
        for rec in &router.tail {
            origins.push((out.len(), from_box(&self.chain)));
            out.push_str(rec);
            out.push_str(";\n");
        }
        out.push_str(&format!("#X restore {} {} pd;\n", x, y));
        if !run_time_sources.is_empty() {
            // once per box: each instance of an abstraction holding the clone expands it again
            let w = Warning::in_file(
                crate::diag::CLONE_RUN_TIME_SOURCE,
                &f.path,
                at.line,
                at.col,
                clone::run_time_source_text(&written_box(f, ri), &run_time_sources),
            );
            if !self.info.warnings.iter().any(|k| k.repeats(&w)) {
                self.info.warnings.push(w);
            }
        }
        Some((out, origins))
    }
}

/// The box of record `ri` of `f` as written in the patch, its `\$` unescaped: an object box's class and arguments,
/// a sub-patch's `pd <name>`, else the record's kind (`floatatom`).
fn written_box(f: &PdFile, ri: usize) -> String {
    let r = &f.records[ri];
    let src = f.src.as_bytes();
    let raw = |k: usize| r.atoms[k].raw(src).replace("\\$", "$");
    match r.text(1) {
        Some("obj" | "restore") if r.atoms.len() > 4 => {
            (4..r.atoms.len()).map(raw).collect::<Vec<_>>().join(" ")
        }
        Some(kind) => kind.to_string(),
        None => String::new(),
    }
}

/// The `Compat::Pdparse` lowering: the tree's records and canvas structure, pdparse's legacy
/// record view, ordinal rule and flattening (moved from `pdparse.rs` unchanged).
mod legacy {
    use super::*;
    use crate::pdparse::InletIdx;
    use crate::pdparse::NodeId;
    // pdparse's record splitter and width-suffix strip (hvcc `RE_WIDTH = r", f \d+$"`): one copy.
    use crate::pdparse::{split_records, strip_width};

    /// The reading the flattening numbers nodes by ([`boxindex::takes_node`]): the tree's
    /// ([`PdFile::reading`]); under `Compat::Pdparse` hvcc's, which pdparse numbers by.
    fn reading_of(f: &PdFile, compat: Compat) -> Reading {
        match compat {
            #[cfg(test)]
            Compat::Pdparse => Reading::Hvcc,
            Compat::Hvcc => f.reading,
        }
    }

    /// Pd's reading: the first `#X` record pdlang does not read ([`XRecord::Unknown`]: a canvas command or a typed
    /// message, which Pd would run), refused before anything is numbered; a selector the canvas has no method for
    /// ([`XRecord::NoMethod`]) is a warning of the load, not refused. hvcc's reading keeps an unknown record as a
    /// placeholder node, whose refusal names it.
    fn refuse_unknown(f: &PdFile, reading: Reading) -> Result<(), ParseError> {
        if reading != Reading::Pd {
            return Ok(());
        }
        for (ri, r) in f.records.iter().enumerate() {
            if r.text(0) != Some("#X") {
                continue;
            }
            if let Some(sel) = r.text(1) {
                if boxindex::x_record(sel, reading) == XRecord::Unknown {
                    return Err(ParseError {
                        record: ri + 1,
                        reason: boxindex::pd_unread_text(sel),
                    });
                }
            }
        }
        Ok(())
    }

    /// `#N struct` (Pd's reading, [`boxindex::n_record_ok`]): a template, read and ignored.
    fn is_struct_record(toks: &[&str], reading: Reading) -> bool {
        toks.first() == Some(&"#N")
            && toks.get(1) != Some(&"canvas")
            && boxindex::n_record_ok(toks.get(1).copied(), reading)
    }

    /// A record's atoms. pdparse: Rust `split_whitespace` (D2: an escaped space splits). hvcc
    /// (`split_line`, [Q1] [Q2]): split only on NON-escaped whitespace, then `\ ` -> ` `, so
    /// `bladie\ @hv_table` is ONE atom `bladie @hv_table`. A backslash escapes the next char (kept
    /// raw: `\$1`, `\,` stay as pdparse keeps them); only the escaped space is unescaped, as hvcc.
    fn split_atoms(seg: &str, compat: Compat) -> Vec<String> {
        match compat {
            #[cfg(test)]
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

    pub(super) fn to_patch(f: &PdFile, compat: Compat, pd_ties: bool) -> Result<Patch, ParseError> {
        let reading = reading_of(f, compat);
        refuse_unknown(f, reading)?;
        let raws: Vec<&str> = (0..f.records.len()).map(|i| f.raw(i)).collect();
        let canvases = raws
            .iter()
            .filter(|r| r.trim().starts_with("#N canvas"))
            .count();
        if canvases >= 2 {
            if let Some(p) = nested(f, &raws, compat, reading, false, pd_ties, &[])? {
                return Ok(p);
            }
        }
        parse_flat_segs(
            raws.iter().enumerate().map(|(i, r)| (i + 1, *r)),
            false,
            compat,
            reading,
        )
    }

    /// The control `pd` flattening ONLY (S6: an inlined abstraction must flatten): `Ok(None)`
    /// where pdparse's eligibility rule would fall back to the flat parse.
    ///
    /// This S6 path also accepts an ARRAY GRAPH of the root canvas
    /// ([`is_root_array_graph`]): it is a child canvas like a `pd` one (one ordinal, its restore placeholder kept)
    /// that flattens to nothing; its `#X array` / `#A` / `#X coords` records do not make the file
    /// unflattenable. This does not apply to the abstraction-free path ([`to_patch`], D3).
    ///
    /// `abs[c]`: canvas `c` of `f` is an inlined abstraction instance (`Patch::pd_canvases`, the pd modes).
    pub(super) fn flattened_with_arrays(
        f: &PdFile,
        compat: Compat,
        pd_ties: bool,
        abs: &[bool],
    ) -> Result<Option<Patch>, ParseError> {
        let reading = reading_of(f, compat);
        refuse_unknown(f, reading)?;
        let raws: Vec<&str> = (0..f.records.len()).map(|i| f.raw(i)).collect();
        nested(f, &raws, compat, reading, true, pd_ties, abs)
    }

    /// One canvas while flattening (pdparse's `Frame`), built from a tree canvas.
    struct Frame {
        recs: Vec<String>,
        meta: Vec<(i64, usize)>,
        kids: Vec<usize>,
        depth: u32,
        flattenable: bool,
        /// A `~` object box made the historical rule refuse this canvas (kept apart
        /// from `flattenable`, which is every OTHER reason: arrays, `#X coords`, `#A`).
        tilde: bool,
        opaque: bool,
        /// An inlined abstraction instance (`Patch::pd_canvases`).
        abstraction: bool,
    }

    /// pdparse's `parse_nested`, with the canvas stack replaced by the tree's ownership. `abs`: as
    /// [`flattened_with_arrays`]'s.
    #[allow(clippy::too_many_arguments)]
    fn nested(
        f: &PdFile,
        raws: &[&str],
        compat: Compat,
        reading: Reading,
        array_graphs: bool,
        pd_ties: bool,
        abs: &[bool],
    ) -> Result<Option<Patch>, ParseError> {
        // A canvas too deep or past the node numbering's room is refused before anything recurses over the tree.
        for c in &f.canvases {
            if let Some(reason) = pdparse::canvas_limit(c.depth, c.id + 1) {
                return Err(ParseError {
                    record: c.header + 1,
                    reason,
                });
            }
        }
        // The canvases that are root array graphs (only with `array_graphs`, the S6 path).
        let agraph: Vec<bool> = f
            .canvases
            .iter()
            .map(|c| array_graphs && is_root_array_graph(f, c))
            .collect();
        let mut frames: Vec<Frame> = f
            .canvases
            .iter()
            .map(|c| Frame {
                recs: Vec::new(),
                meta: Vec::new(),
                kids: Vec::new(),
                depth: c.depth,
                flattenable: true,
                tilde: false,
                opaque: false,
                abstraction: abs.get(c.id).copied().unwrap_or(false),
            })
            .collect();
        // hvcc reads `#X coords` as `pass` (hvcc_quotes101.txt BE01-BE05),
        // an `#X array` as a public `table` with no ordinal and `#A` as its values, in ANY canvas, and a canvas closed by
        // `#X restore x y graph` as a sub-graph like a `pd` one. Under Compat::Hvcc none of them stops the flattening
        // (the tables come from [`array_decls`], file-wide). Compat::Pdparse keeps pdparse's rule (the S2 proof).
        let hv_graphs = compat == Compat::Hvcc;
        let mut serial = 0usize;
        // A file with a signal -> control class flattens signal sub-canvases too.
        let sigctl = pdparse::file_has_sigctl(raws.iter().map(|r| strip_width(r.trim())));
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
            if is_struct_record(&toks, reading) {
                // A template (Pd writes them before the root canvas): a record of the root frame, no node.
                if let Some(fr) = frames.get_mut(rec.canvas.unwrap_or(0)) {
                    fr.recs.push(seg.to_string());
                }
                continue;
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
                    if (agraph[child] || hv_graphs) && toks.get(4) == Some(&"graph") {
                        // A root array graph is a child like a `pd` one ([A2] [A3]); so is,
                        // under Compat::Hvcc, every `graph` canvas, at any depth (hvcc_quotes101.txt BE01 BE02).
                        frames[parent].kids.push(child);
                    } else if toks.get(4) != Some(&"pd") {
                        return Ok(None);
                    } else if toks.get(5) == Some(&"@hv_obj")
                        && !(reading == Reading::Pd
                            && matches!(f.canvases[child].kind, CanvasKind::Subpatch { .. }))
                    {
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
                    Some("coords") | Some("array") => {
                        // Not in a root array graph ([A4] [A5]: no ordinal, `pass`); under
                        // Compat::Hvcc in no canvas (BE03 BE04: a public `table` with no ordinal; `pass`).
                        if fr.depth > 1 && !agraph[cur] && !hv_graphs {
                            fr.flattenable = false;
                        }
                    }
                    // `#X connect`, `#X declare`, `#X f`, in Pd's reading `#X xlabel` / `#X ylabel`: no node.
                    Some(sel) if !boxindex::takes_node(sel, reading) => {}
                    _ => {
                        if toks.get(1) == Some(&"obj")
                            && toks
                                .get(4)
                                .map(|c| c.ends_with('~') && !(sigctl && *c != "outlet~"))
                                .unwrap_or(false)
                        {
                            fr.tilde = true;
                        }
                        let x = toks.get(2).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
                        fr.meta.push((x, serial));
                        serial += 1;
                    }
                }
            } else if toks.first() == Some(&"#A")
                && fr.depth > 1
                && !agraph[cur]
                && !hv_graphs
                && !(reading == Reading::Pd && toks.get(1) == Some(&"saved"))
            {
                // `#A` only extends the open table (BE05); in Pd's reading an `#A saved` is a `savestate`'s
                // record ([`super::saved`]).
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
        // The historical rule: no `~` box anywhere (bar the sigctl exception).
        let s5 = if frames.iter().all(|fr| fr.opaque || !fr.tilde) {
            false
        } else if compat == Compat::Hvcc
            && frames
                .iter()
                .any(|fr| !fr.opaque && fr.depth > 1 && fr.tilde)
        {
            // S5: a file the historical rule parses flat ONLY because a
            // SUB-canvas holds a `~` box takes the signal sub-patch flattening (hvcc's reading:
            // Compat::Hvcc only, so Compat::Pdparse stays pdparse::parse_patch, the S2 proof).
            true
        } else if compat == Compat::Hvcc {
            // D3 narrowed (D3N): the `~` boxes are all in the ROOT canvas and every sub-canvas is
            // control-only. The flat D3 parse would number the sub-patch's objects in the root and read its `#X connect`
            // lines as root edges; hvcc numbers and connects each canvas on its own (quotes BD01, BC10, BC11, BC13), so the
            // sub-patch flattens by the historical rule (`splice_child`), as in a file without `~` boxes. Compat::Hvcc only:
            // Compat::Pdparse keeps the flat parse (the S2 proof). docs/DESIGN-parser.md D3.
            false
        } else {
            return Ok(None);
        };
        let mut next_base = 0usize;
        // Record the canvas tree for the snapshot~ order model also on the historical path, but
        // only where a queue snapshot~ can be (a file with a signal -> control object) and only for Compat::Hvcc:
        // every other historical patch stays equal to pdparse::parse_patch (S3 / S4, the pdtree_corpus driver).
        let tree = compat == Compat::Hvcc && sigctl;
        let mut p = flatten_frame(
            &frames,
            0,
            0,
            &mut next_base,
            (compat, reading),
            s5,
            tree,
            pd_ties,
        )?;
        if s5 && pd_ties {
            pdparse::pd_sig_let_messages(&mut p);
        }
        Ok(Some(p))
    }

    /// pdparse's `flatten_frame` (the splice is pdparse's [`pdparse::splice_child`]; with
    /// `s5`, [`pdparse::splice_child_s5`]). `tree`: fill `Patch::hv_tree` / `hv_outlets`
    /// on the historical path too.
    #[allow(clippy::too_many_arguments)]
    fn flatten_frame(
        frames: &[Frame],
        fi: usize,
        base: usize,
        next_base: &mut usize,
        (compat, reading): (Compat, Reading),
        s5: bool,
        tree: bool,
        pd_ties: bool,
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
            reading,
        )?;
        let g = |i: NodeId| NodeId::in_canvas(base / pdparse::SUB_BASE, i.index());
        let mut out = Patch {
            ignored_records: local.ignored_records,
            ..Patch::default()
        };
        for n in &local.nodes {
            let mut m = n.clone();
            m.index = g(n.index);
            out.nodes.push(m);
            if let Some((_, s)) = f.meta.get(n.index.index()) {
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
            .map(|n| g(n.index).untyped())
            .collect();
        for (r_node, &child) in restores.iter().zip(f.kids.iter()) {
            *next_base += 1;
            let cbase = pdparse::SUB_BASE * *next_base;
            let cp = flatten_frame(
                frames,
                child,
                cbase,
                next_base,
                (compat, reading),
                s5,
                tree,
                pd_ties,
            )?;
            // The canvas tree for Pd's loadbang walk (every mode's flattening; the pd modes read it): the child's id,
            // its parent's, its ordinal (the restore node's local index in the parent), and whether it is an
            // abstraction instance.
            out.pd_canvases.insert(
                cbase / pdparse::SUB_BASE,
                pdparse::PdCanvas {
                    parent: base / pdparse::SUB_BASE,
                    ordinal: *r_node - base,
                    abstraction: frames[child].abstraction,
                },
            );
            out.pd_canvases
                .extend(cp.pd_canvases.iter().map(|(k, v)| (*k, *v)));
            // inlet / inlet~ share ONE x-ordered let sequence (PdGraph.add_object). Among lets at
            // one x hvcc keeps file order (a stable sort); Pd (`pd_ties`) numbers the one later in the file
            // first: `canvas_resortinlets` / `canvas_resortoutlets` (src/g_graph.c) pick the largest x
            // repeatedly (the first of equal x in file order) and move each pick to the front.
            let lets = |names: &[&str]| -> Vec<usize> {
                let mut v: Vec<(i64, usize)> = cp
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.kind == NodeKind::Object
                            && names.contains(&n.name.as_str())
                            && n.index.canvas() == cbase / pdparse::SUB_BASE
                    })
                    .map(|n| (frames[child].meta[n.index.ordinal()].0, n.index.untyped()))
                    .collect();
                if pd_ties {
                    // `n.index` rises with file position inside one canvas.
                    v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
                } else {
                    v.sort_by_key(|p| p.0);
                }
                v.into_iter().map(|p| p.1).collect()
            };
            if s5 {
                // `outlet` / `outlet~` share one x-ranked sequence too ([P5]); the
                // signal lets are kept as identity nodes (pdparse::splice_child_s5).
                let inlets = lets(&["inlet", "inlet~"]);
                let outlets = lets(&["outlet", "outlet~"]);
                let is_sig = |i: usize| {
                    cp.nodes.iter().any(|n| {
                        n.index == NodeId::from_untyped(i)
                            && (n.name == "inlet~" || n.name == "outlet~")
                    })
                };
                // [V14]: does this sub-graph (its own sub-canvases included) process a signal?
                let processes = cp.nodes.iter().any(|n| {
                    n.kind == NodeKind::Object
                        && n.name.ends_with('~')
                        && n.name != "inlet~"
                        && n.name != "outlet~"
                        && !pdparse::is_sig_let(&n.name)
                });
                // Every CONTROL outlet of this child and what feeds it inside the child
                // (before the splice drops it): hvcc's `__outlet` leaf ([O8] [O9]).
                for &o in outlets.iter().filter(|o| !is_sig(**o)) {
                    let srcs: Vec<NodeId> = cp
                        .edges
                        .iter()
                        .filter(|e| e.dst_node == NodeId::from_untyped(o))
                        .map(|e| e.src_node)
                        .collect();
                    out.hv_outlets.insert(NodeId::from_untyped(o), srcs);
                }
                out.hv_outlets
                    .extend(cp.hv_outlets.iter().map(|(k, v)| (*k, v.clone())));
                let (spliced, drop) = pdparse::splice_child_s5(
                    &edges, &cp.edges, *r_node, &inlets, &outlets, &is_sig, pd_ties,
                );
                edges = spliced;
                // The canvas tree for hvcc's per-graph signal order (the child's
                // id, its parent's id, its ordinal = the restore node's local index in the parent).
                out.canvases.insert(
                    cbase / pdparse::SUB_BASE,
                    (base / pdparse::SUB_BASE, *r_node - base),
                );
                out.canvases
                    .extend(cp.canvases.iter().map(|(k, v)| (*k, *v)));
                for (rank, &o) in outlets.iter().enumerate() {
                    if is_sig(o) {
                        out.outlet_ranks
                            .insert(NodeId::from_untyped(o), OutletIdx::new(rank));
                    }
                }
                out.outlet_ranks
                    .extend(cp.outlet_ranks.iter().map(|(k, v)| (*k, *v)));
                // The same tree for the snapshot~ order model (both flattenings fill hv_tree).
                out.hv_tree.insert(
                    cbase / pdparse::SUB_BASE,
                    (base / pdparse::SUB_BASE, *r_node - base),
                );
                out.hv_tree.extend(cp.hv_tree.iter().map(|(k, v)| (*k, *v)));
                let own = |i: usize| inlets.contains(&i) || outlets.contains(&i);
                out.nodes.extend(
                    cp.nodes
                        .into_iter()
                        .filter(|n| !drop.contains(&n.index.untyped()))
                        .map(|mut n| {
                            if own(n.index.untyped()) && n.name == "inlet~" {
                                n.name = pdparse::SIG_LET_IN.to_string();
                            } else if own(n.index.untyped()) && n.name == "outlet~" {
                                // Pd runs every sub-patch in the DSP chain, one with no signal object too:
                                // in the pd modes (`pd_ties`) its `outlet~` passes what reaches it.
                                n.name = if processes || pd_ties {
                                    pdparse::SIG_LET_OUT
                                } else {
                                    pdparse::SIG_LET_ZERO
                                }
                                .to_string();
                            }
                            n
                        }),
                );
                out.nesting.extend(cp.nesting);
                out.nonfinite_args.extend(cp.nonfinite_args);
                out.ignored_records += cp.ignored_records;
                continue;
            }
            let inlets = lets(&["inlet", "inlet~"]);
            let outlets = lets(&["outlet"]);
            // The canvas tree and every (control) outlet with its in-canvas sources for the
            // run-time-queue snapshot~ order model (`Patch::hv_tree` / `hv_outlets`): a sub-patch holding
            // snapshot~ but no `outlet~` takes THIS (historical) flattening, not S5. `canvases` stays
            // S5-only (the delay / s~ rules read it). `tree` = Compat::Hvcc and a signal -> control object in the
            // file: every other historical patch must stay equal to pdparse::parse_patch.
            if tree {
                out.hv_tree.insert(
                    cbase / pdparse::SUB_BASE,
                    (base / pdparse::SUB_BASE, *r_node - base),
                );
                out.hv_tree.extend(cp.hv_tree.iter().map(|(k, v)| (*k, *v)));
                for &o in &outlets {
                    let srcs: Vec<NodeId> = cp
                        .edges
                        .iter()
                        .filter(|e| e.dst_node == NodeId::from_untyped(o))
                        .map(|e| e.src_node)
                        .collect();
                    out.hv_outlets.insert(NodeId::from_untyped(o), srcs);
                }
                out.hv_outlets
                    .extend(cp.hv_outlets.iter().map(|(k, v)| (*k, v.clone())));
            }
            let sig_inlet = |i: usize| {
                cp.nodes
                    .iter()
                    .any(|n| n.index == NodeId::from_untyped(i) && n.name == "inlet~")
            };
            let sig_src = |i: usize| {
                out.nodes
                    .iter()
                    .chain(cp.nodes.iter())
                    .any(|n| n.index == NodeId::from_untyped(i) && pdparse::sig_src_node(n))
            };
            let (spliced, keep) = pdparse::splice_child(
                &edges, &cp.edges, *r_node, &inlets, &outlets, &sig_inlet, &sig_src,
            );
            edges = spliced;
            let drop: Vec<usize> = inlets
                .iter()
                .chain(outlets.iter())
                .filter(|i| !keep.contains(i))
                .copied()
                .collect();
            out.nodes.extend(
                cp.nodes
                    .into_iter()
                    .filter(|n| !drop.contains(&n.index.untyped())),
            );
            out.nesting.extend(cp.nesting);
            out.nonfinite_args.extend(cp.nonfinite_args);
            out.ignored_records += cp.ignored_records;
        }
        out.edges = edges;
        Ok(out)
    }

    /// pdparse's `parse_flat_opts` over (record number, raw record text) pairs, nodes numbered by `reading`
    /// ([`boxindex::takes_node`]).
    fn parse_flat_segs<'a>(
        segs: impl Iterator<Item = (usize, &'a str)>,
        nested: bool,
        compat: Compat,
        reading: Reading,
    ) -> Result<Patch, ParseError> {
        let mut patch = Patch::default();
        let mut node_index: usize = 0;
        let mut saw_canvas = false;
        // The `text define` node an `#A` record sets (index into `patch.nodes`).
        let mut a_owner: Option<usize> = None;
        // Pd's reading: the `savestate` node the `#A saved` records right after its box fill ([`super::saved`]).
        let mut saved_owner: Option<usize> = None;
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
                "#N" if is_struct_record(&toks, reading) => patch.ignored_records += 1,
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
                    saved_owner = None;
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
                            // The arguments are typed by the reading's rule: Pd's (`binbuf_text`: `inf`, `nan` and
                            // `+5` are symbols) in the pd modes, Rust's parse in hvcc's (Python's `float()`), whose
                            // `inf` / `nan` texts hvcc cannot convert (`check_nonfinite_args`).
                            let mode = if reading == Reading::Pd {
                                pdparse::CompatMode::Libpd
                            } else {
                                pdparse::CompatMode::Hvcc
                            };
                            if toks.len() > 5 && mode.follows_hvcc() {
                                for (pos, t) in toks[5..].iter().enumerate() {
                                    if pdparse::is_nonfinite_text(t) {
                                        patch.nonfinite_args.push((
                                            NodeId::new(node_index),
                                            pos,
                                            (*t).to_string(),
                                        ));
                                    }
                                }
                            }
                            let args = if toks.len() > 5 {
                                toks[5..]
                                    .iter()
                                    .map(|t| match pdlex::atom_float(mode, t) {
                                        Some(n) => Arg::Num(n),
                                        None => Arg::Sym((*t).to_string()),
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            // `adc~` keeps its raw channel tokens too (pdparse.rs).
                            // `loadbang` / `r __hv_init` too (pdparse).
                            // `expr` keeps its raw atoms (hvcc's C text: `2` is an
                            // int literal, `2.0` a double; `\,` / `\;` / `$f1` as the file holds them).
                            let body = if (name == "dac~"
                                || name == "adc~"
                                || name == "print"
                                || ((name == "expr" || name == "expr~") && compat == Compat::Hvcc)
                                || pdparse::keeps_hv_init_raw(&name, toks.get(5).copied()))
                                && toks.len() > 5
                            {
                                toks[5..].iter().map(|t| (*t).to_string()).collect()
                            } else {
                                Vec::new()
                            };
                            if name == "text" && is_text_define_args(toks.get(5).copied()) {
                                a_owner = Some(patch.nodes.len());
                            }
                            if reading == Reading::Pd && name == "savestate" {
                                saved_owner = Some(patch.nodes.len());
                            }
                            patch.nodes.push(Node {
                                index: NodeId::new(node_index),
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
                                src_node: NodeId::new(src_node),
                                src_outlet: OutletIdx::new(src_outlet),
                                dst_node: NodeId::new(dst_node),
                                dst_inlet: InletIdx::new(dst_inlet),
                            });
                        }
                        other if !boxindex::takes_node(other, reading) => {
                            if other == "array" {
                                a_owner = None;
                            }
                            patch.ignored_records += 1;
                        }
                        // Pd's reading: a scalar is a box with no inlet or outlet that computes nothing; it keeps its
                        // index as a comment would and the lowering drops it as it drops a comment.
                        "scalar" if reading == Reading::Pd => {
                            patch.nodes.push(Node {
                                index: NodeId::new(node_index),
                                kind: NodeKind::Placeholder,
                                name: "text".to_string(),
                                args: Vec::new(),
                                body: Vec::new(),
                            });
                            node_index += 1;
                        }
                        "restore"
                            if nested
                                && toks.len() == 7
                                && toks[4] == "pd"
                                && toks[5] == "@hv_obj"
                                && pdparse::HV_OBJ_COLLAPSED.contains(&toks[6]) =>
                        {
                            patch.nodes.push(Node {
                                index: NodeId::new(node_index),
                                kind: NodeKind::Object,
                                name: format!("@hv_obj {}", toks[6]),
                                args: Vec::new(),
                                body: Vec::new(),
                            });
                            node_index += 1;
                        }
                        other => {
                            patch.nodes.push(Node {
                                index: NodeId::new(node_index),
                                kind: NodeKind::Placeholder,
                                name: other.to_string(),
                                args: Vec::new(),
                                // A GUI atom's atoms too (its send / receive names), a list box's included, and a
                                // restore's (`pd <name>`: the canvas binds `pd-<name>`; an inlined abstraction's is
                                // a bare `pd`).
                                body: if matches!(
                                    other,
                                    "msg" | "floatatom" | "symbolatom" | "listbox" | "restore"
                                ) {
                                    toks.iter().skip(4).map(|t| (*t).to_string()).collect()
                                } else {
                                    Vec::new()
                                },
                            });
                            node_index += 1;
                        }
                    }
                }
                "#A" if saved_owner.is_some() && toks.get(1) == Some(&"saved") => {
                    let body = &mut patch.nodes[saved_owner.expect("owner")].body;
                    body.extend(toks[2..].iter().map(|t| (*t).to_string()));
                    body.push(super::saved::RECORD_END.to_string());
                    patch.ignored_records += 1;
                }
                "#A" => {
                    // A `text define`'s `-k` contents (Pd binds `#A` to the text define or array created last): the
                    // record's atoms after `#A` become its node's body (a later `#A set` replaces them, as
                    // `text_define_set` clears first).
                    if let Some(i) = a_owner {
                        patch.nodes[i].body = toks[1..].iter().map(|t| (*t).to_string()).collect();
                    }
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

/// The class lookup per mode.
#[cfg(test)]
mod abslookup_tests;

/// An `#X array`'s place among the boxes ([`array_decls`]).
#[cfg(test)]
mod arrayplace_tests;

/// ELSE's `args` lowered at expansion ([`elseargs`]).
#[cfg(test)]
mod elseargs_tests;

/// ELSE's `default` lowered at expansion ([`elsedefault`]).
#[cfg(test)]
mod elsedefault_tests;

/// ELSE's `var` and `canvas.edit` lowered at expansion ([`elsevar`]).
#[cfg(test)]
mod elsevar_tests;

/// ELSE's `receiver` and `sender` with creation names lowered at expansion ([`elsenames`]).
#[cfg(test)]
mod elsenames_tests;

/// ELSE's `dollsym` rewritten at expansion with its canvas environment ([`elsedollsym`]).
#[cfg(test)]
mod elsedollsym_tests;

/// ELSE's `format` spelt at expansion ([`elseformat`]).
#[cfg(test)]
mod elseformat_tests;

/// The `-I <dir>` abstraction folders per mode.
#[cfg(test)]
mod incpath_tests;

/// The pd modes' load-time `$` expansion of an atom with several dollars ([`resolve_raw_pd`]).
#[cfg(test)]
mod dollsym_tests;

/// An object box's `$<digit>` with no backslash before it ([`resolve_obj_pd`], [`hv_bare_dollar_refusal`]).
#[cfg(test)]
mod dolload_tests;

/// The pd modes' `dollar-zero-value` reading of a `$0` inside a name ([`DOLLAR_ZERO_NAMES`], [`pd_load_dollars`]).
#[cfg(test)]
mod dzero_tests;

/// The pd modes' atom box names with a `#` or `$` (Pd's `gatom_unescapit`, then `canvas_realizedollar`).
#[cfg(test)]
mod atomhash_tests;

/// The canvas nesting and count limits (`pdparse::MAX_CANVAS_DEPTH`, `pdparse::MAX_CANVASES`).
#[cfg(test)]
mod depth_tests;

/// A `#X connect` to a missing box, outlet or inlet.
#[cfg(test)]
mod badconn_tests;

/// A `#X connect` repeating an earlier one of its canvas.
#[cfg(test)]
mod dupconn_tests;

/// A symbol atom `;` / `,` in a message box (`\\\;` / `\\\,` in the file).
#[cfg(test)]
mod escsep_tests;

/// A `pd @hv_obj <type>` box pdlang does not model: refused at the box ([`hv_ir_box`]).
#[cfg(test)]
mod hvir_tests;

/// The box-index rule ([`boxindex`]) per record kind in each reading, and its corpus check.
#[cfg(test)]
mod boxindex_tests;

/// `text sequence`'s outlets follow its flags, so a wire from its wait or end outlet is no bad connect.
#[cfg(test)]
mod textseq_ports_tests {
    use super::vanilla_ports;

    #[test]
    fn text_sequence_outlets_follow_its_flags() {
        let p = |a: &[&str]| vanilla_ports("text", a);
        assert_eq!(p(&["sequence", "t"]), Some((2, 2)));
        assert_eq!(p(&["sequence", "t", "-g"]), Some((2, 2)));
        assert_eq!(p(&["sequence", "t", "-w", "w"]), Some((2, 3)));
        assert_eq!(p(&["sequence", "t", "-w", "2"]), Some((2, 3)));
        assert_eq!(p(&["sequence", "t", "-w", "0"]), Some((2, 2)));
        assert_eq!(
            p(&["sequence", "t", "-t", "1", "msec", "-w", "1"]),
            Some((2, 3))
        );
        assert_eq!(
            p(&["sequence", "-s", "st", "f", "-g", "-w", "w"]),
            Some((2, 2))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdparse::InletIdx;
    use crate::pdparse::NodeId;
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
        f.diags.iter().filter_map(|d| d.id).collect()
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
            ItemKind::ListBox { .. } => "listbox".into(),
            ItemKind::Scalar { .. } => "scalar".into(),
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
        assert_eq!(g.diags[0].pos().unwrap().line, 3);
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

    /// A `#X declare` before a box and an `#X f` after one take NO ordinal in the tree (both readings) nor in
    /// `Compat::Pdparse` (pdparse numbers by hvcc's reading of the box-index rule), so a connect past them names
    /// the same boxes everywhere.
    #[test]
    fn declare_and_width_take_no_ordinal_in_every_path() {
        let pd = "#N canvas 0 0 1 1 10;\n#X declare -path abs;\n#X msg 0 0 bang;\n\
            #X obj 0 0 print;\n#X connect 1 0 2 0;\n#X f 12;\n";
        for f in [tree(pd), PdFile::parse_hvcc("t.pd", pd)] {
            assert_eq!(f.canvases[0].declares.len(), 1);
            assert_eq!(f.canvases[0].widths.len(), 1);
            // msg = 0, print = 1 -> `connect 1 0 2 0` names a box that does not exist
            assert_eq!(class(f.item(0, 0).unwrap()), "msg");
            assert_eq!(f.item(0, 1).unwrap().width, Some(12));
            assert_eq!(codes(&f), vec!["connect-range"]);
        }
        let p = tree(pd).to_patch(Compat::Pdparse).unwrap();
        let names: Vec<&str> = p.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["msg", "print"]);
        assert_eq!(p.ignored_records, 2, "declare + f");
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

    /// Under `Compat::Hvcc` a `#X declare` and an `#X f` before boxes take NO ordinal, so each
    /// `#X connect` reaches the box hvcc and Pd wire (Pdparse too).
    #[test]
    fn hvcc_declare_and_f_take_no_ordinal() {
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
        // the tree's own ordinals agree, and so does Pdparse
        assert_eq!(class(f.item(0, 1).unwrap()), "msg");
        let p = f.to_patch(Compat::Pdparse).unwrap();
        assert_eq!(p.nodes.len(), 3);
        assert_eq!(ends(&p), ends(&h));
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

    // ---- S6 part 1: the abstraction loader ----

    /// A fresh directory for one loader test (scratch, removed by the test).
    fn absdir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("pdtree_s6_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, text) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        dir
    }

    fn load(dir: &std::path::Path, root: &str) -> Result<(Patch, LoadInfo), LoadError> {
        let p = dir.join(root);
        let text = std::fs::read_to_string(&p).unwrap();
        load_patch_file_info(p.to_str().unwrap(), &text)
    }

    fn names(p: &Patch) -> Vec<String> {
        let mut v: Vec<&Node> = p.nodes.iter().collect();
        v.sort_by_key(|n| n.index);
        v.iter()
            .map(|n| {
                let a: Vec<String> = n
                    .args
                    .iter()
                    .map(|a| match a {
                        Arg::Num(x) => format!("{}", x),
                        Arg::Sym(s) => s.clone(),
                    })
                    .collect();
                if a.is_empty() {
                    n.name.clone()
                } else {
                    format!("{} {}", n.name, a.join(" "))
                }
            })
            .collect()
    }

    fn refused(r: Result<(Patch, LoadInfo), LoadError>) -> Vec<String> {
        match r {
            Err(LoadError::Refused(v)) => v.iter().map(ToString::to_string).collect(),
            other => panic!("expected a refusal, got {:?}", other.map(|x| x.1)),
        }
    }

    const C: &str = "#N canvas 0 0 100 100 10;\n";

    /// Lookup order ([A4] [A15]): the file's own dir first, then the declared paths LAST ADDED
    /// FIRST; a `declare` record after the box is not seen yet; an abstraction's own lookups start
    /// in ITS dir; a user file shadows a built-in class (`print`).
    #[test]
    fn s6_lookup_order() {
        let one = |v: &str| {
            format!(
                "{}#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 print;\n\
                                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
                C, v
            )
        };
        let d = absdir(
            "order",
            &[
                ("a/x.pd", &one("10")),
                ("b/x.pd", &one("20")),
                ("x.pd", &one("30")),
                (
                    "root_ab.pd",
                    &format!(
                        "{}#X declare -path a;\n#X declare -path b;\n#X obj 0 0 x;\n",
                        C
                    ),
                ),
                ("sub/root_local.pd", &format!("{}#X obj 0 0 x;\n", C)),
                ("sub/x.pd", &one("40")),
                (
                    "late.pd",
                    &format!("{}#X obj 0 0 y;\n#X declare -path a;\n#X obj 0 0 y;\n", C),
                ),
                ("a/y.pd", &one("50")),
                ("nest/n.pd", &format!("{}#X obj 0 0 m;\n", C)),
                ("nest/m.pd", &one("60")),
                ("m.pd", &one("70")),
                ("root_nest.pd", &format!("{}#X obj 0 0 nest/n;\n", C)),
                (
                    "sh/print.pd",
                    &format!("{}#X obj 0 0 inlet;\n#X obj 0 0 outlet;\n", C),
                ),
                (
                    "sh/shadow.pd",
                    &format!(
                        "{}#X obj 0 0 loadbang;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n",
                        C
                    ),
                ),
            ],
        );
        // root dir has x.pd (30): the local dir wins over both declares
        let (p, i) = load(&d, "root_ab.pd").unwrap();
        assert!(names(&p).contains(&"msg".to_string()), "{:?}", names(&p));
        assert_eq!(i.files.len(), 1);
        assert!(
            i.files[0].ends_with("/x.pd") && !i.files[0].contains("/a/"),
            "{:?}",
            i.files
        );
        // without the local file: b (declared last) before a
        std::fs::remove_file(d.join("x.pd")).unwrap();
        let (_, i) = load(&d, "root_ab.pd").unwrap();
        assert!(i.files[0].ends_with("/b/x.pd"), "{:?}", i.files);
        // the root's own dir is sub/
        let (_, i) = load(&d, "sub/root_local.pd").unwrap();
        assert!(i.files[0].ends_with("/sub/x.pd"), "{:?}", i.files);
        // the first `y` precedes the declare: not found (an unknown class, left to the lowering)
        let (_, i) = load(&d, "late.pd").unwrap();
        assert_eq!(i.instances, 1, "{:?}", i.files);
        // nest/n.pd's `m` resolves in nest/ first (60), not the root dir's m.pd (70)
        let (_, i) = load(&d, "root_nest.pd").unwrap();
        assert!(i.files[0].ends_with("/nest/n.pd") && i.files[1].ends_with("/nest/m.pd"));
        // a local print.pd shadows the built-in print: it is inlined (inlet + outlet, no print)
        let (p, i) = load(&d, "sh/shadow.pd").unwrap();
        assert_eq!(i.instances, 1);
        assert!(!names(&p).contains(&"print".to_string()), "{:?}", names(&p));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `$` substitution ([A5] [A16]): float / symbol / missing (`0`) args, `$0` from hvcc's
    /// counter (root 1001; +1 per user abstraction AND per library instance such as `f`), two
    /// instances get different `$0`; message boxes keep their run-time `\$1`.
    #[test]
    fn s6_dollar_substitution() {
        let d = absdir(
            "dollar",
            &[
                (
                    "z.pd",
                    &format!(
                        "{}#X obj 0 0 f \\$0;\n#X obj 0 0 + \\$1;\n#X obj 0 0 s \\$2-\\$0;\n\
                         #X obj 0 0 + \\$3;\n#X msg 0 0 \\$1;\n",
                        C
                    ),
                ),
                (
                    "root.pd",
                    &format!(
                        "{}#X obj 0 0 f \\$0;\n#X obj 0 0 z 7 dog;\n#X obj 0 0 z 1.50;\n\
                         #X obj 0 0 r \\$1-x;\n",
                        C
                    ),
                ),
            ],
        );
        let (p, i) = load(&d, "root.pd").unwrap();
        // root f (lib, +1) -> 1002; z#1 = 1003 (its f +1 -> 1004); z#2 = 1005
        assert_eq!(i.dollar_zeros, vec![1003, 1005]);
        assert_eq!(i.instances, 2);
        let n = names(&p);
        for want in [
            "f 1001",
            "f 1003",
            "+ 7",
            "s dog-1003",
            "+ 0",
            "f 1005",
            "+ 1.5",
            "s 0-1005",
            "r 0-x",
        ] {
            assert!(
                n.contains(&want.to_string()),
                "missing `{}` in {:?}",
                want,
                n
            );
        }
        let msgs: Vec<&Node> = p.nodes.iter().filter(|n| n.name == "msg").collect();
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().all(|m| m.body == vec!["\\$1".to_string()]));
        // the $1 / $10 textual-prefix hazard and an @hv_arg default are refused
        assert!(resolve_raw("\\$1-\\$10", &["1001".into()], HvArg::No, true).is_err());
        assert!(resolve_raw("\\$2", &["1001".into()], HvArg::Refuse, true).is_err());
        assert_eq!(
            resolve_raw("\\$0-a", &["1001".into()], HvArg::No, true).unwrap(),
            Some("1001-a".to_string())
        );
        assert_eq!(
            resolve_raw("$1", &["1001".into()], HvArg::No, true).unwrap(),
            None
        );
        // modelled `@hv_arg` defaults: the root canvas's `$N` takes the default, a sub-patch's or an undeclared one `0`
        let defs = ["1".to_string(), "0".to_string()];
        let one = |raw: &str, hv: HvArg| resolve_raw(raw, &["1001".into()], hv, true).unwrap();
        assert_eq!(one("\\$1", HvArg::Defaults(&defs)), Some("1".to_string()));
        assert_eq!(one("\\$2", HvArg::Defaults(&defs)), Some("0".to_string()));
        assert_eq!(one("\\$3", HvArg::Defaults(&defs)), Some("0".to_string()));
        assert_eq!(one("\\$1", HvArg::Defaults(&[])), Some("0".to_string()));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `$0` in the pd modes is Pd's count (src/g_canvas.c 495-506): the root 1001, then one number per
    /// user-abstraction instance, depth first in file order; a library class (`print`, `loadbang`, `f`)
    /// before or inside an instance takes none. hvcc mode keeps hvcc's counter, which adds each one's cost.
    #[test]
    fn dollar_zero_counts_as_pd_in_the_pd_modes() {
        use crate::pdparse::CompatMode::{Hvcc, Libpd, Pdlang};
        let body = "#X obj 0 0 print;\n#X obj 0 30 loadbang;\n#X obj 0 60 f \\$0;\n";
        let d = absdir(
            "dzpd",
            &[
                ("pdz_abs.pd", &format!("{}{}", C, body)),
                (
                    "root.pd",
                    &format!("{}{}#X obj 0 90 pdz_abs;\n#X obj 0 120 pdz_abs;\n", C, body),
                ),
            ],
        );
        let p = d.join("root.pd");
        let text = std::fs::read_to_string(&p).unwrap();
        for (m, zeros) in [
            (Libpd, vec![1002, 1003]),
            (Pdlang, vec![1002, 1003]),
            // root print 1002, loadbang 1003, f 1004; instance 1005 (its three 1006-1008); instance 1009
            (Hvcc, vec![1005, 1009]),
        ] {
            let (pt, i) = load_patch_file_mode(p.to_str().unwrap(), &text, m).expect("loads");
            assert_eq!(i.dollar_zeros, zeros, "{:?}", m);
            let n = names(&pt);
            for z in std::iter::once(1001).chain(zeros.iter().copied()) {
                let want = format!("f {}", z);
                assert!(n.contains(&want), "{:?}: missing `{}` in {:?}", m, want, n);
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Port order ([A19]): an instance's inlets / outlets are its `inlet` / `outlet` boxes ranked
    /// by x, not by file order; edges are re-routed through them.
    #[test]
    fn s6_port_order_by_x() {
        let d = absdir(
            "ports",
            &[
                (
                    "sub.pd",
                    &format!(
                        "{}#X obj 100 0 inlet;\n#X obj 10 0 inlet;\n#X obj 10 50 -;\n\
                         #X obj 10 90 outlet;\n#X connect 1 0 2 0;\n#X connect 0 0 2 1;\n\
                         #X connect 2 0 3 0;\n",
                        C
                    ),
                ),
                (
                    "root.pd",
                    &format!(
                        "{}#X msg 0 0 5;\n#X msg 50 0 2;\n#X obj 0 30 sub;\n#X obj 0 60 print;\n\
                         #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n",
                        C
                    ),
                ),
            ],
        );
        let (p, _) = load(&d, "root.pd").unwrap();
        let idx = |name: &str, body: &str| {
            p.nodes
                .iter()
                .find(|n| n.name == name && (body.is_empty() || n.body.join(" ") == body))
                .map(|n| n.index)
                .unwrap()
        };
        let (m5, m2, minus, pr) = (
            idx("msg", "5"),
            idx("msg", "2"),
            idx("-", ""),
            idx("print", ""),
        );
        let mut e: Vec<(NodeId, usize, NodeId, usize)> = p
            .edges
            .iter()
            .map(|e| {
                (
                    e.src_node,
                    e.src_outlet.index(),
                    e.dst_node,
                    e.dst_inlet.index(),
                )
            })
            .collect();
        e.sort();
        let mut want = vec![(m5, 0, minus, 0), (m2, 0, minus, 1), (minus, 0, pr, 0)];
        want.sort();
        assert_eq!(e, want);
        assert!(p
            .nodes
            .iter()
            .all(|n| n.name != "inlet" && n.name != "outlet"));
        assert_eq!(
            p.nesting.get(&minus).map(|x| x.0),
            Some(2),
            "instance depth = parent + 1"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The object class (`abs` or `sqrt`) of the node that feeds `print LABEL`, by its inlet 0.
    fn feeder_of(p: &Patch, label: &str) -> String {
        let pr = p
            .nodes
            .iter()
            .find(|n| {
                n.name == "print" && matches!(n.args.first(), Some(Arg::Sym(s)) if s == label)
            })
            .unwrap_or_else(|| panic!("no `print {}` in {:?}", label, p.nodes));
        let e = p
            .edges
            .iter()
            .find(|e| e.dst_node == pr.index && e.dst_inlet == InletIdx::new(0))
            .unwrap_or_else(|| panic!("`print {}` has no edge: {:?}", label, p.edges));
        p.node(e.src_node).unwrap().name.clone()
    }

    /// A canvas body with two `outlet`s at one x (100): `abs` (the first in the file) feeds the first, `sqrt` the
    /// second.
    const TIE_OUTLETS: &str = "#X obj 10 10 inlet;\n#X obj 10 50 abs;\n#X obj 60 50 sqrt;\n\
                               #X obj 100 100 outlet;\n#X obj 100 130 outlet;\n#X connect 0 0 1 0;\n\
                               #X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 4 0;\n";

    /// A canvas body with two `inlet`s at one x (10) and one `outlet`: the first in the file feeds `abs`, the second
    /// `sqrt`.
    const TIE_INLETS: &str = "#X obj 10 10 inlet;\n#X obj 10 40 inlet;\n#X obj 10 80 abs;\n\
                              #X obj 60 80 sqrt;\n#X obj 10 120 outlet;\n#X connect 0 0 2 0;\n\
                              #X connect 1 0 3 0;\n#X connect 2 0 4 0;\n#X connect 3 0 4 0;\n";

    /// The root of an equal-x outlet test: `msg 2` into box `X`, outlet 0 into `print a`, outlet 1 into `print b`.
    /// `sub` is the box: `pd` (an inlined sub-canvas holding `TIE_OUTLETS`) or an abstraction file's name.
    fn tie_outlets_root(sub: Option<&str>) -> String {
        let (open, bx, close) = match sub {
            Some(name) => (
                String::new(),
                format!("#X obj 0 30 {};\n", name),
                String::new(),
            ),
            None => (
                format!("#N canvas 0 0 450 300 sub 0;\n{}", TIE_OUTLETS),
                String::new(),
                "#X restore 0 30 pd sub;\n".to_string(),
            ),
        };
        format!(
            "{}#X msg 0 0 2;\n#X obj 0 60 print a;\n#X obj 60 60 print b;\n{}{}{}\
             #X connect 0 0 3 0;\n#X connect 3 0 1 0;\n#X connect 3 1 2 0;\n",
            C, open, bx, close
        )
    }

    /// Load `root.pd` of the files in `mode` (the driver's loader).
    fn load_in(tag: &str, files: &[(&str, &str)], mode: crate::pdparse::CompatMode) -> Patch {
        let d = absdir(tag, files);
        let p = d.join("root.pd");
        let text = std::fs::read_to_string(&p).unwrap();
        let r = load_patch_file_include(p.to_str().unwrap(), &text, mode, &[]);
        let _ = std::fs::remove_dir_all(&d);
        r.unwrap().0
    }

    /// Pd numbers equal-x `outlet`s the way `canvas_resortoutlets` does (src/g_graph.c: each pick of the largest x,
    /// the first of equal x in file order, becomes outlet 0): the one LATER in the file is the lower number. Both
    /// pd modes, a sub-patch and an abstraction.
    #[test]
    fn pd_modes_number_equal_x_outlets_by_the_later_file_position_first() {
        use crate::pdparse::CompatMode::{Libpd, Pdlang};
        for mode in [Libpd, Pdlang] {
            let sub = tie_outlets_root(None);
            let p = load_in("tie_o_sub", &[("root.pd", &sub)], mode);
            assert_eq!(feeder_of(&p, "a"), "sqrt", "{:?} sub-patch", mode);
            assert_eq!(feeder_of(&p, "b"), "abs", "{:?} sub-patch", mode);
            let abs_body = format!("{}{}", C, TIE_OUTLETS);
            let root = tie_outlets_root(Some("tieabs"));
            let p = load_in(
                "tie_o_abs",
                &[("root.pd", &root), ("tieabs.pd", &abs_body)],
                mode,
            );
            assert_eq!(feeder_of(&p, "a"), "sqrt", "{:?} abstraction", mode);
            assert_eq!(feeder_of(&p, "b"), "abs", "{:?} abstraction", mode);
        }
    }

    /// The same for equal-x `inlet`s: the one later in the file is inlet 0. `msg 1` goes into box inlet 0, `msg 2`
    /// into inlet 1; the `inlet` that is inlet 0 feeds `sqrt` in the pd modes.
    #[test]
    fn pd_modes_number_equal_x_inlets_by_the_later_file_position_first() {
        use crate::pdparse::CompatMode::{Libpd, Pdlang};
        let tail = "#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 3 0 2 0;\n";
        let sub = format!(
            "{}#X msg 0 0 1;\n#X msg 40 0 2;\n#X obj 0 90 print a;\n#N canvas 0 0 450 300 sub 0;\n{}\
             #X restore 0 30 pd sub;\n{}",
            C, TIE_INLETS, tail
        );
        let root = format!(
            "{}#X msg 0 0 1;\n#X msg 40 0 2;\n#X obj 0 90 print a;\n#X obj 0 30 tieabs;\n{}",
            C, tail
        );
        let abs_body = format!("{}{}", C, TIE_INLETS);
        for mode in [Libpd, Pdlang] {
            for (what, p) in [
                (
                    "sub-patch",
                    load_in("tie_i_sub", &[("root.pd", &sub)], mode),
                ),
                (
                    "abstraction",
                    load_in(
                        "tie_i_abs",
                        &[("root.pd", &root), ("tieabs.pd", &abs_body)],
                        mode,
                    ),
                ),
            ] {
                let msg = |v: &str| {
                    p.nodes
                        .iter()
                        .find(|n| n.name == "msg" && n.body.join(" ") == v)
                        .unwrap()
                        .index
                };
                let feeds = |from: usize| -> String {
                    let e = p
                        .edges
                        .iter()
                        .find(|e| e.src_node == NodeId::from_untyped(from))
                        .unwrap();
                    p.node(e.dst_node).unwrap().name.clone()
                };
                assert_eq!(feeds(msg("1").untyped()), "sqrt", "{:?} {}", mode, what);
                assert_eq!(feeds(msg("2").untyped()), "abs", "{:?} {}", mode, what);
            }
        }
    }

    /// hvcc mode keeps hvcc's order: a stable sort by x, equal x in file order.
    #[test]
    fn hvcc_mode_keeps_equal_x_lets_in_file_order() {
        use crate::pdparse::CompatMode::Hvcc;
        let sub = tie_outlets_root(None);
        let p = load_in("tie_h_sub", &[("root.pd", &sub)], Hvcc);
        assert_eq!(feeder_of(&p, "a"), "abs");
        assert_eq!(feeder_of(&p, "b"), "sqrt");
        let abs_body = format!("{}{}", C, TIE_OUTLETS);
        let root = tie_outlets_root(Some("tieabs"));
        let p = load_in(
            "tie_h_abs",
            &[("root.pd", &root), ("tieabs.pd", &abs_body)],
            Hvcc,
        );
        assert_eq!(feeder_of(&p, "a"), "abs");
        assert_eq!(feeder_of(&p, "b"), "sqrt");
        let tail = "#X connect 0 0 3 0;\n#X connect 1 0 3 1;\n#X connect 3 0 2 0;\n";
        let sub = format!(
            "{}#X msg 0 0 1;\n#X msg 40 0 2;\n#X obj 0 90 print a;\n#N canvas 0 0 450 300 sub 0;\n{}\
             #X restore 0 30 pd sub;\n{}",
            C, TIE_INLETS, tail
        );
        let p = load_in("tie_h_in", &[("root.pd", &sub)], Hvcc);
        let m1 = p
            .nodes
            .iter()
            .find(|n| n.name == "msg" && n.body.join(" ") == "1")
            .unwrap()
            .index;
        let e = p.edges.iter().find(|e| e.src_node == m1).unwrap();
        assert_eq!(p.node(e.dst_node).unwrap().name, "abs");
    }

    /// Recursion: a file already on the call stack is refused, positioned in the abstraction —
    /// also a wrapper `print.pd` that uses `print`: the pinned hvcc's guard ([A20]) never fires
    /// and it fails at Python's recursion limit (recursion_check.py).
    #[test]
    fn s6_recursion() {
        let d = absdir(
            "rec",
            &[
                (
                    "loop.pd",
                    &format!("{}#X obj 0 0 inlet;\n#X obj 0 0 loop;\n", C),
                ),
                ("root.pd", &format!("{}#X obj 0 0 loop;\n", C)),
                (
                    "print.pd",
                    &format!(
                        "{}#X obj 0 0 inlet;\n#X obj 0 0 print wrapped;\n#X connect 0 0 1 0;\n",
                        C
                    ),
                ),
                (
                    "wrap.pd",
                    &format!(
                        "{}#X obj 0 0 loadbang;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n",
                        C
                    ),
                ),
            ],
        );
        let e = refused(load(&d, "root.pd"));
        assert_eq!(e.len(), 1, "{:?}", e);
        assert!(
            e[0].contains("loop.pd:3:1: error: object class `loop` is the abstraction"),
            "{}",
            e[0]
        );
        // a wrapper of a built-in is ALSO recursion in the pinned hvcc (recursion_check.py)
        let e = refused(load(&d, "wrap.pd"));
        assert!(
            e[0].contains("print.pd:3:1: error: object class `print` is the abstraction"),
            "{}",
            e[0]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The guard narrowed to what still cannot load: an abstraction the control flattening cannot
    /// inline (a signal object) is refused at its box; a user file named like a name an hvcc
    /// library abstraction looks up (`inlet.pd` beside a `f`) is refused; DOLLAR_HELD args stay
    /// raw; a patch with neither abstractions nor `$` is EXACTLY `parse_patch_file`.
    #[test]
    fn s6_guard_narrowed() {
        let d = absdir(
            "guard",
            &[
                (
                    "sig.pd",
                    &format!("{}#X obj 0 0 osc~ 440;\n#X obj 0 0 outlet~;\n", C),
                ),
                (
                    "root.pd",
                    &format!("{}#X obj 0 0 loadbang;\n#X obj 7 9 sig;\n", C),
                ),
                // S5 inlines a SIGNAL abstraction (root.pd above); a GOP one
                // (`#X coords`, display-only for hvcc, fm1 [G1]) and an ARRAY one are inlined too.
                (
                    "gop.pd",
                    &format!(
                        "{}#X obj 0 0 osc~ 440;\n#X coords 0 1 99 -1 200 140 1;\n",
                        C
                    ),
                ),
                (
                    "rootgop.pd",
                    &format!("{}#X obj 0 0 loadbang;\n#X obj 7 9 gop;\n", C),
                ),
                (
                    "arr.pd",
                    &format!("{}#X obj 0 0 osc~ 440;\n#X array a 4 float 0;\n", C),
                ),
                (
                    "rootarr.pd",
                    &format!("{}#X obj 0 0 loadbang;\n#X obj 7 9 arr;\n", C),
                ),
                ("lib/inlet.pd", C),
                ("lib/root.pd", &format!("{}#X obj 0 0 f 3;\n", C)),
                (
                    "held.pd",
                    &format!(
                        "{}#X obj 0 0 print \\$0-x;\n#X obj 0 0 vd~ \\$1-a;\n#X obj 0 0 delwrite~ \\$0-d 10;\n\
                         #X obj 0 0 delread~ \\$0-\\$1 5;\n#N canvas 0 0 100 100 sub 0;\n#X obj 0 0 vd~ \\$0-d;\n\
                         #X restore 0 0 pd sub;\n",
                        C
                    ),
                ),
                (
                    "dlab.pd",
                    &format!(
                        "{}#X obj 0 0 inlet~;\n#X obj 0 0 delwrite~ \\$0-d 10;\n#X obj 0 0 delread~ \\$0-d 5;\n\
                         #X obj 0 0 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n",
                        C
                    ),
                ),
                (
                    "twodl.pd",
                    &format!(
                        "{}#X obj 0 0 osc~ 440;\n#X obj 0 0 dlab;\n#X obj 0 0 dlab;\n#X obj 0 0 delwrite~ \\$0-d 10;\n\
                         #X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n",
                        C
                    ),
                ),
                (
                    "plain.pd",
                    &format!(
                        "{}#X obj 0 0 loadbang;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n",
                        C
                    ),
                ),
            ],
        );
        // The signal abstraction is inlined; its outlet~ is a kept let.
        let (p, info) = load(&d, "root.pd").expect("S5 inlines a signal abstraction");
        assert_eq!(info.instances, 1);
        assert!(p.nodes.iter().any(|n| n.name == pdparse::SIG_LET_OUT));
        // The GOP abstraction is inlined, `#X coords` dropped (same patch as without it).
        let (p, info) = load(&d, "rootgop.pd").expect("a GOP abstraction is inlined");
        assert_eq!((info.instances, info.dropped_coords), (1, 1));
        assert!(
            names(&p).contains(&"osc~ 440".to_string()),
            "{:?}",
            names(&p)
        );
        // An ARRAY abstraction is inlined too (hvcc_quotes101.txt BE03: a public
        // `table` with no ordinal); its table is declared file-wide.
        let (p, info) = load(&d, "rootarr.pd").expect("an array abstraction is inlined");
        assert_eq!(info.instances, 1);
        assert!(p.arrays.iter().any(|a| a.name == "a"), "{:?}", p.arrays);
        let e = refused(load(&d, "lib/root.pd"));
        assert!(
            e[0].contains("hvcc's library abstraction `f` looks up `inlet`"),
            "{}",
            e[0]
        );
        // the print label resolves (root $0 = 1001), and so does a delay-line name's `$0`, at the root and in a
        // sub-patch (it inherits the root's $0); a delay-line name with `$1` (alone or beside `$0`) stays raw
        let (p, i) = load(&d, "held.pd").unwrap();
        assert_eq!(i.resolved_atoms, 3);
        for want in [
            "print 1001-x",
            "vd~ \\$1-a",
            "delwrite~ 1001-d 10",
            "delread~ \\$0-\\$1 5",
            "vd~ 1001-d",
        ] {
            assert!(
                names(&p).contains(&want.to_string()),
                "{}: {:?}",
                want,
                names(&p)
            );
        }
        // two instances of an abstraction using `\$0-d` keep two lines, apart from the root's own `\$0-d`
        let (p, _) = load(&d, "twodl.pd").unwrap();
        let mut writes: Vec<String> = names(&p)
            .into_iter()
            .filter(|n| n.starts_with("delwrite~"))
            .collect();
        writes.sort();
        writes.dedup();
        assert_eq!(writes.len(), 3, "{:?}", names(&p));
        assert!(
            writes.contains(&"delwrite~ 1001-d 10".to_string())
                && writes.iter().all(|w| !w.contains('$')),
            "{:?}",
            writes
        );
        {
            let f = "plain.pd";
            let path = d.join(f);
            let t = std::fs::read_to_string(&path).unwrap();
            let a = load_patch_file(path.to_str().unwrap(), &t).unwrap();
            let b = parse_patch_file(path.to_str().unwrap(), &t).unwrap();
            assert_eq!(a, b, "{}", f);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Quotes fm1 [G1] [C1] [D1]-[D3]: `#X coords` in any canvas of an
    /// inlined abstraction FILE is dropped (the patch equals the one without it); the ROOT file's
    /// own GOP sub-canvas keeps its historical path; a `$N` class resolves to the creation arg (a
    /// number = a bare-number box, a symbol = that class); a `pd` sub-canvas inside an abstraction
    /// shares its instance's `$0`.
    #[test]
    fn fm1_gop_dollar_class_subcanvas() {
        let gop = "#X coords 0 -1 1 1 115 80 1 0 0;\n";
        let body = "#X obj 0 0 inlet;\n#X obj 0 30 + 1;\n#X obj 0 60 outlet;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let sub = "#N canvas 0 0 50 50 inner 0;\n#X obj 0 0 inlet;\n#X obj 0 30 s \\$0-x;\n\
                   #X connect 0 0 1 0;\n";
        let d = absdir(
            "fm1c65",
            &[
                ("a.pd", &format!("{}{}{}", C, body, gop)),
                ("b.pd", &format!("{}{}", C, body)),
                (
                    "c.pd",
                    &format!("{}#X obj 0 0 inlet;\n{}{}#X restore 0 40 pd inner;\n{}#X connect 0 0 1 0;\n", C, sub, gop, gop),
                ),
                (
                    "d.pd",
                    &format!("{}#X obj 0 0 inlet;\n{}#X restore 0 40 pd inner;\n#X connect 0 0 1 0;\n", C, sub),
                ),
                (
                    "k.pd",
                    &format!("{}#X obj 0 0 inlet;\n#X obj 0 30 \\$1;\n#X obj 0 60 \\$2 x;\n#X connect 0 0 1 0;\n", C),
                ),
                ("ra.pd", &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 a;\n#X obj 0 60 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", C)),
                ("rb.pd", &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 b;\n#X obj 0 60 print;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n", C)),
                ("rc.pd", &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 c;\n#X obj 0 60 c;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n", C)),
                ("rd.pd", &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 d;\n#X obj 0 60 d;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n", C)),
                ("rk.pd", &format!("{}#X obj 0 0 loadbang;\n#X obj 0 30 k 0.5 print;\n#X connect 0 0 1 0;\n", C)),
                (
                    "rootgop.pd",
                    &format!("{}#X obj 0 0 loadbang;\n#N canvas 0 0 50 50 g 0;\n#X obj 0 0 inlet;\n{}#X restore 0 30 pd g;\n#X connect 0 0 1 0;\n", C, gop),
                ),
            ],
        );
        // (a) GOP in the abstraction's own canvas: dropped, the same patch as without it.
        let (pa, ia) = load(&d, "ra.pd").expect("GOP abstraction inlines");
        let (pb, ib) = load(&d, "rb.pd").expect("plain abstraction inlines");
        assert_eq!((ia.dropped_coords, ib.dropped_coords), (1, 0));
        assert_eq!(names(&pa), names(&pb));
        assert_eq!(pa.edges, pb.edges);
        // (a') GOP in a sub-canvas of the abstraction AND its own canvas: both dropped; twice.
        let (pc, ic) = load(&d, "rc.pd").expect("GOP sub-canvas in an abstraction inlines");
        let (pd_, id) = load(&d, "rd.pd").expect("sub-canvas in an abstraction inlines");
        assert_eq!((ic.dropped_coords, id.dropped_coords), (4, 0));
        assert_eq!(names(&pc), names(&pd_));
        // (c) each instance's sub-canvas takes ITS instance's $0 ([C1] [C4]): root 1001, the
        // `loadbang` library instance 1002 (HVCC_LIB_COST), then 1003 and 1004.
        assert_eq!(id.dollar_zeros, vec![1003, 1004]);
        let n = names(&pd_);
        assert!(
            n.contains(&"s 1003-x".to_string()) && n.contains(&"s 1004-x".to_string()),
            "{:?}",
            n
        );
        // (b) `$1` = 0.5 is a bare-number box `0.5`; `$2` = print makes `print x` ([D1] [D3]).
        let (pk, _) = load(&d, "rk.pd").expect("$N class resolves");
        let n = names(&pk);
        assert!(
            n.contains(&"0.5".to_string()) && n.contains(&"print x".to_string()),
            "{:?}",
            n
        );
        // The ROOT file's GOP sub-canvas: untouched (EXACTLY parse_patch_file).
        let p = d.join("rootgop.pd");
        let t = std::fs::read_to_string(&p).unwrap();
        let a = load_patch_file_info(p.to_str().unwrap(), &t).unwrap();
        assert_eq!(a.1.dropped_coords, 0);
        assert_eq!(a.0, parse_patch_file(p.to_str().unwrap(), &t).unwrap());
        let _ = std::fs::remove_dir_all(&d);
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
        // Pd's reading: a no-method selector is a warning, a canvas command an error; hvcc's: both errors.
        let bogus = "#N canvas 0 0 1 1 10;\n#X bogus 1;\n";
        assert!(codes(&tree(bogus)).contains(&"unknown-record"));
        assert!(tree(bogus).check().is_ok());
        assert!(PdFile::parse_hvcc("t.pd", bogus).check().is_err());
        assert!(tree("#N canvas 0 0 1 1 10;\n#X vis 1;\n").check().is_err());
        assert!(codes(&tree("")).contains(&"no-canvas"));
    }

    /// S3: the binary's entry point `parse_patch_file` == `parse_patch` on an accept
    /// case (a flattened control sub-patch) and on reject cases (same record number AND the
    /// same `Display` text `main.rs` prints after `PARSE FAILED: `). No D2 construct in them, so this
    /// holds under either profile; a `#X declare` file too (both number by hvcc's reading).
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
        assert_eq!(parse_patch_file("d.pd", d1), pdparse::parse_patch(d1));
    }

    /// The control flattening, the `@hv_obj` collapse and D3 (signal sub-patch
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
        // Pd's reading: `#X bogus` is a warning at its record; hvcc's: an error there.
        assert!(f.check().is_ok());
        let w: Vec<String> = f.diags.iter().map(|d| d.render("t.pd")).collect();
        assert!(
            w.iter()
                .any(|l| l.starts_with("t.pd:3:3: warning: `#X bogus` is ignored")),
            "{:?}",
            w
        );
        let e = PdFile::parse_hvcc("t.pd", pd).check().unwrap_err();
        assert_eq!(e.len(), 1);
        assert!(
            e[0].starts_with("t.pd:3:3: error: don't know how to parse `#X bogus`"),
            "{}",
            e[0]
        );
    }

    // ------------------------------------------------------------------------------------------
    // The PORTABLE corpus driver. Run in the container, from ANY worktree root:
    //   cargo test -p pdlang-front --lib -- --ignored pdtree_corpus --nocapture
    // It needs no manifest: hvcc `tests/pd/**` + `pd2hv/libs/**` under PDLANG_HVCC_SRC (required;
    // ci/container.sh always sets it), the 3 corpora resolved against the worktree root, and the
    // `@anchors` patches extracted from the working-tree `const TEST_*_PD` strings exactly as
    // `harness/sweep.py` extract_anchors does. PDTREE_REPORT=<file> writes the full report.
    // ------------------------------------------------------------------------------------------

    /// `path` with a leading `$NAME/` or `${NAME}/` (NAME `[A-Z_][A-Z0-9_]*`) taken from the environment, as
    /// sweep.py `parse_corpus` does; an unset or empty NAME panics naming it and the corpus file.
    fn expand_env_prefix(path: &str, corpus: &str) -> String {
        let Some(rest) = path.strip_prefix('$') else {
            return path.to_string();
        };
        let (name, tail) = match rest.strip_prefix('{') {
            Some(r) => match r.split_once('}') {
                Some((n, t)) => (n, t),
                None => return path.to_string(),
            },
            None => match rest.find('/') {
                Some(ix) => (&rest[..ix], &rest[ix..]),
                None => return path.to_string(),
            },
        };
        let valid = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase() || c == '_')
            && name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if !valid || !tail.starts_with('/') {
            return path.to_string();
        }
        match std::env::var(name) {
            Ok(v) if !v.is_empty() => format!("{}{}", v.trim_end_matches('/'), tail),
            _ => panic!("{corpus}: ${name} is not set (the path `{path}` names it)"),
        }
    }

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

    /// The patch paths of hvcc mode's expected refusals: the compliance suite's `refused` rows
    /// (`tests/cases/hvrefused.mk`, a row `<patch>-hvcc:` per patch), each `tests/patches/hvrefused/<patch>.pd`.
    fn refused_row_paths(root: &std::path::Path) -> Vec<String> {
        let rows =
            std::fs::read_to_string(root.join("tests/cases/hvrefused.mk")).expect("hvrefused rows");
        rows.lines()
            .filter_map(|l| l.strip_suffix("-hvcc:"))
            .map(|p| {
                root.join(format!("tests/patches/hvrefused/{}.pd", p))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    /// The patch paths of one corpus file (sweep.py `parse_corpus`: `#` comments, `expect=`,
    /// `@geom`, `as NAME`, `=>` variants, a leading `$NAME/` from the environment; `@anchors` -> the anchor patches).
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
                let p = expand_env_prefix(&p, corpus);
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
        // `==` except that a NaN arg equals a NaN arg with the same bits (the `nan` creation-arg rows).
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
        match p.node(NodeId::from_untyped(i)) {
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
                    node_desc(p, e.src_node.untyped()),
                    e.src_outlet.index(),
                    node_desc(p, e.dst_node.untyped()),
                    e.dst_inlet.index(),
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
            *texts
                .entry(node_desc(a, a.nodes[n].index.untyped()))
                .or_default() -= 1;
        }
        for n in 0..h.nodes.len() {
            *texts
                .entry(node_desc(h, h.nodes[n].index.untyped()))
                .or_default() += 1;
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

    /// The binary's front end fills `Patch::arrays` from the tree — the
    /// name `$`-resolved (root `$0` = 1001, [A16]), an escaped space kept (`b @hv_table`), `#A`
    /// rows appended in record order (a row with a non-number skipped, [P5]); `to_patch` and
    /// `pdparse::parse_patch` leave it empty.
    #[test]
    fn array_records_reach_the_patch() {
        let text = "#N canvas 0 0 100 100 10;\n#N canvas 0 22 450 278 (subpatch) 0;\n\
            #X array \\$0-a 3 float 3;\n#A 0 1 2;\n#A 5 3;\n#A 0 4 nope;\n#X restore 10 10 graph;\n\
            #N canvas 0 22 450 278 (subpatch) 0;\n#X array b\\ @hv_table 1 float 2;\n\
            #X restore 10 10 graph;\n";
        let p = load_patch_file("t.pd", text).expect("loads");
        let got: Vec<(String, String, Vec<String>)> = p
            .arrays
            .iter()
            .map(|a| (a.name.clone(), a.size.clone(), a.values.clone()))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    "1001-a".into(),
                    "3".into(),
                    vec!["1".into(), "2".into(), "3".into()]
                ),
                ("b @hv_table".into(), "1".into(), vec![]),
            ]
        );
        assert_eq!(p.arrays[0].at, "t.pd:3:1");
        assert!(tree(text).to_patch(Compat::Hvcc).unwrap().arrays.is_empty());
        assert!(pdparse::parse_patch(text).unwrap().arrays.is_empty());
    }

    /// D3N ("D3 narrowed"): the files (path suffixes) `Compat::Hvcc` flattens that D3 reads FLAT,
    /// because their `~` boxes are all in the root canvas and every sub-canvas is control-only. Measured by the driver on
    /// hvcc's `tests/pd` (293), `libs/` (142) and the three corpora: one file. `test-02-fire.pd` is refused by the lowering
    /// both before and after (`moses`: value computation), so it cannot be run against hvcc (docs/DESIGN-parser.md §2.18).
    /// The three `polycount` probes (libs/pd/poly.pd's control-only `pd count` beside a root `sig~`) are swept
    /// against hvcc as rows of `harness/corpus.txt`. hvcc's `libs/pd/metro.pd` is one only in Pd's reading, which
    /// this census takes: its `pd @hv_obj __switchcase` / `__delay` canvases hold boxes, so Pd's reading makes them
    /// sub-patches. No build reads it so (hvcc mode reads hvcc's libraries in hvcc's reading, where they are IR
    /// boxes; the pd modes build `metro` as Pd's class), so there is nothing to sweep against hvcc.
    const D3N_CARRIERS: &[&str] = &[
        "harness/testdata/polycount/probes/pc223e_n8_sig.pd",
        "harness/testdata/polycount/probes/pc223f_twice_sig.pd",
        "harness/testdata/polycount/probes/pc223g_n8_both.pd",
        "hvcc/interpreters/pd2hv/libs/pd/metro.pd",
        "tests/pd/speed/test-02-fire.pd",
    ];

    /// Are all the `~` object boxes of `f` in its ROOT canvas (and at least one is there)?
    fn tilde_only_in_root(f: &PdFile) -> bool {
        let tilde = |c: &Canvas| {
            c.items
                .iter()
                .any(|i| PdFile::item_class(i).is_some_and(|k| k.ends_with('~')))
        };
        f.canvases.first().is_some_and(tilde) && f.canvases.iter().skip(1).all(|c| !tilde(c))
    }

    /// Does `f` hold an `#X obj` creation argument that Rust's parse reads as a number and Pd's rule as a symbol
    /// (`inf`, `nan`, `+5`)? The tree's Pd reading types it `Arg::Sym`, pdparse (hvcc's reading) `Arg::Num`.
    fn atyp_carrier(f: &PdFile) -> bool {
        (0..f.records.len()).any(|i| {
            let toks: Vec<&str> = f.raw(i).split_whitespace().collect();
            toks.len() > 5
                && toks[0] == "#X"
                && toks[1] == "obj"
                && toks[5..].iter().any(|t| {
                    let t = t.trim_end_matches(';');
                    t.parse::<f64>().is_ok() && pdlex::pd_float_text(t).is_none()
                })
        })
    }

    /// Does `f` hold a sub-canvas that stops pdparse's flattening but not the flattening
    /// under Compat::Hvcc -- `#X coords` or an `#X array` (with its `#A` rows) in a depth > 1 canvas, or a canvas closed
    /// by `#X restore x y graph` (hvcc_quotes101.txt BE01-BE05)?
    fn g101_carrier(f: &PdFile) -> bool {
        f.canvases
            .iter()
            .skip(1)
            .any(|c| c.coords.is_some() || !c.arrays.is_empty() || c.kind == CanvasKind::Graph)
    }

    /// The corpus files (path suffixes) the G101 rule (sub-canvas arrays, coords and graphs flattened) changes (G101 carriers in `corpus.txt` /
    /// hvcc mode's expected refusals, `tests/cases/hvrefused.mk`). Each was run through the
    /// sweep against hvcc (or explained) in crates/pdlang-front/testdata/sublets/ before it was pinned here.
    /// e73b and r50_03 keep their refusal text on master and the tip (logs/g101scan_r1.txt); s101_c2 is the G101 probe row.
    const G101_CORPUS_CARRIERS: &[&str] = &[
        "tests/patches/hvrefused/e73b_queue_set_other_table.pd",
        "tests/patches/hvrefused/r50_03_array_value_inf.pd",
        "tests/patches/hvrefused/s101_c2.pd",
    ];

    #[test]
    #[ignore]
    fn pdtree_corpus() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .canonicalize()
            .expect("worktree root");
        let hvcc = std::path::PathBuf::from(std::env::var("PDLANG_HVCC_SRC").expect(
            "PDLANG_HVCC_SRC is not set: the pdtree corpus driver reads the hvcc checkout there",
        ));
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
        for (stem, rel) in [
            ("lower", "crates/pdlang-codegen/src/lower.rs"),
            ("pdparse", "crates/pdlang-front/src/pdparse.rs"),
        ] {
            let s = std::fs::read_to_string(root.join(rel)).expect("anchor source");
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
        // The corpus file, and hvcc mode's expected refusals (the suite's `refused` rows) as a second set.
        let mut corpora: Vec<(&str, Vec<String>, bool)> = ["corpus"]
            .into_iter()
            .map(|c| {
                let (paths, has_anchors) = corpus_paths(&root, &format!("harness/{}.txt", c));
                (c, paths, has_anchors)
            })
            .collect();
        corpora.push(("corpus-hvrefused", refused_row_paths(&root), false));
        for (c, paths, has_anchors) in corpora {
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
        // S4: Compat::Hvcc vs Compat::Pdparse per file
        let mut hv_differ: Vec<String> = Vec::new();
        let mut hv_labels: Vec<String> = Vec::new();
        let mut hv_reject_change: Vec<String> = Vec::new();
        let mut conns: Vec<String> = Vec::new();
        let mut d12_labels: Vec<String> = Vec::new();
        // Files Compat::Pdparse parses flat that Compat::Hvcc flattens.
        let mut s5_labels: Vec<String> = Vec::new();
        // D3N (D3 narrowed): the part of `s5_labels` whose `~` boxes are all in the ROOT canvas (a control-only
        // sub-patch, flattened by the historical rule).
        let mut d3n_labels: Vec<String> = Vec::new();
        // Files Compat::Pdparse parses flat that Compat::Hvcc flattens because `#X coords`, an
        // array or a `graph` canvas does not stop the flattening ([`g101_carrier`]).
        let mut g101_labels: Vec<String> = Vec::new();
        // Files whose creation arguments the Pd reading types otherwise than pdparse ([`atyp_carrier`]).
        let mut atyp_labels: Vec<String> = Vec::new();
        // load_patch_file per file
        let mut s6_loaded: Vec<String> = Vec::new();
        let mut s6_resolved_only: Vec<String> = Vec::new();
        let mut s6_refused: Vec<String> = Vec::new();
        // the refused files whose first diagnostic is an hvcc IR box ([`hv_ir_box`]), by label and sets
        let mut s6_hvir: Vec<String> = Vec::new();
        let mut s6_mismatch: Vec<String> = Vec::new();
        let mut s6_same = 0usize;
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
                *diag_count
                    .entry(d.id.unwrap_or_default().to_string())
                    .or_default() += 1;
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
                    if atyp_carrier(&f) {
                        atyp_labels.push(label.clone());
                    }
                    if let (Ok(pa), Ok(ph)) = (&a, &h) {
                        if f.canvases.len() > 1
                            && pa.nesting.is_empty()
                            && !ph.nesting.is_empty()
                            && g101_carrier(&f)
                        {
                            // Kept apart from S5 / D3N (their pinned predictions stay as they were).
                            g101_labels.push(label.clone());
                        } else if f.canvases.len() > 1
                            && pa.nesting.is_empty()
                            && !ph.nesting.is_empty()
                        {
                            s5_labels.push(label.clone());
                            if tilde_only_in_root(&f) {
                                d3n_labels.push(label.clone());
                            }
                        }
                    }
                    // Compat::Hvcc keeps an `expr` box's raw atoms in `body` (hvcc's C text);
                    // Compat::Pdparse, like pdparse, does not. That alone is not a carrier difference.
                    let h_cmp = h.clone().map(|mut p| {
                        for n in p
                            .nodes
                            .iter_mut()
                            .filter(|n| n.name == "expr" || n.name == "expr~")
                        {
                            n.body.clear();
                        }
                        p
                    });
                    if !bits_eq(&h_cmp, &a) {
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
            match std::panic::catch_unwind(|| {
                (
                    load_patch_file_info(label, &text),
                    parse_patch_file(label, &text),
                )
            }) {
                Err(_) => {
                    panics += 1;
                    rep.push(format!("PANIC (load_patch_file) {}", label));
                }
                Ok((Ok((p, info)), base)) => {
                    let what = format!(
                        "{} [{}]: instances={} files={:?} resolved_atoms={} $0={:?}",
                        label,
                        set,
                        info.instances,
                        info.files
                            .iter()
                            .map(|f| f.rsplit('/').next().unwrap_or(f).to_string())
                            .collect::<Vec<_>>(),
                        info.resolved_atoms,
                        info.dollar_zeros
                    );
                    if info.instances > 0 {
                        s6_loaded.push(what);
                    } else if info.resolved_atoms > 0 {
                        s6_resolved_only.push(what);
                    } else if bits_eq(&Ok(p), &base) {
                        s6_same += 1;
                    } else {
                        s6_mismatch.push(format!("{} [{}]", label, set));
                    }
                }
                Ok((Err(LoadError::Parse(e)), base)) => {
                    if base.as_ref().err() == Some(&e) {
                        s6_same += 1;
                    } else {
                        s6_mismatch.push(format!("{} [{}] (parse error differs)", label, set));
                    }
                }
                Ok((Err(LoadError::Refused(v)), _)) => {
                    if v.first()
                        .is_some_and(|x| x.to_string().contains(HV_IR_OBJECT_REFUSAL))
                    {
                        s6_hvir.push(format!("{} [{}]", label, set));
                    }
                    s6_refused.push(format!(
                        "{} [{}]: {}",
                        label,
                        set,
                        v.first()
                            .map(|x| {
                                let s = x.to_string();
                                s.rsplit('/').next().unwrap_or(&s).to_string()
                            })
                            .unwrap_or_default()
                    ));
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
                    // Counted only: both profiles number `#X declare` / `#X f` by the box-index rule (no node).
                    if d1_rec {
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
        s.push("# pdtree corpus driver (S2 + S4) -- to_patch(Compat::Pdparse) vs parse_patch; Compat::Hvcc vs Compat::Pdparse".into());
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
            "carriers: `#X declare` / `#X f` (no node in either profile)={} (in corpora {})  D2 (escaped space)={} (in corpora {})  \
             D3 (multi-canvas parsed flat)={} (in corpora {})",
            d1.len(), in_corpora(&d1), d2.len(), in_corpora(&d2), d3.len(), in_corpora(&d3)
        ));
        s.push(format!(
            "unreproduced-corner carriers: `\\\\;` (even backslash run before `;`) = {}",
            bs_semi.len()
        ));
        d12_labels.sort();
        d12_labels.dedup();
        // Compat::Hvcc differs on the D2 carriers, the S5 carriers, the G101 carriers and the atom-typing carriers.
        let mut expect_hv: Vec<String> = d12_labels
            .iter()
            .chain(s5_labels.iter())
            .chain(g101_labels.iter())
            .chain(atyp_labels.iter())
            .cloned()
            .collect();
        expect_hv.sort();
        expect_hv.dedup();
        s.push(format!(
            "S4 Compat::Hvcc vs Compat::Pdparse: different={} (in corpora {}); = the D2 carriers ({}) + \
             the S5 carriers ({}, of which D3N = `~` boxes only in the root: {}; in corpora {}): {}; accept/reject changed={}",
            hv_differ.len(),
            in_corpora(&hv_differ),
            d12_labels.len(),
            s5_labels.len(),
            d3n_labels.len(),
            in_corpora(&s5_labels),
            hv_labels == expect_hv,
            hv_reject_change.len()
        ));
        s.push(format!(
            "G101 (`#X coords` / array / `graph` canvas do not stop the Compat::Hvcc flattening) carriers={} \
             (in corpora {}); S4 different = D2 + S5 + G101: {}",
            g101_labels.len(),
            g101_labels
                .iter()
                .filter(|l| sets[*l].iter().any(|s| s.starts_with("corpus")))
                .count(),
            hv_labels == expect_hv
        ));
        s.push(format!(
            "S6 load_patch_file: loads >= 1 user abstraction={} (in corpora {}); resolves `$` only={} \
             (in corpora {}); refused by the loader={} (in corpora {}); every other file == \
             parse_patch_file: {} (mismatch {})",
            s6_loaded.len(),
            in_corpora(&s6_loaded),
            s6_resolved_only.len(),
            in_corpora(&s6_resolved_only),
            s6_refused.len(),
            in_corpora(&s6_refused),
            s6_same,
            s6_mismatch.len()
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
        s.push("## `#X declare` / `#X f` carriers".into());
        s.extend(d1.iter().cloned());
        s.push("## D2".into());
        s.extend(d2.iter().cloned());
        s.push("## D3".into());
        s.extend(d3.iter().cloned());
        s.push("## S4: Compat::Hvcc != Compat::Pdparse (per file: how)".into());
        s.extend(hv_differ.iter().cloned());
        s.push("## S4: accept / reject changed by Compat::Hvcc".into());
        s.extend(hv_reject_change.iter().cloned());
        s.push("## S5: Compat::Pdparse flat (D3), Compat::Hvcc flattened".into());
        s.extend(
            s5_labels
                .iter()
                .map(|l| format!("{} [{}]", l, sets[l].join(","))),
        );
        s.push(
            "## D3N: Compat::Pdparse flat (D3), Compat::Hvcc flattened, `~` boxes only in the root"
                .into(),
        );
        s.extend(
            d3n_labels
                .iter()
                .map(|l| format!("{} [{}]", l, sets[l].join(","))),
        );
        s.push("## G101: Compat::Pdparse flat (D3), Compat::Hvcc flattened, `#X coords` / array / `graph` canvas".into());
        s.extend(
            g101_labels
                .iter()
                .map(|l| format!("{} [{}]", l, sets[l].join(","))),
        );
        s.push("## S6: loads user abstractions".into());
        s.extend(s6_loaded.iter().cloned());
        s.push("## S6: resolves `$` only (no abstraction)".into());
        s.extend(s6_resolved_only.iter().cloned());
        s.push("## S6: refused by the loader (first diagnostic)".into());
        s.extend(s6_refused.iter().cloned());
        s.push("## S6: load_patch_file != parse_patch_file without loading anything".into());
        s.extend(s6_mismatch.iter().cloned());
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
        for l in s.iter().take(12) {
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
            hv_labels, expect_hv,
            "Compat::Hvcc must differ from Compat::Pdparse on exactly the D2 + S5 + G101 + atom-typing carriers"
        );
        // The corpus files the G101 rule changes are exactly the pinned ones (each swept against hvcc).
        let mut g101_got: Vec<&str> = g101_labels
            .iter()
            .filter(|l| sets[*l].iter().any(|s| s.starts_with("corpus")))
            .map(|l| {
                G101_CORPUS_CARRIERS
                    .iter()
                    .find(|c| l.ends_with(**c))
                    .copied()
                    .unwrap_or(l.as_str())
            })
            .collect();
        g101_got.sort_unstable();
        g101_got.dedup();
        assert_eq!(
            g101_got, G101_CORPUS_CARRIERS,
            "the corpus files the G101 rule changes moved; sweep the new file against hvcc, then pin it"
        );
        assert_eq!(
            in_corpora(&s5_labels),
            0,
            "S5 must not change any corpus file (the prediction): {:?}",
            s5_labels
        );
        // D3N: the carriers of the narrowed D3 are exactly the pinned ones. A file that joins them must be
        // run through the sweep against hvcc (or explained) before it is added to D3N_CARRIERS.
        let mut d3n_got: Vec<&str> = d3n_labels
            .iter()
            .map(|l| {
                D3N_CARRIERS
                    .iter()
                    .find(|c| l.ends_with(**c))
                    .copied()
                    .unwrap_or(l.as_str())
            })
            .collect();
        d3n_got.sort_unstable();
        assert_eq!(
            d3n_got, D3N_CARRIERS,
            "the D3N carriers (a control-only `pd` sub-patch in a file whose `~` boxes are all in the root) changed; \
             sweep the new file against hvcc, then pin it in D3N_CARRIERS"
        );
        assert!(
            hv_reject_change.is_empty(),
            "Compat::Hvcc changed accept/reject"
        );
        assert!(
            s6_mismatch.is_empty(),
            "load_patch_file != parse_patch_file on a file that loads nothing: {:?}",
            s6_mismatch
        );
        // No corpus file is touched by S6 (an array graph nested in a `pd` sub-canvas does not stop the
        // flattening, so such a patch loads, lowers and matches hvcc), except the probes of a root-file `$0`
        // delay-line name, which hvcc mode resolves (each swept against hvcc).
        const S6_RESOLVED_CARRIERS: &[&str] = &["p325g_dollar_root.pd", "p325h_dollar_sub.pd"];
        let mut s6_pinned: Vec<&str> = S6_RESOLVED_CARRIERS
            .iter()
            .copied()
            .filter(|c| {
                s6_resolved_only
                    .iter()
                    .any(|s| s.contains(&format!("/{} [", c)))
            })
            .collect();
        s6_pinned.sort_unstable();
        assert_eq!(
            s6_pinned, S6_RESOLVED_CARRIERS,
            "a pinned root `$0` delay-name probe no longer resolves"
        );
        s6_resolved_only.retain(|s| {
            !S6_RESOLVED_CARRIERS
                .iter()
                .any(|c| s.contains(&format!("/{} [", c)))
        });
        // The corpus files holding a `pd @hv_obj` box of a type pdlang does not model are expected-error rows (the Dustbowl
        // shape of binsc and the hvir probes); the loader refuses them at the box ([`hv_ir_box`]). Every other corpus
        // file loads as `parse_patch_file` reads it.
        let hvir_in_corpora: Vec<&String> = s6_hvir
            .iter()
            .filter(|s| s.contains("[corpus") || s.contains(",corpus"))
            .collect();
        assert!(
            hvir_in_corpora
                .iter()
                .any(|s| s.contains("/hvrefused/f99b_c03.pd [corpus-hvrefused")),
            "{:?}",
            hvir_in_corpora
        );
        assert!(
            hvir_in_corpora.iter().all(|s| {
                s.contains("/hvrefused/f99b_c03.pd [corpus-hvrefused")
                    || (s.contains("/hvrefused/phvir_") && s.contains("corpus-hvrefused"))
            }),
            "{:?}",
            hvir_in_corpora
        );
        assert_eq!(
            (
                in_corpora(&s6_loaded),
                in_corpora(&s6_resolved_only),
                in_corpora(&s6_refused) - hvir_in_corpora.len()
            ),
            (0, 0, 0),
            "S6 must not change any corpus file (the prediction)"
        );
    }
}

/// S5: the signal sub-patch flattening, rule by rule
/// (read from hvcc's source).
#[cfg(test)]
mod s5_tests {
    use super::*;
    use crate::pdparse::InletIdx;
    use crate::pdparse::NodeId;
    use crate::pdparse::{SIG_LET_IN, SIG_LET_OUT};

    /// j48: `adc~ 2 1` inside `pd in`, two outlet~, fan-in with a root adc~.
    const J48: &str =
        "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 in 0;\n#X obj 10 10 adc~ 2 1;\n\
        #X obj 10 60 outlet~;\n#X obj 80 60 outlet~;\n#X connect 0 0 1 0;\n#X connect 0 1 2 0;\n\
        #X restore 10 10 pd in;\n#X obj 10 60 *~ 0.5;\n#X obj 120 10 adc~ 1;\n#X obj 10 120 dac~;\n\
        #X obj 200 10 loadbang;\n#X obj 200 40 print J;\n#X connect 0 0 3 0;\n#X connect 0 1 1 0;\n\
        #X connect 1 0 3 1;\n#X connect 2 0 3 1;\n#X connect 4 0 5 0;\n";

    fn hv(text: &str) -> Patch {
        parse_patch_file("t.pd", text).expect("parses")
    }
    fn named<'a>(p: &'a Patch, name: &str) -> Vec<&'a pdparse::Node> {
        p.nodes.iter().filter(|n| n.name == name).collect()
    }

    #[test]
    fn s5_flattens_signal_subpatch_hvcc_only() {
        let p = hv(J48);
        // Flattened (nesting), the two outlet~ kept as identity lets, no `outlet~` class left.
        assert!(!p.nesting.is_empty());
        assert_eq!(named(&p, SIG_LET_OUT).len(), 2);
        assert!(named(&p, "outlet~").is_empty());
        // The parent's edges out of the box are rewired IN PLACE to the lets: dac~ (root 3)
        // inlet 0 <- outlet 0 (x 10), `*~ 0.5` (root 1) <- outlet 1 (x 80).
        let lets: Vec<usize> = named(&p, SIG_LET_OUT)
            .iter()
            .map(|n| n.index.untyped())
            .collect();
        let first = p
            .edges
            .iter()
            .position(|e| e.dst_node == NodeId::new(3) && e.dst_inlet == InletIdx::new(0))
            .unwrap();
        assert!(lets.contains(&p.edges[first].src_node.untyped()));
        // Compat::Pdparse is pdparse::parse_patch (D3, flat): the S2 proof holds.
        let f = PdFile::parse("t.pd", J48);
        let pd = f.to_patch(Compat::Pdparse).unwrap();
        assert!(pd.nesting.is_empty());
        assert_eq!(pd, pdparse::parse_patch(J48).unwrap());
    }

    #[test]
    fn s5_lets_x_ranked_over_both_kinds() {
        // outlet~ x120 (local 1), outlet~ x10 (local 2), outlet x60 (local 4): box outlets by x:
        // 0 = local 2 (signal), 1 = local 4 (control), 2 = local 1 (signal) [P5].
        let t = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 both 0;\n#X obj 10 10 adc~ 1 2;\n\
            #X obj 120 80 outlet~;\n#X obj 10 80 outlet~;\n#X obj 200 10 loadbang;\n#X obj 60 80 outlet;\n\
            #X obj 120 40 *~ -1;\n#X connect 0 0 2 0;\n#X connect 0 1 5 0;\n#X connect 5 0 1 0;\n\
            #X connect 3 0 4 0;\n#X restore 10 10 pd both;\n#X obj 10 60 dac~;\n#X obj 200 60 print C;\n\
            #X connect 0 0 1 0;\n#X connect 0 2 1 1;\n#X connect 0 1 2 0;\n";
        let p = hv(t);
        let base = pdparse::SUB_BASE;
        // dac~ L <- let local 2, dac~ R <- let local 1, print <- loadbang (control outlet spliced).
        assert!(p
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(base + 2)
                && e.dst_node == NodeId::new(1)
                && e.dst_inlet == InletIdx::new(0)));
        assert!(p
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(base + 1)
                && e.dst_node == NodeId::new(1)
                && e.dst_inlet == InletIdx::new(1)));
        assert!(p
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(base + 3) && e.dst_node == NodeId::new(2)));
        assert!(
            p.node(NodeId::from_untyped(base + 4)).is_none(),
            "the plain outlet is dropped"
        );
    }

    #[test]
    fn s5_inlet_fanin_kept_in_place_order() {
        // Three parent sources into inlet~ in connect order B, R, A: rewired in place, in that order.
        let t = "#N canvas 0 0 400 300 10;\n#X obj 10 10 adc~ 1 2;\n#X obj 10 40 *~ 1048576;\n\
            #X obj 120 40 *~ -1048576;\n#N canvas 0 0 300 200 mix 0;\n#X obj 10 10 inlet~;\n#X obj 10 30 *~ 3;\n\
            #X obj 10 60 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 10 100 pd mix;\n\
            #X obj 10 160 dac~;\n#X connect 2 0 3 0;\n#X connect 0 1 3 0;\n#X connect 1 0 3 0;\n\
            #X connect 3 0 4 0;\n";
        let p = hv(t);
        let il = named(&p, SIG_LET_IN)[0].index;
        let srcs: Vec<(usize, usize)> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == il)
            .map(|e| (e.src_node.untyped(), e.src_outlet.index()))
            .collect();
        assert_eq!(srcs, vec![(2, 0), (0, 1), (1, 0)]);
    }

    #[test]
    fn s5_unfed_inlet_dropped_with_its_connections() {
        // [V7]: an inlet~ the parent does not feed loses its inner connections.
        let t = "#N canvas 0 0 400 300 10;\n#N canvas 0 0 300 200 g 0;\n#X obj 10 10 inlet~;\n\
            #X obj 10 30 osc~ 100;\n#X obj 10 50 +~;\n#X obj 10 80 outlet~;\n#X connect 0 0 2 1;\n\
            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X restore 10 10 pd g;\n#X obj 10 60 dac~;\n\
            #X connect 0 0 1 0;\n";
        let p = hv(t);
        assert!(named(&p, SIG_LET_IN).is_empty());
        assert!(!p.edges.iter().any(
            |e| e.dst_node == NodeId::from_untyped(pdparse::SUB_BASE + 2)
                && e.dst_inlet == InletIdx::new(1)
        ));
    }

    #[test]
    fn s5_root_only_tilde_and_control_subpatch_flattens_hvcc_only() {
        // `~` objects only at the ROOT, a control-only sub-patch: not S5; D3N flattens it by the historical rule
        // under Compat::Hvcc, and only there.
        let t = "#N canvas 0 0 400 300 10;\n#X obj 10 10 osc~ 3;\n#N canvas 0 0 300 200 c 0;\n\
            #X obj 10 10 inlet;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n#X restore 10 50 pd c;\n\
            #X obj 10 90 dac~;\n#X connect 0 0 2 0;\n";
        let p = hv(t);
        assert!(!p.nesting.is_empty());
        assert!(p
            .nodes
            .iter()
            .all(|n| n.name != "inlet" && n.name != "outlet"));
        let f = PdFile::parse("t.pd", t);
        let pd = f.to_patch(Compat::Pdparse).unwrap();
        assert!(pd.nesting.is_empty());
        assert_eq!(pd, pdparse::parse_patch(t).unwrap());
    }
}

/// D3N: a control-only `pd` sub-patch in a file whose `~` objects are all in the
/// ROOT canvas is flattened by the historical rule under `Compat::Hvcc` instead of being read FLAT (hvcc's quotes
/// BD01-BD09, PE01-PE06, BC06, BC07, BC10, BC11, BC13).
#[cfg(test)]
mod d3_tests {
    use super::*;
    use crate::pdparse::InletIdx;
    use crate::pdparse::NodeId;
    use crate::pdparse::SUB_BASE;

    /// The miniature of FmPerc / Kick_Drum (`f99b_b05`): `r gate`, `osc~ -> *~ -> dac~`, and a control `pd ctl`
    /// (`inlet -> outlet`) wired from the receive.
    const B05: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r gate @hv_param 0 1 0.5;\n#X obj 10 40 osc~ 300;\n\
        #X obj 10 90 *~;\n#X obj 10 130 dac~;\n#N canvas 0 0 450 300 ctl 0;\n#X obj 10 10 inlet;\n#X obj 10 40 f;\n\
        #X obj 10 70 outlet;\n#X connect 0 0 2 0;\n#X restore 120 10 pd ctl;\n#X connect 0 0 4 0;\n#X connect 1 0 2 0;\n\
        #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

    /// The same with a used sub-patch: `r gate -> pd ctl { inlet -> * 2 -> outlet } -> *~ right`.
    const GAIN: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 r gate @hv_param 0 1 0.5;\n#X obj 10 40 osc~ 300;\n\
        #X obj 10 90 *~;\n#X obj 10 130 dac~;\n#N canvas 0 0 450 300 ctl 0;\n#X obj 10 10 inlet;\n#X obj 10 40 * 2;\n\
        #X obj 10 70 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 120 10 pd ctl;\n#X connect 0 0 4 0;\n\
        #X connect 1 0 2 0;\n#X connect 4 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

    /// A pd inside a pd (the inner one multiplies by 3, the outer adds 0.05), between a message box and `*~`'s right inlet.
    const NESTED: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 0.1;\n#X obj 10 90 osc~ 300;\n\
        #X obj 10 130 *~;\n#X obj 10 170 dac~;\n#N canvas 0 0 450 300 outer 0;\n#X obj 10 10 inlet;\n\
        #N canvas 0 0 300 200 inner 0;\n#X obj 10 10 inlet;\n#X obj 10 40 * 3;\n#X obj 10 70 outlet;\n#X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n#X restore 10 40 pd inner;\n#X obj 10 70 + 0.05;\n#X obj 10 100 outlet;\n#X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X restore 120 60 pd outer;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
        #X connect 2 0 3 0;\n#X connect 5 0 3 1;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

    /// Two sibling sub-patches in series.
    const SIBLINGS: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 30 0.1;\n#X obj 10 90 osc~ 300;\n\
        #X obj 10 130 *~;\n#X obj 10 170 dac~;\n#N canvas 0 0 450 300 first 0;\n#X obj 10 10 inlet;\n#X obj 10 40 + 1;\n\
        #X obj 10 70 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 120 60 pd first;\n\
        #N canvas 0 0 450 300 second 0;\n#X obj 10 10 inlet;\n#X obj 10 40 * 0.25;\n#X obj 10 70 outlet;\n#X connect 0 0 1 0;\n\
        #X connect 1 0 2 0;\n#X restore 120 100 pd second;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n#X connect 5 0 6 0;\n\
        #X connect 2 0 3 0;\n#X connect 6 0 3 1;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

    /// The sub-patch's let objects are ranked by X, not by creation order (quote BD01): inlets R (x 100) then L (x 10),
    /// outlets O2 (x 100) then O1 (x 10); L -> O2 and R -> O1. The box's inlet 0 is L, its outlet 0 is O1.
    const LETS: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.25;\n#X msg 120 40 0.75;\n\
        #X obj 10 130 osc~ 300;\n#X obj 10 170 *~;\n#X obj 10 210 dac~;\n#N canvas 0 0 450 300 lets 0;\n\
        #X obj 100 10 inlet;\n#X obj 10 10 inlet;\n#X obj 100 80 outlet;\n#X obj 10 80 outlet;\n#X connect 1 0 2 0;\n\
        #X connect 0 0 3 0;\n#X restore 60 90 pd lets;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 6 0;\n\
        #X connect 2 0 6 1;\n#X connect 6 0 4 1;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 5 1;\n";

    /// A signal through a control sub-patch's plain `inlet` / `outlet` (quote BD04: the inlet takes the signal type).
    const THROUGH: &str = "#N canvas 0 0 600 400 10;\n#X obj 10 10 osc~ 300;\n#X obj 10 130 dac~;\n\
        #N canvas 0 0 450 300 p 0;\n#X obj 10 10 inlet;\n#X obj 10 40 outlet;\n#X connect 0 0 1 0;\n#X restore 120 60 pd p;\n\
        #X connect 0 0 2 0;\n#X connect 2 0 1 0;\n";

    fn hv(t: &str) -> Patch {
        parse_patch_file("t.pd", t).expect("parses")
    }

    fn idx(p: &Patch, name: &str) -> usize {
        p.nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .index
            .untyped()
    }

    fn has_edge(p: &Patch, s: usize, d: usize, i: usize) -> bool {
        p.edges.iter().any(|e| {
            e.src_node == NodeId::from_untyped(s)
                && e.dst_node == NodeId::from_untyped(d)
                && e.dst_inlet == InletIdx::new(i)
        })
    }

    /// The shared outcome: flattened (hvcc's one-canvas-per-numbering reading), no let object left in the graph.
    fn flattened(p: &Patch) {
        assert!(
            !p.nesting.is_empty(),
            "flattened: the canvas tree is recorded"
        );
        assert!(
            p.nodes
                .iter()
                .all(|n| n.name != "inlet" && n.name != "outlet"),
            "no control let object is left in the graph"
        );
    }

    #[test]
    fn b05_miniature_is_flattened_and_its_edges_are_the_roots_own() {
        let p = hv(B05);
        flattened(&p);
        // hvcc: root edges 1->2, 2->3 twice; the sub-patch's own `inlet -> outlet` connects nothing to the root
        // (the box's outlet is unconnected), and `f` is a loose node of the sub-patch (index SUB_BASE + 1).
        let (osc, mul, dac) = (idx(&p, "osc~"), idx(&p, "*~"), idx(&p, "dac~"));
        assert_eq!((osc, mul, dac), (1, 2, 3));
        assert_eq!(p.edges.len(), 3, "{:?}", p.edges);
        assert!(
            has_edge(&p, osc, mul, 0) && has_edge(&p, mul, dac, 0) && has_edge(&p, mul, dac, 1)
        );
        assert_eq!(idx(&p, "f"), SUB_BASE + 1);
        // Compat::Pdparse is untouched (the S2 proof): the flat parse, equal to parse_patch.
        let f = PdFile::parse("t.pd", B05);
        let flat = f.to_patch(Compat::Pdparse).unwrap();
        assert!(flat.nesting.is_empty());
        assert_eq!(flat, pdparse::parse_patch(B05).unwrap());
        assert!(
            flat.nodes.iter().any(|n| n.name == "inlet"),
            "the flat read keeps the sub-patch's inlet in the root graph"
        );
    }

    #[test]
    fn a_used_control_subpatch_is_wired_through_its_lets() {
        let p = hv(GAIN);
        flattened(&p);
        let (r, mul2, mulsig) = (idx(&p, "r"), idx(&p, "*"), idx(&p, "*~"));
        assert_eq!(mul2, SUB_BASE + 1);
        // r gate -> [pd ctl] inlet 0 -> [* 2] -> outlet 0 -> [*~] inlet 1, with no edge left on the box itself.
        assert!(has_edge(&p, r, mul2, 0));
        assert!(has_edge(&p, mul2, mulsig, 1));
        assert!(
            !has_edge(&p, r, 4, 0) && !has_edge(&p, 4, mulsig, 1),
            "the box (node 4) is bypassed"
        );
    }

    #[test]
    fn nested_and_sibling_subpatches_chain_through() {
        let p = hv(NESTED);
        flattened(&p);
        let msg = idx(&p, "msg");
        let (m3, a, mulsig) = (idx(&p, "*"), idx(&p, "+"), idx(&p, "*~"));
        assert!(
            has_edge(&p, msg, m3, 0),
            "msg -> outer inlet -> inner box -> inner inlet -> [* 3]"
        );
        assert!(
            has_edge(&p, m3, a, 0),
            "[* 3] -> inner outlet -> outer's [+ 0.05]"
        );
        assert!(
            has_edge(&p, a, mulsig, 1),
            "[+ 0.05] -> outer outlet -> [*~] inlet 1"
        );
        // the depths are hvcc's (BD09): the root is 1, the outer 2, the inner 3
        let depth = |n: usize| p.nesting.get(&NodeId::from_untyped(n)).map(|(d, _)| *d);
        assert_eq!((depth(a), depth(m3)), (Some(2), Some(3)));

        let p = hv(SIBLINGS);
        flattened(&p);
        let msg = idx(&p, "msg");
        let (plus, times, mulsig) = (idx(&p, "+"), idx(&p, "*"), idx(&p, "*~"));
        assert!(
            has_edge(&p, msg, plus, 0)
                && has_edge(&p, plus, times, 0)
                && has_edge(&p, times, mulsig, 1)
        );
        assert_ne!(
            plus / SUB_BASE,
            times / SUB_BASE,
            "each sibling takes its own node-number block"
        );
    }

    #[test]
    fn lets_are_ranked_by_x_as_hvcc_does() {
        let p = hv(LETS);
        flattened(&p);
        // msg 0.25 -> box inlet 0 = L (x 10) -> O2 (x 100) = box outlet 1 (unconnected); msg 0.75 -> box inlet 1 = R
        // (x 100) -> O1 (x 10) = box outlet 0 -> [*~] inlet 1. So the 0.75 box reaches `*~`, the 0.25 box does not.
        let msgs: Vec<&pdparse::Node> = p.nodes.iter().filter(|n| n.name == "msg").collect();
        assert_eq!(msgs.len(), 2);
        let mulsig = idx(&p, "*~");
        let to_mul: Vec<usize> = msgs
            .iter()
            .filter(|m| has_edge(&p, m.index.untyped(), mulsig, 1))
            .map(|m| m.index.untyped())
            .collect();
        assert_eq!(to_mul.len(), 1, "{:?}", p.edges);
        let reaching = msgs
            .iter()
            .find(|m| m.index == NodeId::from_untyped(to_mul[0]))
            .unwrap();
        assert_eq!(
            reaching.index,
            NodeId::new(2),
            "the 0.75 message (root ordinal 2) is the one that reaches [*~]"
        );
    }

    #[test]
    fn a_signal_through_a_plain_inlet_outlet_pair_is_one_edge() {
        let p = hv(THROUGH);
        flattened(&p);
        assert!(
            has_edge(&p, idx(&p, "osc~"), idx(&p, "dac~"), 0),
            "{:?}",
            p.edges
        );
        assert_eq!(p.edges.len(), 1);
    }

    /// The exits of the flatten rule that STAY: a sub-canvas the historical rule cannot take is still read flat, and
    /// `Compat::Pdparse` reads every file here flat (it is `pdparse::parse_patch`, the S2 proof).
    /// An array in the sub-canvas and a `graph` restore are not exits under Compat::Hvcc (hvcc_quotes101.txt
    /// BE01-BE05); an unknown `pd @hv_obj` still is in hvcc's reading (Pd's reads one holding a box as a sub-patch).
    #[test]
    fn the_other_flat_exits_stay_and_pdparse_is_unchanged() {
        let array = B05.replace(
            "#X obj 10 70 outlet;\n",
            "#X obj 10 70 outlet;\n#X array tbl 3 float 3;\n",
        );
        let hv_obj = B05.replace(
            "#X restore 120 10 pd ctl;",
            "#X restore 120 10 pd @hv_obj bogus;",
        );
        let graph = B05.replace("#X restore 120 10 pd ctl;", "#X restore 120 10 graph;");
        // hvcc's reading: an IR box, the flat read; Pd's: the sub-patch its boxes make it, flattened
        let p = hv(&hv_obj);
        assert!(p.nesting.is_empty(), "unknown @hv_obj: still the flat read");
        let f = PdFile::parse_hvcc("t.pd", &hv_obj);
        assert_eq!(f.to_patch(Compat::Hvcc), f.to_patch(Compat::Pdparse));
        let f = PdFile::parse("t.pd", &hv_obj);
        assert!(
            !f.to_patch(Compat::Hvcc).unwrap().nesting.is_empty(),
            "Pd's reading flattens it"
        );
        for (what, t) in [
            ("array in the sub-canvas", &array),
            ("graph restore", &graph),
        ] {
            let p = hv(t);
            assert!(!p.nesting.is_empty(), "{}: the G101 rule flattens it", what);
            let f = PdFile::parse("t.pd", t);
            let flat = f.to_patch(Compat::Pdparse).unwrap();
            assert!(
                flat.nesting.is_empty(),
                "{}: Compat::Pdparse reads it flat",
                what
            );
            assert_eq!(flat, pdparse::parse_patch(t).unwrap(), "{}", what);
        }
        for t in [B05, GAIN, NESTED, SIBLINGS, LETS, THROUGH] {
            let f = PdFile::parse("t.pd", t);
            let flat = f.to_patch(Compat::Pdparse).unwrap();
            assert!(flat.nesting.is_empty());
            assert_eq!(flat, pdparse::parse_patch(t).unwrap());
        }
    }

    /// A `~` box in a SUB-canvas is still the S5 case, a file with no `~` box still the control flattening's.
    #[test]
    fn s5_and_the_tilde_free_case_are_untouched() {
        let s5 = B05.replace("#X obj 10 40 f;", "#X obj 10 40 *~ 2;");
        let p = hv(&s5);
        assert!(!p.nesting.is_empty());
        assert_eq!(idx(&p, "*~"), 2, "the root `*~` is node 2");
        assert!(
            p.nodes
                .iter()
                .any(|n| n.name == "*~" && n.index >= NodeId::from_untyped(SUB_BASE)),
            "the sub-canvas `*~ 2` is flattened too"
        );
        let no_tilde = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n#N canvas 0 0 300 200 c 0;\n#X obj 10 10 inlet;\n\
            #X obj 10 40 outlet;\n#X connect 0 0 1 0;\n#X restore 10 50 pd c;\n#X connect 0 0 1 0;\n";
        let h = hv(no_tilde);
        assert!(!h.nesting.is_empty());
        assert_eq!(h, pdparse::parse_patch(no_tilde).unwrap());
    }

    fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdtree_d3c100_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (n, t) in files {
            std::fs::write(d.join(n), t).unwrap();
        }
        d
    }

    /// The abstraction path (`load_patch_file`, the S6 entry) asks the SAME `nested` (quote PE06): a control-only
    /// abstraction beside root signal objects is inlined and flattened, not refused.
    #[test]
    fn a_control_abstraction_beside_root_signal_objects_is_inlined_and_flattened() {
        let root = "#N canvas 0 0 600 400 10;\n#X obj 10 10 loadbang;\n#X msg 10 40 0.3;\n#X obj 10 90 osc~ 300;\n\
            #X obj 10 130 *~;\n#X obj 10 170 dac~;\n#X obj 120 60 d3sub;\n#X connect 0 0 1 0;\n#X connect 1 0 5 0;\n\
            #X connect 2 0 3 0;\n#X connect 5 0 3 1;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";
        let sub = "#N canvas 0 0 450 300 10;\n#X obj 10 10 inlet;\n#X obj 10 40 * 2;\n#X obj 10 70 outlet;\n\
            #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
        let d = dir("abs", &[("d3sub.pd", sub), ("main.pd", root)]);
        let path = d.join("main.pd");
        let p = load_patch_file(path.to_str().unwrap(), root).expect("loads");
        flattened(&p);
        let (msg, times, mulsig) = (idx(&p, "msg"), idx(&p, "*"), idx(&p, "*~"));
        assert!(
            has_edge(&p, msg, times, 0) && has_edge(&p, times, mulsig, 1),
            "{:?}",
            p.edges
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Root `#X array` graphs in a file with a user abstraction (hvcc source quotes [A2]-[A7], kept outside this
/// repository).
#[cfg(test)]
mod fm9_tests {
    use super::*;
    use crate::pdparse::NodeId;

    const C: &str = "#N canvas 0 0 100 100 10;\n";
    const RD: &str = "#N canvas 0 0 100 100 10;\n#X obj 0 0 inlet;\n#X obj 0 30 tabread \\$1;\n\
                      #X obj 0 60 outlet;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    const GRAPH: &str =
        "#N canvas 0 22 450 278 (subpatch) 0;\n#X array ta 4 float 3;\n#A 0 1 2 3 4;\n\
                         #X coords 0 1 4 -1 200 140 1;\n#X restore 200 10 graph;\n";

    fn dir(tag: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdtree_fm9_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (n, t) in files {
            std::fs::write(d.join(n), t).unwrap();
        }
        d
    }

    fn load(d: &std::path::Path, root: &str) -> Result<Patch, LoadError> {
        let p = d.join(root);
        let text = std::fs::read_to_string(&p).unwrap();
        load_patch_file(p.to_str().unwrap(), &text)
    }

    /// A root array graph next to a user abstraction is accepted: the abstraction is inlined, the
    /// graph keeps its one ordinal (its restore placeholder), and its table is the flat parse's.
    #[test]
    fn root_array_graph_with_abstraction_accepted() {
        let root = format!(
            "{}#X obj 10 10 loadbang;\n#X obj 10 40 rd ta;\n#X obj 10 70 print a;\n{}\
             #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
            C, GRAPH
        );
        let d = dir("ok", &[("rd.pd", RD), ("main73.pd", &root)]);
        let p = load(&d, "main73.pd").expect("accepted");
        assert_eq!(p.arrays.len(), 1);
        assert_eq!(p.arrays[0].name, "ta");
        assert_eq!(p.arrays[0].values, vec!["1", "2", "3", "4"]);
        assert!(p.arrays[0].finalized);
        assert!(p.nodes.iter().any(|n| n.index == NodeId::new(3)
            && n.kind == NodeKind::Placeholder
            && n.name == "restore"));
        assert!(p.nodes.iter().any(|n| n.name == "tabread"));
        // the root print still takes the edge from the inlined tabread (the abstraction's outlet spliced)
        let print = p.nodes.iter().find(|n| n.name == "print").unwrap().index;
        let tr = p.nodes.iter().find(|n| n.name == "tabread").unwrap().index;
        assert!(p
            .edges
            .iter()
            .any(|e| e.src_node == tr && e.dst_node == print));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Two arrays in one graph and a graph with only `#X coords` besides: still an array graph.
    #[test]
    fn is_root_array_graph_shapes() {
        let f = PdFile::parse(
            "t.pd",
            &format!(
                "{}#N canvas 0 0 1 1 (subpatch) 0;\n#X array a 2 float 0;\n#A 0 1 2 3;\n\
                 #X array b 1 float 2;\n#X coords 0 1 2 -1 200 140 1;\n#X restore 0 0 graph;\n\
                 #N canvas 0 0 1 1 (subpatch) 0;\n#X array c 2 float 3;\n#X obj 0 0 f;\n\
                 #X restore 0 0 graph;\n#N canvas 0 0 1 1 sub 0;\n#X array d 2 float 3;\n\
                 #X restore 0 0 pd sub;\n#N canvas 0 0 1 1 (subpatch) 0;\n#X coords 0 1 2 -1 200 140 1;\n\
                 #X restore 0 0 graph;\n",
                C
            ),
        );
        let got: Vec<bool> = f
            .canvases
            .iter()
            .map(|c| is_root_array_graph(&f, c))
            .collect();
        // root, the two-array graph, a graph holding an object, a `pd` canvas, a graph with no array
        assert_eq!(got, vec![false, true, false, false, false]);
    }

    /// An array outside a root array graph -- a graph nested at depth 3, an array in a `pd` sub-canvas, a graph that
    /// also holds an object -- does not refuse the patch (hvcc_quotes101.txt BE01-BE05): hvcc reads each as a
    /// sub-graph with a public `table`, and so does pdlang.
    #[test]
    fn array_outside_root_graph_is_flattened() {
        let nested = format!(
            "{}#X obj 10 10 rd tg;\n#N canvas 0 22 450 278 sub 0;\n{}#X restore 200 10 pd sub;\n",
            C,
            GRAPH.replace(" ta ", " tg ")
        );
        let inpd = format!(
            "{}#X obj 10 10 rd tp;\n#N canvas 0 22 450 278 sub 0;\n#X array tp 2 float 3;\n\
             #X restore 200 10 pd sub;\n",
            C
        );
        let other = format!(
            "{}#X obj 10 10 rd tq;\n#N canvas 0 22 450 278 (subpatch) 0;\n#X array tq 2 float 3;\n\
             #X obj 0 0 f;\n#X restore 200 10 graph;\n",
            C
        );
        let d = dir(
            "err",
            &[
                ("rd.pd", RD),
                ("n.pd", &nested),
                ("p.pd", &inpd),
                ("o.pd", &other),
            ],
        );
        for (file, table) in [("n.pd", "tg"), ("p.pd", "tp"), ("o.pd", "tq")] {
            let p = load(&d, file).unwrap_or_else(|e| panic!("{}: {:?}", file, e));
            assert!(p.arrays.iter().any(|a| a.name == table), "{}", file);
            assert!(!p.nesting.is_empty(), "{}: flattened, not read flat", file);
        }
        // the graph holding `f` keeps that object (a sub-canvas object, flattened into the root)
        let p = load(&d, "o.pd").unwrap();
        assert!(p.nodes.iter().any(|n| n.name == "f"), "{:?}", p.nodes);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// On the abstraction-free path too a root array graph next to a `pd` sub-canvas does not
    /// send the file to the flat parse under Compat::Hvcc: the sub-canvas is
    /// flattened, so `nesting` is filled, and the one table is still declared. Compat::Pdparse stays pdparse's.
    #[test]
    fn abstraction_free_file_flattens() {
        let t = format!(
            "{}#X obj 10 10 loadbang;\n#N canvas 0 0 1 1 s 0;\n#X obj 0 0 inlet;\n\
             #X restore 0 0 pd s;\n{}#X connect 0 0 1 0;\n",
            C, GRAPH
        );
        let p = parse_patch_file("t.pd", &t).expect("parses");
        assert!(!p.nesting.is_empty());
        assert_eq!(p.arrays.len(), 1);
        let f = PdFile::parse("t.pd", &t);
        let flat = f.to_patch(Compat::Pdparse).unwrap();
        assert!(flat.nesting.is_empty());
        assert_eq!(flat, pdparse::parse_patch(&t).unwrap());
    }
}

/// A sub-canvas holding `#X coords`, an `#X array` / `#A`, or closed by `#X restore x y graph`, at any depth, does
/// not send the file to the flat parse under Compat::Hvcc (hvcc_quotes101.txt BE01-BE09), so its `inlet~` / `outlet~`
/// stay sub-patch lets (never root objects); Compat::Pdparse is pdparse's (the S2 proof). The probe files are
/// swept against hvcc as the `s101_*` rows of `tests/cases/hvfsig.mk`.
#[cfg(test)]
mod sublets101_tests {
    use super::*;

    const A: &str = include_str!("../testdata/sublets/probes/s101_a.pd");
    const B: &str = include_str!("../testdata/sublets/probes/s101_b.pd");
    const C: &str = include_str!("../testdata/sublets/probes/s101_c.pd");
    const C2: &str = include_str!("../../../tests/patches/hvrefused/s101_c2.pd");
    const D: &str = include_str!("../testdata/sublets/probes/s101_d.pd");

    /// No plain `inlet~` / `outlet~` survives at canvas depth 1 (or without a nesting record, the flat read).
    fn no_root_signal_lets(p: &Patch) -> bool {
        p.nodes
            .iter()
            .filter(|n| n.name == "inlet~" || n.name == "outlet~")
            .all(|n| p.nesting.get(&n.index).is_some_and(|d| d.0 > 1))
    }

    #[test]
    fn graph_on_parent_and_array_graph_sub_patches_are_flattened() {
        for (what, t) in [("a", A), ("b", B), ("c", C), ("c2", C2), ("d", D)] {
            let p = parse_patch_file("t.pd", t).unwrap_or_else(|e| panic!("{}: {:?}", what, e));
            assert!(!p.nesting.is_empty(), "{}: flattened", what);
            assert!(no_root_signal_lets(&p), "{}: {:?}", what, p.nodes);
            assert!(
                p.nodes.iter().any(|n| pdparse::is_sig_let(&n.name)),
                "{}: the signal lets are kept as S5 identity nodes",
                what
            );
            let f = PdFile::parse("t.pd", t);
            let flat = f.to_patch(Compat::Pdparse).unwrap();
            assert!(
                flat.nesting.is_empty(),
                "{}: Compat::Pdparse reads it flat",
                what
            );
            assert_eq!(flat, pdparse::parse_patch(t).unwrap(), "{}", what);
        }
        // the tables are declared once each, wherever their graph sits (BE03 BE06)
        assert_eq!(parse_patch_file("t.pd", C).unwrap().arrays.len(), 1);
        assert_eq!(parse_patch_file("t.pd", D).unwrap().arrays[0].name, "t101d");
    }

    /// The graph-on-parent `#X coords` record takes no ordinal: s101_a reads the same with and without them.
    #[test]
    fn coords_take_no_ordinal() {
        let bare: String = A
            .lines()
            .filter(|l| !l.starts_with("#X coords"))
            .map(|l| format!("{}\n", l))
            .collect();
        let with = parse_patch_file("t.pd", A).unwrap();
        let without = parse_patch_file("t.pd", &bare).unwrap();
        assert_eq!(with.nodes, without.nodes);
        assert_eq!(with.edges, without.edges);
    }
}

/// The object-class check and the position helpers of the public driver.
#[cfg(test)]
mod cli97_tests {
    use super::*;

    const HEAD: &str = "#N canvas 0 50 450 300 12;\n";

    fn tree(body: &str) -> PdFile {
        PdFile::parse("t.pd", &format!("{}{}", HEAD, body))
    }

    #[test]
    fn hvcc_surface_vanilla_and_user_classes_are_known() {
        for c in [
            "osc~",
            "dac~",
            "adc~",
            "lop~",
            "+~",
            "*",
            "pack",
            "r",
            "s~",
            "line",
            "metro",
            "f",
            "float",
            "print",
            "expr~",
            "fft~",
            "tabread4~",
            "snapshot~",
            "cyclone/cosh~",
            "cosh~",
            "bng",
            "tgl",
            "sigmund~",
            "text",
            "array",
            "list",
            "clone",
            "pd",
        ] {
            assert!(is_known_class(c), "{} should be known", c);
        }
        // 28 tsv rows (harness/forms/vanilla-0.56-5.tsv) vanilla Pd 0.56-5 creates, beyond hvcc's
        // surface: 11 excluded, 17 in scope. A row's class is its
        // first word (`snake~ in` is class `snake~`).
        for row in [
            "savestate",
            "template",
            "drawtext",
            "vpointer",
            "libpd_receive",
            "snake~",
            "snake~ in",
            "snake~ out",
            "snake_in~",
            "snake_out~",
            "bob~",
            "fiddle",
            "page",
            "my_canvas",
            "my_numbox",
            "rdb",
            "radiobut",
            "radiobutton",
            "hdl",
            "vdl",
            "hslider",
            "vslider",
            "toggle",
            "trace",
            "fswap",
            "fudiparse",
            "fudiformat",
            "vsnapshot~",
        ] {
            let c = row.split(' ').next().unwrap();
            assert!(is_known_class(c), "{} (row {:?}) should be known", c, row);
        }
        for c in ["oscc~", "frobnicate", "sin~", "OSC~", "", "osc ~"] {
            assert!(!is_known_class(c), "{} should be unknown", c);
        }
    }

    #[test]
    fn every_class_hvcc_has_a_library_file_for_is_known() {
        for (n, ..) in HVCC_LIB_COST {
            assert!(is_known_class(n), "{}", n);
        }
        for n in HVCC_PD_CLASSES {
            assert!(is_known_class(n), "{}", n);
        }
    }

    #[test]
    fn unknown_classes_are_positioned_at_the_class_atom() {
        let f = tree("#X obj 30 30 oscc~ 440;\n#X obj 30 60 dac~;\n#X obj 30 90 frobnicate 1 2;\n");
        let u = unknown_classes(&f, &[]);
        assert_eq!(u.len(), 2);
        assert_eq!(
            (u[0].class.as_str(), u[0].pos.line, u[0].pos.col),
            ("oscc~", 2, 14)
        );
        assert_eq!((u[0].ordinal, u[0].x, u[0].y), (0, Some(30.0), Some(30.0)));
        assert_eq!(suggest_class(&u[0].class, &[]).as_deref(), Some("osc~"));
        assert_eq!(
            (u[1].class.as_str(), u[1].pos.line, u[1].ordinal),
            ("frobnicate", 4, 2)
        );
        assert_eq!(suggest_class(&u[1].class, &[]), None);
    }

    #[test]
    fn a_user_abstraction_name_is_known() {
        let f = tree("#X obj 30 30 voice 1;\n");
        assert_eq!(unknown_classes(&f, &[]).len(), 1);
        assert!(unknown_classes(&f, &["voice".to_string()]).is_empty());
    }

    #[test]
    fn boxes_that_are_not_a_class_are_skipped() {
        let f = tree(
            "#X obj 30 30;\n#X obj 30 60 0.5;\n#X obj 30 90 \\$1;\n#X msg 30 120 oscc~;\n#X text 30 150 oscc~;\n#X floatatom 30 180 5 0 0 0 - - -;\n",
        );
        assert!(unknown_classes(&f, &[]).is_empty());
    }

    #[test]
    fn sub_patches_are_searched_too() {
        let f = tree("#N canvas 0 0 100 100 sub 0;\n#X obj 5 5 fooo;\n#X restore 30 30 pd sub;\n");
        let u = unknown_classes(&f, &[]);
        assert_eq!(u.len(), 1);
        assert_eq!(
            (u[0].class.as_str(), u[0].canvas, u[0].ordinal),
            ("fooo", 1, 0)
        );
    }

    #[test]
    fn suggestions_are_the_nearest_known_class() {
        assert_eq!(suggest_class("oscc~", &[]).as_deref(), Some("osc~"));
        assert_eq!(suggest_class("phasr~", &[]).as_deref(), Some("phasor~"));
        assert_eq!(suggest_class("metr", &[]).as_deref(), Some("metro"));
        assert_eq!(suggest_class("xyzzy_plugh", &[]), None);
        assert_eq!(
            suggest_class("voic", &["voice".to_string()]).as_deref(),
            Some("voice")
        );
        // a short name needs an exact edit: no wild guess for `q`
        assert_eq!(suggest_class("qqq", &[]), None);
    }

    #[test]
    fn a_signal_outlet_into_a_control_only_box_is_found() {
        let f = tree(
            "#X obj 30 30 osc~ 440;\n#X obj 30 70 print c06;\n#X obj 30 110 dac~;\n\
             #X msg 100 30 0.5;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 1 0;\n\
             #X connect 0 0 3 0;\n",
        );
        let s = signal_into_control(&f, &[]);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].pos.line, s[0].pos.col), (6, 1));
        assert_eq!((s[0].src, s[0].outlet, s[0].dst), (0, OutletIdx::new(0), 1));
        assert_eq!(s[0].src_class, "osc~");
        assert_eq!(s[0].dst_text, "print c06");
        assert_eq!((s[0].dst_x, s[0].dst_y), (Some(30.0), Some(70.0)));
        assert_eq!(s[1].dst_text, "message box");
        // a user abstraction of that name shadows the built-in
        assert!(signal_into_control(&f, &["print".to_string(), "osc~".to_string()]).is_empty());
    }

    #[test]
    fn every_outlet_of_the_fft_family_is_a_signal_outlet() {
        for class in ["fft~", "ifft~", "rfft~", "rifft~", "framp~"] {
            let f = tree(&format!(
                "#X obj 30 30 {};\n#X obj 30 70 print c;\n#X connect 0 0 1 0;\n#X connect 0 1 1 0;\n",
                class
            ));
            let s = signal_into_control(&f, &[]);
            assert_eq!(s.len(), 2, "{}", class);
            assert_eq!(s[0].src_class, class);
        }
    }

    #[test]
    fn valid_signal_and_message_connections_are_not_reported() {
        // message box into a signal inlet, signal into signal objects, a control object into a
        // control object, and a signal object with a control outlet (snapshot~) are all fine
        let f = tree(
            "#X obj 30 30 osc~ 440;\n#X msg 120 30 0.5;\n#X obj 30 70 *~;\n#X obj 30 110 dac~;\n\
             #X obj 200 30 snapshot~;\n#X obj 200 70 print s;\n#X obj 200 110 f;\n\
             #X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 2 0 3 0;\n#X connect 2 0 4 0;\n\
             #X connect 4 0 5 0;\n#X connect 6 0 5 0;\n",
        );
        assert!(signal_into_control(&f, &[]).is_empty());
    }

    #[test]
    fn position_helpers_read_the_root_canvas() {
        let f = tree("#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 5;\n");
        assert!(f.root_is_flat());
        assert_eq!(f.root_item(1).and_then(PdFile::item_class), Some("dac~"));
        assert_eq!(f.root_item_of_class("dac~").map(|i| i.ordinal), Some(1));
        assert!(f.root_item_of_class("nope").is_none());
        let c = f.root_connect(0, 1, InletIdx::new(5)).expect("the connect");
        assert_eq!((c.pos.line, c.pos.col), (4, 1));
        assert!(f.root_connect(0, 1, InletIdx::new(0)).is_none());
        assert_eq!(f.source_line(4), Some("#X connect 0 0 1 5;"));
        assert_eq!(f.source_line(0), None);
        assert_eq!(f.source_line(99), None);
        let g = tree("#N canvas 0 0 1 1 s 0;\n#X restore 10 10 pd s;\n");
        assert!(!g.root_is_flat());
    }
}

/// The `dollar-zero-value` load warning: a box that uses a `$0` number as a value, not only inside a name
/// ([`DOLLAR_ZERO_NAMES`]), in libpd / pdlang mode.
#[cfg(test)]
mod dollar_zero_value_tests {
    use super::*;
    use crate::pdparse::CompatMode;

    const C: &str = "#N canvas 0 0 450 300 10;\n";
    const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
    const TEXT: &str = "uses a `$0` number as a value";

    /// The `dollar-zero-value` lines of a patch of the one box `#X obj 10 10 <obj>;` (a file of `t.pd`).
    fn warned(obj: &str, m: CompatMode) -> Vec<String> {
        let text = format!("{}#X obj 10 10 {};\n", C, obj);
        let (_, i) = load_patch_file_mode("t.pd", &text, m).expect("loads");
        i.warnings
            .into_iter()
            .filter(|w| w.contains(TEXT))
            .map(|w| w.line())
            .collect()
    }

    #[test]
    fn a_value_argument_warns_at_the_box_with_pdlangs_number() {
        for (obj, written, here) in [
            ("f \\$0", "f $0", "f 1001"),
            ("+ \\$0", "+ $0", "+ 1001"),
            ("symbol \\$0-x", "symbol $0-x", "symbol 1001-x"),
            ("print \\$0-x", "print $0-x", "print 1001-x"),
            ("pack \\$0 f", "pack $0 f", "pack 1001 f"),
            ("sel \\$0", "sel $0", "sel 1001"),
            ("\\$0", "$0", "1001"),
            (
                "delread~ \\$0-dl \\$0",
                "delread~ $0-dl $0",
                "delread~ 1001-dl 1001",
            ),
            (
                "bng 15 250 50 \\$0",
                "bng 15 250 50 $0",
                "bng 15 250 50 1001",
            ),
        ] {
            for m in PD_MODES {
                let w = warned(obj, m);
                assert_eq!(
                    w,
                    vec![format!(
                        "pdlang: warning: t.pd:2:1: `{}` {} (`{}` here): pdlang counts `$0` from 1001, Pd \
                         from the canvases made before the patch",
                        written, TEXT, here
                    )],
                    "{} {:?}",
                    obj,
                    m
                );
            }
        }
    }

    #[test]
    fn a_name_argument_does_not_warn() {
        for obj in [
            "s \\$0-x",
            "send \\$0-x",
            "r \\$0-x",
            "receive \\$0-x",
            "v \\$0-x",
            "value \\$0-x",
            "s~ \\$0-x",
            "send~ \\$0-x",
            "r~ \\$0-x",
            "receive~ \\$0-x",
            "throw~ \\$0-x",
            "catch~ \\$0-x",
            "delwrite~ \\$0-dl 100",
            "delread~ \\$0-dl 12",
            "delread4~ \\$0-dl",
            "vd~ \\$0-dl",
            "tabread \\$0-t",
            "tabread4 \\$0-t",
            "tabwrite \\$0-t",
            "tabosc4~ \\$0-t",
            "table \\$0-t 64",
            "namecanvas \\$0-c",
            "tabread~ \\$0-t \\$0-u",
            "tabread4~ \\$0-t",
            "tabwrite~ \\$0-t",
            "tabplay~ \\$0-t",
            "tabsend~ \\$0-t",
            "tabreceive~ \\$0-t",
            "array define -k \\$0-a 8",
            "array define -yrange 0 1 \\$0-a 8",
            "array d \\$0-a",
            "array get \\$0-a 0 4",
            "array size -s \\$0-st \\$0-f",
            "text define -k \\$0-t",
            "text get \\$0-t",
            "bng 15 250 50 0 \\$0-s \\$0-r \\$0-l",
            "tgl 15 0 \\$0-s \\$0-r \\$0-l",
            "toggle 15 0 \\$0-s \\$0-r \\$0-l",
            "nbx 5 14 -1e+37 1e+37 0 0 \\$0-s \\$0-r \\$0-l",
            "hsl 128 15 0 127 0 0 \\$0-s \\$0-r \\$0-l",
            "vsl 15 128 0 127 0 0 \\$0-s \\$0-r \\$0-l",
            "hradio 15 1 0 8 \\$0-s \\$0-r \\$0-l",
            "vradio 15 1 0 8 \\$0-s \\$0-r \\$0-l",
            "vu 15 120 \\$0-r \\$0-l",
            "cnv 15 100 60 \\$0-s \\$0-r \\$0-l",
        ] {
            for m in PD_MODES {
                assert_eq!(warned(obj, m), Vec::<String>::new(), "{} {:?}", obj, m);
            }
        }
    }

    #[test]
    fn hvcc_mode_never_warns() {
        for obj in ["f \\$0", "symbol \\$0-x", "print \\$0-x", "+ \\$0"] {
            assert_eq!(
                warned(obj, CompatMode::Hvcc),
                Vec::<String>::new(),
                "{}",
                obj
            );
        }
    }

    #[test]
    fn a_sub_patch_box_warns_with_the_roots_number() {
        let text = format!(
            "{}#N canvas 0 0 450 300 inner 0;\n#X obj 10 10 f \\$0;\n#X restore 10 10 pd inner;\n",
            C
        );
        let (_, i) = load_patch_file_mode("t.pd", &text, CompatMode::Libpd).expect("loads");
        assert_eq!(i.warnings.len(), 1);
        assert!(
            i.warnings[0]
                .line()
                .starts_with("pdlang: warning: t.pd:3:1: `f $0` "),
            "{}",
            i.warnings[0]
        );
        assert!(i.warnings[0].contains("(`f 1001` here)"));
    }

    /// A box inside an abstraction warns once with its first instance's number; an argument the parent built with
    /// `$0` carries the number into the instance's `$1`, a value there and a name in `[s $1]`.
    #[test]
    fn abstractions_warn_once_per_box_and_carry_zero_through_arguments() {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdtree_dollar_zero_value_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let files = [
            (
                "pzabs.pd",
                format!(
                    "{}#X obj 10 10 f \\$0;\n#X obj 10 40 f \\$1;\n#X obj 10 70 s \\$1;\n#X obj 10 100 f \\$2;\n",
                    C
                ),
            ),
            (
                "root.pd",
                format!(
                    "{}#X obj 10 10 pzabs \\$0-x 7;\n#X obj 10 40 pzabs \\$0-y 8;\n",
                    C
                ),
            ),
        ];
        for (n, t) in &files {
            std::fs::write(d.join(n), t).unwrap();
        }
        let root = d.join("root.pd");
        let abs = d.join("pzabs.pd").display().to_string();
        for m in PD_MODES {
            let (_, i) =
                load_patch_file_mode(root.to_str().unwrap(), &files[1].1, m).expect("loads");
            let w: Vec<String> = i
                .warnings
                .iter()
                .filter(|w| w.contains(TEXT))
                .map(|w| w.line())
                .collect();
            assert_eq!(w.len(), 2, "{:?}", w);
            assert!(
                w[0].starts_with(&format!("pdlang: warning: {}:2:1: `f $0` ", abs)),
                "{}",
                w[0]
            );
            assert!(w[0].contains("(`f 1002` here)"), "{}", w[0]);
            assert!(
                w[1].starts_with(&format!("pdlang: warning: {}:3:1: `f $1` ", abs)),
                "{}",
                w[1]
            );
            assert!(w[1].contains("(`f 1001-x` here)"), "{}", w[1]);
        }
        let (_, i) = load_patch_file_mode(root.to_str().unwrap(), &files[1].1, CompatMode::Hvcc)
            .expect("loads");
        assert!(i.warnings.is_empty(), "{:?}", i.warnings);
        let _ = std::fs::remove_dir_all(&d);
    }
}
