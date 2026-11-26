//! Where the lowering's nodes are in the user's files: [`LoadInfo::places`](super::LoadInfo::places).
//!
//! The loader inlines every abstraction instance as a sub-canvas of one virtual file and flattens it; a node's
//! index then encodes its flattened canvas and its ordinal there (`k * SUB_BASE + ordinal`), which no editor
//! shows. The loader keeps, for every record of the virtual file, the record of the user's file it came from
//! ([`Origin`]); [`build`] maps each node of the loaded patch back through it to its box: the file holding the
//! box, the class atom's line and column, the box text as written, its canvas position, the chain of sub-patch
//! boxes from that file's root canvas and the chain of abstraction instances from the root file.

use super::{CanvasId, ItemKind, PdFile, Role};
use crate::pdparse::{Patch, SUB_BASE};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// An abstraction box an instance was inlined from.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceAt {
    /// The box text as written (`pdg_a 3`).
    pub text: String,
    /// The file holding the box.
    pub file: String,
    /// 1-based line and column of the box's class atom.
    pub line: u32,
    pub col: u32,
}

/// The box of one node of the loaded patch.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The file holding the box (an abstraction's own file for a box inside an instance).
    pub file: String,
    /// The box's ordinal in its canvas.
    pub ordinal: usize,
    /// The class as the lowering sees it (`$` resolved).
    pub class: String,
    /// The creation arguments as the lowering sees them (`$` resolved).
    pub args: Vec<String>,
    /// The box text as written in the file (class and arguments).
    pub text: String,
    /// 1-based line and column of the class atom.
    pub line: u32,
    pub col: u32,
    /// 1-based line and column of each argument atom as written.
    pub args_at: Vec<(u32, u32)>,
    /// The file's line `line`.
    pub source_line: Option<String>,
    pub x: f64,
    pub y: f64,
    /// The sub-patch boxes from the file's root canvas down to the box's canvas (`pd fft-analysis`,
    /// `pd read-windows`); empty for a box of the file's root canvas.
    pub canvas_path: Vec<String>,
    /// The abstraction instances from the root file down to the box's file; empty for a box of the root file.
    pub instances: Vec<InstanceAt>,
}

/// The record of a user file one record of the virtual (inlined) file came from.
#[derive(Debug, Clone)]
pub(crate) struct Origin {
    pub(crate) file: Rc<PdFile>,
    pub(crate) rec: usize,
    pub(crate) chain: Rc<Vec<InstanceAt>>,
}

/// `true` for a record the flattening numbers in file order (`legacy::nested`'s serial): every `#X` record but
/// `connect`, `declare`, `f`, `coords` and `array` (hvcc's reading: `declare` and `f` take no ordinal); not a header.
fn is_serial_record(f: &PdFile, ri: usize) -> bool {
    let r = &f.records[ri];
    !matches!(r.role, Role::Header(_))
        && r.text(0) == Some("#X")
        && !matches!(
            r.text(1),
            Some("connect" | "declare" | "f" | "coords" | "array")
        )
}

/// record index -> (canvas, index into its `items`) for every item of `f`.
fn items_by_record(f: &PdFile) -> HashMap<usize, (CanvasId, usize)> {
    let mut m = HashMap::new();
    for c in &f.canvases {
        for (k, it) in c.items.iter().enumerate() {
            m.insert(it.rec, (c.id, k));
        }
    }
    m
}

/// The text of the sub-patch box closing canvas `c` (`pd inner`: the restore record's words after `x y`).
fn sub_box_text(f: &PdFile, c: CanvasId) -> String {
    let words: Vec<&str> = f.canvases[c]
        .restore
        .map(|ri| {
            f.records[ri]
                .atoms
                .iter()
                .skip(4)
                .map(|t| t.text.as_str())
                .collect()
        })
        .unwrap_or_default();
    words.join(" ")
}

/// The box text of `#X obj` record `ri` as written: its class and arguments.
pub(crate) fn box_text(f: &PdFile, ri: usize) -> String {
    let words: Vec<&str> = f.records[ri]
        .atoms
        .iter()
        .skip(4)
        .map(|t| t.text.as_str())
        .collect();
    words.join(" ")
}

/// The place of every `#X obj` node of `patch` (loaded from the virtual file `vf`) whose box is found:
/// `origin(r)` is the user-file record record `r` of `vf` came from. A node is placed only when its index's
/// ordinal is its box's ordinal in `vf`; a node with no box (one the lowering inserts later) has no place.
pub(crate) fn build(
    patch: &Patch,
    vf: &PdFile,
    origin: impl Fn(usize) -> Option<Origin>,
) -> BTreeMap<usize, Place> {
    let mut out = BTreeMap::new();
    // node index -> record of `vf`
    let serial: Vec<usize> = if patch.nesting.is_empty() {
        Vec::new()
    } else {
        (0..vf.records.len())
            .filter(|&ri| is_serial_record(vf, ri))
            .collect()
    };
    let flat = patch.nesting.is_empty() && vf.canvases.len() == 1;
    if !flat && patch.nesting.is_empty() {
        return out;
    }
    let vf_items = items_by_record(vf);
    let mut cache: HashMap<*const PdFile, HashMap<usize, (CanvasId, usize)>> = HashMap::new();
    for n in &patch.nodes {
        let vrec = if flat {
            match vf.canvases[0].items.get(n.index) {
                Some(it) => it.rec,
                None => continue,
            }
        } else {
            match patch
                .nesting
                .get(&n.index)
                .and_then(|&(_, s)| serial.get(s))
            {
                Some(&r) => r,
                None => continue,
            }
        };
        let Some(&(vc, vk)) = vf_items.get(&vrec) else {
            continue;
        };
        let vit = &vf.canvases[vc].items[vk];
        if vit.ordinal != n.index % SUB_BASE {
            continue;
        }
        let ItemKind::Obj {
            class: Some(vclass),
            args: vargs,
        } = &vit.kind
        else {
            continue;
        };
        let Some(o) = origin(vrec) else {
            continue;
        };
        let f: &PdFile = &o.file;
        let by_rec = cache
            .entry(Rc::as_ptr(&o.file))
            .or_insert_with(|| items_by_record(f));
        let Some(&(c, k)) = by_rec.get(&o.rec) else {
            continue;
        };
        let it = &f.canvases[c].items[k];
        let ItemKind::Obj {
            class: Some(t),
            args,
        } = &it.kind
        else {
            continue;
        };
        let mut path = Vec::new();
        let mut at = c;
        while let Some(parent) = f.canvases[at].parent {
            path.push(sub_box_text(f, at));
            at = parent;
        }
        path.reverse();
        out.insert(
            n.index,
            Place {
                file: f.path.clone(),
                ordinal: it.ordinal,
                class: vclass.text.clone(),
                args: vargs.iter().map(|a| a.text.clone()).collect(),
                text: box_text(f, it.rec),
                line: t.start.line,
                col: t.start.col,
                args_at: args.iter().map(|a| (a.start.line, a.start.col)).collect(),
                source_line: f.source_line(t.start.line).map(str::to_string),
                x: it.x.unwrap_or(0.0),
                y: it.y.unwrap_or(0.0),
                canvas_path: path,
                instances: o.chain.as_ref().clone(),
            },
        );
    }
    out
}
