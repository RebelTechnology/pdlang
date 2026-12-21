//! Where the lowering's nodes are in the user's files: [`LoadInfo::places`](super::LoadInfo::places).
//!
//! The loader inlines every abstraction instance as a sub-canvas of one virtual file and flattens it; a node's
//! index then encodes its flattened canvas and its ordinal there (`k * SUB_BASE + ordinal`), which no editor
//! shows. The loader keeps, for every record of the virtual file, the record of the user's file it came from
//! ([`Origin`]); [`build`] maps each node of the loaded patch back through it to its box: the file holding the
//! box, the class atom's line and column, the box text as written, its canvas position, the chain of sub-patch
//! boxes from that file's root canvas and the chain of abstraction instances from the root file.

use super::{boxindex, CanvasId, ItemKind, PdFile, Role};
use crate::pdparse::NodeId;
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
    /// The box's node ordinal in its canvas: its index as `#X connect` and the lowering number it, the records the
    /// reading does not read but the lowering keeps as nodes ([`Place::unread`]) counted.
    pub ordinal: usize,
    /// The class as the lowering sees it (`$` resolved); for a message or atom box, or an unread record, its
    /// selector (`msg`, `floatatom`, `symbolatom`, `listbox`, `scalar`, ...).
    pub class: String,
    /// A record the file's reading does not read (hvcc's: `#X listbox`, `#X scalar`, ...), which the lowering keeps
    /// as a node so that its refusal names it: placed at the record, which is no box of the tree.
    pub unread: bool,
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
            return (c == 0 && k == ordinal && patch.node(NodeId::from_untyped(k)).is_some())
                .then_some(k);
        }
        let s = serial?;
        patch
            .nesting
            .iter()
            .find(|(i, &(_, p))| p == s && (**i).untyped() % SUB_BASE == ordinal)
            .map(|(i, _)| (*i).untyped())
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

/// `true` for record `ri` of `f` that the file's reading does not read but the flattening keeps as a node
/// ([`boxindex::takes_node`] of an [`boxindex::XRecord::Unknown`] record: hvcc's `#X listbox`, `#X scalar`, ...).
fn is_unread_node(f: &PdFile, ri: usize) -> bool {
    let r = &f.records[ri];
    matches!(r.role, Role::Plain)
        && r.canvas.is_some()
        && r.text(0) == Some("#X")
        && r.text(1).is_some_and(|sel| {
            boxindex::x_record(sel, f.reading) == boxindex::XRecord::Unknown
                && boxindex::takes_node(sel, f.reading)
        })
}

/// A file's records the flattening numbers as nodes: the items by record ([`items_by_record`]), and record index ->
/// (canvas, node ordinal there) for each item and unread record ([`is_unread_node`]), counted in file order per
/// canvas. Under Pd's reading every such record is an item and its node ordinal its item ordinal; under hvcc's an
/// unread record holds the index Pd and the lowering give it, so a box after it keeps its `#X connect` number.
struct Nodes {
    items: HashMap<usize, (CanvasId, usize)>,
    ordinals: HashMap<usize, (CanvasId, usize)>,
}

impl Nodes {
    fn of(f: &PdFile) -> Nodes {
        let items = items_by_record(f);
        let mut next: HashMap<CanvasId, usize> = HashMap::new();
        let mut ordinals = HashMap::new();
        for ri in 0..f.records.len() {
            let c = match items.get(&ri) {
                Some(&(c, _)) => c,
                None if is_unread_node(f, ri) => f.records[ri].canvas.expect("in a canvas"),
                None => continue,
            };
            let k = next.entry(c).or_insert(0);
            ordinals.insert(ri, (c, *k));
            *k += 1;
        }
        Nodes { items, ordinals }
    }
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
/// A message or atom box's class is its node's name (`msg`, `floatatom`, ...), its text the box's atoms; so is a
/// record the reading does not read and the lowering keeps as a node ([`Place::unread`]), placed at the record. A
/// node is placed only when its index's ordinal is its record's node ordinal in `vf` ([`Nodes`]); a node with no
/// box (one the lowering inserts later) has no place.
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
    let vf_nodes = Nodes::of(vf);
    // a flat file's node ordinal -> its record
    let flat_recs: HashMap<usize, usize> = vf_nodes
        .ordinals
        .iter()
        .filter(|(_, &(c, _))| c == 0)
        .map(|(&ri, &(_, k))| (k, ri))
        .collect();
    let mut cache: HashMap<*const PdFile, Nodes> = HashMap::new();
    for n in &patch.nodes {
        let vrec = if flat {
            match flat_recs.get(&n.index.untyped()) {
                Some(&r) => r,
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
        if vf_nodes.ordinals.get(&vrec).map(|&(_, k)| k) != Some(n.index.untyped() % SUB_BASE) {
            continue;
        }
        let vit = vf_nodes
            .items
            .get(&vrec)
            .map(|&(vc, vk)| &vf.canvases[vc].items[vk]);
        // An object box's class and arguments; a message or atom box's selector (`msg`, `floatatom`, ...), or an
        // unread record's, the name the lowering gives its node.
        let (vclass, vargs) = match vit.map(|it| &it.kind) {
            Some(ItemKind::Obj {
                class: Some(vclass),
                args: vargs,
            }) => (
                vclass.text.clone(),
                vargs.iter().map(|a| a.text.clone()).collect(),
            ),
            Some(
                ItemKind::Msg { .. }
                | ItemKind::FloatAtom { .. }
                | ItemKind::SymbolAtom { .. }
                | ItemKind::ListBox { .. },
            ) => (n.name.clone(), Vec::new()),
            None if is_unread_node(vf, vrec) => (n.name.clone(), Vec::new()),
            _ => continue,
        };
        let Some(o) = origin(vrec) else {
            continue;
        };
        let f: &PdFile = &o.file;
        let nodes = cache
            .entry(Rc::as_ptr(&o.file))
            .or_insert_with(|| Nodes::of(f));
        let Some(&(c, ordinal)) = nodes.ordinals.get(&o.rec) else {
            continue;
        };
        let it = nodes
            .items
            .get(&o.rec)
            .map(|&(c, k)| &f.canvases[c].items[k]);
        let unread = it.is_none();
        let rec = &f.records[o.rec];
        // An unread `#X listbox` is an atom box saved with its position; any other unread record (`#X scalar`,
        // `#X xlabel`, ...) has none and is placed at its selector.
        let positioned = !unread || rec.text(1) == Some("listbox");
        let num = |i: usize| {
            rec.text(i)
                .filter(|_| positioned)
                .and_then(|t| t.parse::<f64>().ok())
        };
        // The atom the box is placed at: an object's class atom, a message or atom box's first atom after its
        // position (its selector when it has none), an unread record's selector.
        let (t, args) = match it.map(|it| &it.kind) {
            Some(ItemKind::Obj {
                class: Some(t),
                args,
            }) => (t, args.as_slice()),
            Some(
                ItemKind::Msg { .. }
                | ItemKind::FloatAtom { .. }
                | ItemKind::SymbolAtom { .. }
                | ItemKind::ListBox { .. },
            )
            | None => match rec
                .atoms
                .get(4)
                .filter(|_| positioned)
                .or_else(|| rec.atoms.get(1))
            {
                Some(t) => (t, &[][..]),
                None => continue,
            },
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
            n.index.untyped(),
            Place {
                file: f.path.clone(),
                ordinal,
                class: vclass,
                unread,
                args: vargs,
                text: box_text(f, o.rec),
                line: t.start.line,
                col: t.start.col,
                args_at: args.iter().map(|a| (a.start.line, a.start.col)).collect(),
                source_line: f.source_line(t.start.line).map(str::to_string),
                x: it.map_or(num(2), |it| it.x).unwrap_or(0.0),
                y: it.map_or(num(3), |it| it.y).unwrap_or(0.0),
                canvas_path: path,
                instances: o.chain.as_ref().clone(),
            },
        );
    }
    out
}
