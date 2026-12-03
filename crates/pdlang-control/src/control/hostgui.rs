//! `-fhost-gui`'s control part (docs/DESIGN-host-gui.md sections 2 and 4): the listed boxes of the patch being
//! lowered, the keep-set of `desugar_gui`'s drop passes, and each listed box's display entry on the run-time queue.
//!
//! The lowering computes the box table from the patch's files (`lower/abi/hostgui.rs`) and hands it to this layer
//! through the build's [`super::HostOpts::gui_boxes`], each entry with its node in the loaded patch. Without the flag
//! the list is empty, so every function here returns nothing and no plan, pass or layout changes.

use crate::control::queue::QGui;
use crate::control::vu::VU_START;
use crate::control::{float_obj_value, host_opts, HashSet, Patch, QSim};

#[cfg(test)]
#[path = "hostgui/hostgui_tests.rs"]
mod hostgui_tests;

/// `PDLANG_BOX_OUT`: the box reports its displayed value to the host.
const BOX_OUT: u32 = 2;

/// One entry of the `-fhost-gui` box table, as the control layer sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuiBox {
    /// The entry's index in the table (`pdlang_box_info`).
    pub index: u32,
    /// The box's node in the loaded patch (the indices `desugar_gui` keeps); `None` when the lowering has none.
    pub node: Option<usize>,
    /// The class's canonical name (`tgl` for a `toggle`).
    pub cls: &'static str,
    /// `PDLANG_BOX_IN` (1) | `PDLANG_BOX_OUT` (2).
    pub flags: u32,
}

/// The listed boxes of the build on this thread: [`super::HostOpts::gui_boxes`] under `-fhost-gui`, none otherwise.
pub(crate) fn listed_gui_boxes() -> std::sync::Arc<Vec<GuiBox>> {
    let o = host_opts();
    if o.host_gui {
        o.gui_boxes
    } else {
        Default::default()
    }
}

/// The nodes of `p` that `desugar_gui`'s drop passes keep under `-fhost-gui` (docs/DESIGN-host-gui.md section 4,
/// "-Wdropped-box and -Wnever-fires under the flag"): every listed box and every node a chain from one reaches. Empty
/// without the flag.
pub(crate) fn gui_keep_set(p: &Patch) -> HashSet<usize> {
    let boxes = listed_gui_boxes();
    let mut keep: HashSet<usize> = HashSet::new();
    let mut todo: Vec<usize> = boxes
        .iter()
        .filter_map(|b| b.node)
        .filter(|n| p.node(*n).is_some())
        .collect();
    while let Some(n) = todo.pop() {
        if keep.insert(n) {
            todo.extend(p.edges.iter().filter(|e| e.src_node == n).map(|e| e.dst_node));
        }
    }
    keep
}

impl<'a> QSim<'a> {
    /// The value cell of listed node `node` that the queue built so far, if any: its own cell, or the cell of the
    /// value object the queue expanded it into (a GUI `desugar_gui` made a `float` / `f`).
    fn gui_value_cell(&self, node: usize) -> Option<u32> {
        if let Some(c) = self.cell_of.get(&node) {
            return Some(*c);
        }
        let mut ks: Vec<usize> = self
            .origin
            .iter()
            .filter(|(k, (o, _))| *o == node && self.cell_of.contains_key(k))
            .map(|(k, _)| *k)
            .collect();
        ks.sort_unstable();
        ks.first().map(|k| self.cell_of[k])
    }

    /// `-fhost-gui`: the display entries of the listed OUT boxes the queue lowers a value of (docs/DESIGN-host-gui.md
    /// section 4), in table order, and the first-call cell; their cells are allocated after every other. A box the
    /// queue reached keeps its value cell; one it never reached (nothing feeds it) gets a cell of its creation value,
    /// which nothing stores into. A listed box of a class whose value is not reported yet (`bng`, `symbolatom`,
    /// `listbox`, the old dials, `knob`) is left out. Without the flag: no entry, no cell.
    pub(in crate::control) fn gui_cells(&mut self) -> (Vec<QGui>, u32) {
        let boxes = listed_gui_boxes();
        let mut out = Vec::new();
        for b in boxes.iter().filter(|b| b.flags & BOX_OUT != 0) {
            let Some(node) = b.node else {
                continue;
            };
            let (cell, nv) = match b.cls {
                "vu" => match self.pd_vu_cell.get(&node) {
                    Some(c) => (*c, 2),
                    None => {
                        let c = self.cells.len() as u32;
                        self.cells.push(VU_START);
                        self.cells.push(VU_START);
                        self.pd_vu_cell.insert(node, c);
                        (c, 2)
                    }
                },
                "hsl" | "vsl" | "nbx" | "hradio" | "vradio" | "floatatom" => {
                    match self.gui_value_cell(node) {
                        Some(c) => (c, 1),
                        None => {
                            let init = self
                                .p
                                .node(node)
                                .and_then(float_obj_value)
                                .unwrap_or(0.0);
                            (self.cell(node, init), 1)
                        }
                    }
                }
                _ => continue,
            };
            let shown = self.cells.len() as u32;
            for k in 0..nv {
                let v = self.cells[(cell + k) as usize];
                self.cells.push(v);
            }
            let ts = self.cells.len() as u32;
            self.cells.push(0.0);
            out.push(QGui {
                index: b.index,
                cell,
                n: nv,
                shown,
                ts,
            });
        }
        if out.is_empty() {
            return (out, 0);
        }
        let first = self.cells.len() as u32;
        self.cells.push(0.0);
        (out, first)
    }
}
