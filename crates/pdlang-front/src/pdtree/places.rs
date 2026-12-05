//! Where the lowering's nodes are in the user's files: [`LoadInfo::places`](super::LoadInfo::places).
//!
//! The loader inlines every abstraction instance as a sub-canvas of one virtual file and flattens it; a node's
//! index then encodes its flattened canvas and its ordinal there (`k * SUB_BASE + ordinal`), which no editor
//! shows. The loader keeps, for every record of the virtual file, the record of the user's file it came from
//! ([`Origin`]); [`build`] maps each node of the loaded patch back through it to its box: the file holding the
//! box, the class atom's line and column, the box text as written, its canvas position, the chain of sub-patch
//! boxes from that file's root canvas and the chain of abstraction instances from the root file.

use super::{boxindex, CanvasId, ItemKind, PdFile, Role};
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
    /// The class as the lowering sees it (`$` resolved); for a message or atom box its selector (`msg`,
    /// `floatatom`, `symbolatom`, `listbox`).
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

/// One box of a loaded patch, by its index path ([`Place::pd_boxes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct BoxAt {
    /// The box's index path from the root canvas (docs/DESIGN-parser.md 2.22, "A box's id path"): `[7, 3]` is box 3
    /// of the canvas whose box is root box 7 (a `[pd ...]`, a graph or an abstraction instance's `#X obj`). Each
    /// index is the box's index in the user's file that holds it (its `#X connect` number).
    pub id: Vec<usize>,
    /// The selector of the box's record in the loaded (inlined) file: `obj`, `msg`, `floatatom`, `symbolatom`,
    /// `listbox`, `text`, `scalar`, or `restore` for a sub-canvas (an abstraction instance's box included).
    pub selector: String,
    /// An `#X obj` box's class as the loader resolved it (`$` resolved); `None` for an empty box or another record.
    pub class: Option<String>,
    /// Where the box's node is in the loaded patch ([`BoxAt::node`]): the box's canvas in the loaded (inlined)
    /// file, its position among that canvas's items, its ordinal there, and the position of its record among the
    /// file's records that take a node (`None` for a record that takes none).
    pub(crate) at: (CanvasId, usize, usize, Option<usize>),
}

impl BoxAt {
    /// The index of the box's node in `patch`, the patch the same load made (its flat numbering, or the file-order
    /// position its `nesting` records, as [`build`] places nodes), or `None` for a box the lowering has no node of
    /// (a sub-canvas's `restore`, a record no node is made from).
    pub fn node(&self, patch: &Patch) -> Option<usize> {
        let (c, k, ordinal, serial) = self.at;
        if patch.nesting.is_empty() {
            return (c == 0 && k == ordinal && patch.node(k).is_some()).then_some(k);
        }
        let s = serial?;
        patch
            .nesting
            .iter()
            .find(|(i, &(_, p))| p == s && **i % SUB_BASE == ordinal)
            .map(|(i, _)| *i)
    }
}

impl Place {
    /// Every box of the patch `path` (text `text`, the `-I` dirs `include`) as the pd modes load it (Pd's reading
    /// and class lookup, every user abstraction instance inlined), depth first in file order: a canvas's boxes in
    /// index order, each sub-canvas's boxes right after its own box. It loads the patch again (the same expansion
    /// as `load_patch_file_include` in `libpd` / `pdlang` mode), so only a build that asks for the box list pays it.
    pub fn pd_boxes(
        path: &str,
        text: &str,
        include: &[String],
    ) -> Result<Vec<BoxAt>, super::LoadError> {
        let text = super::pd_page_restores(text);
        let root = Rc::new(PdFile::parse_for(path, &text, true));
        let dir = std::path::Path::new(path)
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_default();
        let mut ex = super::Expander {
            counter: 1000,
            root_dir: dir.clone(),
            global: include
                .iter()
                .map(std::path::PathBuf::from)
                .filter(|d| d.is_dir())
                .collect(),
            search: vec![dir],
            stack: vec![super::canon(std::path::Path::new(path))],
            errs: Vec::new(),
            info: super::LoadInfo::default(),
            argdep: None,
            first_abs: None,
            builtin_first: true,
            chain: Rc::new(Vec::new()),
            zero_args: Vec::new(),
            zero_warned: Default::default(),
        };
        let mut origins: Vec<(usize, Origin)> = Vec::new();
        let virt = ex.expand(&root, &[], true, &mut origins);
        if !ex.errs.is_empty() {
            return Err(super::LoadError::Refused(ex.errs));
        }
        let mut out = Vec::new();
        match virt {
            None => {
                let none = Rc::new(Vec::new());
                walk_boxes(
                    &root,
                    0,
                    &mut Vec::new(),
                    &mut out,
                    &mut HashMap::new(),
                    &|ri| {
                        Some(Origin {
                            file: root.clone(),
                            rec: ri,
                            chain: none.clone(),
                        })
                    },
                );
            }
            Some(virt) => {
                let by_offset: HashMap<usize, Origin> = origins.into_iter().collect();
                let vf = PdFile::parse_for(path, &virt, true);
                walk_boxes(
                    &vf,
                    0,
                    &mut Vec::new(),
                    &mut out,
                    &mut HashMap::new(),
                    &|ri| by_offset.get(&vf.records[ri].start.offset).cloned(),
                );
            }
        }
        Ok(out)
    }
}

/// The boxes of canvas `c` of the loaded file `vf` and of its sub-canvases into `out` ([`Place::pd_boxes`]): each
/// box's index is its own record's in the user's file it came from (`origin`), `path` the indices down to `c`. A
/// record with no origin (none is expected) is left out with its sub-canvas.
fn walk_boxes(
    vf: &PdFile,
    c: CanvasId,
    path: &mut Vec<usize>,
    out: &mut Vec<BoxAt>,
    cache: &mut HashMap<*const PdFile, HashMap<usize, (CanvasId, usize)>>,
    origin: &dyn Fn(usize) -> Option<Origin>,
) {
    let serial: HashMap<usize, usize> = (0..vf.records.len())
        .filter(|&ri| is_serial_record(vf, ri))
        .zip(0..)
        .collect();
    walk_canvas(vf, c, path, out, cache, origin, &serial);
}

/// [`walk_boxes`] of canvas `c`; `serial` is each node-taking record's position among `vf`'s.
fn walk_canvas(
    vf: &PdFile,
    c: CanvasId,
    path: &mut Vec<usize>,
    out: &mut Vec<BoxAt>,
    cache: &mut HashMap<*const PdFile, HashMap<usize, (CanvasId, usize)>>,
    origin: &dyn Fn(usize) -> Option<Origin>,
    serial: &HashMap<usize, usize>,
) {
    for (k, it) in vf.canvases[c].items.iter().enumerate() {
        let Some(o) = origin(it.rec) else {
            continue;
        };
        let f: &PdFile = &o.file;
        let by_rec = cache
            .entry(Rc::as_ptr(&o.file))
            .or_insert_with(|| items_by_record(f));
        let Some(&(uc, uk)) = by_rec.get(&o.rec) else {
            continue;
        };
        path.push(f.canvases[uc].items[uk].ordinal);
        let class = match &it.kind {
            ItemKind::Obj { class, .. } => class.as_ref().map(|t| t.text.clone()),
            _ => None,
        };
        out.push(BoxAt {
            id: path.clone(),
            selector: vf.records[it.rec].text(1).unwrap_or("").to_string(),
            class,
            at: (c, k, it.ordinal, serial.get(&it.rec).copied()),
        });
        if let ItemKind::Sub(child) = it.kind {
            walk_canvas(vf, child, path, out, cache, origin, serial);
        }
        path.pop();
    }
}

/// The record of a user file one record of the virtual (inlined) file came from.
#[derive(Debug, Clone)]
pub(crate) struct Origin {
    pub(crate) file: Rc<PdFile>,
    pub(crate) rec: usize,
    pub(crate) chain: Rc<Vec<InstanceAt>>,
}

/// `true` for a record the flattening numbers in file order (`legacy::nested`'s serial): an `#X` record that takes a
/// node in the file's reading ([`boxindex::takes_node`]); not a header.
fn is_serial_record(f: &PdFile, ri: usize) -> bool {
    let r = &f.records[ri];
    !matches!(r.role, Role::Header(_))
        && r.text(0) == Some("#X")
        && r.text(1)
            .is_none_or(|sel| boxindex::takes_node(sel, f.reading))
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

/// The place of every `#X obj`, `#X msg`, `#X floatatom`, `#X symbolatom` and `#X listbox` node of `patch` (loaded
/// from the virtual file `vf`) whose box is found: `origin(r)` is the user-file record record `r` of `vf` came from.
/// A message or atom box's class is its node's name (`msg`, `floatatom`, ...), its text the box's atoms. A node is
/// placed only when its index's ordinal is its box's ordinal in `vf`; a node with no box (one the lowering inserts
/// later) has no place.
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
        // An object box's class and arguments; a message or atom box's selector (`msg`, `floatatom`, ...), the name
        // the lowering gives its node.
        let (vclass, vargs) = match &vit.kind {
            ItemKind::Obj {
                class: Some(vclass),
                args: vargs,
            } => (
                vclass.text.clone(),
                vargs.iter().map(|a| a.text.clone()).collect(),
            ),
            ItemKind::Msg { .. }
            | ItemKind::FloatAtom { .. }
            | ItemKind::SymbolAtom { .. }
            | ItemKind::ListBox { .. } => (n.name.clone(), Vec::new()),
            _ => continue,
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
        // The atom the box is placed at: an object's class atom, a message or atom box's first atom after its
        // position (its selector when it has none).
        let (t, args) = match &it.kind {
            ItemKind::Obj {
                class: Some(t),
                args,
            } => (t, args.as_slice()),
            ItemKind::Msg { .. }
            | ItemKind::FloatAtom { .. }
            | ItemKind::SymbolAtom { .. }
            | ItemKind::ListBox { .. } => {
                let atoms = &f.records[it.rec].atoms;
                match atoms.get(4).or_else(|| atoms.get(1)) {
                    Some(t) => (t, &[][..]),
                    None => continue,
                }
            }
            _ => continue,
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
                class: vclass,
                args: vargs,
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
