//! hvcc's per-graph signal order for the delay family and `snapshot~` (`HvGraphs`).

use super::pdparse;
use super::{DelayPlan, Patch};
use pdlang_control::control::warn;
use pdlang_front::compat::OrderRules;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;

/// The `id` of [`HvGraphs::before`]'s failures of the model itself (not a shape it refuses).
const HV_ORDER_INTERNAL: &str = "SIGNAL_ORDER_INTERNAL";

// ---- hvcc's per-graph signal order for the delay family ----------
//
// hvcc orders each GRAPH on its own:
// for every LEAF (no outlet connection inside its graph) in the graph's object-dict order, the
// depth-first parent order, each object once. A sub-canvas / abstraction instance is ONE object
// of its parent whose body runs contiguously at its place. The dict order is
// pd2hv's ordinal order, except that reduce appends every REPLACED object's replacements at
// the end: kept = graphs (lib/pd classes, sub-canvases, abstractions) and the IR lets;
// replaced = dac~ / adc~ and the HLang binops.

/// One read or write of a delay line, in hvcc's order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum DelOp {
    /// A `delread~` / `vd~` / `delread4~` node.
    Read(usize),
    /// A table (index into `DelayPlan::tables`): its `delwrite~`.
    Write(usize),
}

/// The order classes the delay order model does not cover (a patch with one AND a delay
/// line inside a sub-patch is refused).
pub(super) const HV_SEQ_OTHER_ORDER: &[&str] = &[
    // pd2hv's `__expr~` IR objects (one per expression, in place).
    "expr~",
    "s~",
    "send~",
    "r~",
    "receive~",
    "throw~",
    "catch~",
    "tabwrite~",
    "tabread~",
    "tabread4~",
    "tabosc4~",
    "tabplay~",
    "tabreceive~",
    "tabsend~",
];

/// The signal table objects of [`HV_SEQ_OTHER_ORDER`] that hvcc mode lowers beside a delay line inside a signal
/// sub-patch (`DelayPlan::build_hv_mode`): each touches only its table, the delay-line objects only their lines, so
/// the two orders meet only where a signal path joins them.
pub(super) const HV_TABLE_ORDER: &[&str] = &["tabwrite~", "tabread~", "tabread4~"];

/// Pd classes hvcc REPLACES in reduce (re-added at the end of their graph's dict):
/// `dac~` / `adc~` (HLangDac / HLangAdc) and the HLang binops.
const HV_REPLACED: &[&str] = &[
    "dac~", "adc~", "+~", "-~", "*~", "/~", "max~", "min~", "pow~",
];

/// Pd `~` classes that are `libs/pd/<class>.pd` graphs (pd2hv: KEPT in place), from the
/// directory listing of mainline hvcc `interpreters/pd2hv/libs/pd/`.
const HV_KEPT_LIB: &[&str] = &[
    "abs~",
    "biquad~",
    "bp~",
    "clip~",
    "cos~",
    "cpole~",
    "czero_rev~",
    "czero~",
    "dbtopow~",
    "dbtorms~",
    "delread4~",
    "delread~",
    "delwrite~",
    "env~",
    "exp~",
    "ftom~",
    "hip~",
    "line~",
    "lop~",
    "mtof~",
    "noise~",
    "osc~",
    "phasor~",
    "powtodb~",
    "q8_rsqrt~",
    "q8_sqrt~",
    "rmstodb~",
    "rpole~",
    "rsqrt~",
    "rzero_rev~",
    "rzero~",
    "samphold~",
    "samplerate~",
    "sig~",
    "snapshot~",
    "sqrt~",
    "tabosc4~",
    "tabplay~",
    "tabread4~",
    "tabread~",
    "tabwrite~",
    "threshold~",
    "vcf~",
    "vd~",
    "wrap~",
];

/// One object of an hvcc graph as pdlang's flattened patch holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum HvItem {
    Node(usize),
    Graph(usize),
}

/// The words a refusal of [`HvGraphs::before`] uses for the objects it orders. The texts name no tracking id;
/// the plan items behind each limit are given beside each set of words.
struct HvWhat {
    /// "on the path of <path>", "ends a path through <path> inside a signal sub-patch"
    path: &'static str,
    /// "(<pair>) are first reached from the same leaf"
    pair: &'static str,
    /// "(<one>) is reached from no leaf"
    one: &'static str,
}

/// The nested-graph delay-line order.
const HV_WHAT_DELAY: HvWhat = HvWhat {
    path: "a delay-line read / write",
    pair: "a delay-line read and write in a signal sub-patch",
    one: "a delay-line read / write in a signal sub-patch",
};

/// The nested-graph run-time-queue `snapshot~` order.
const HV_WHAT_SNAP: HvWhat = HvWhat {
    path: "a run-time-queue `snapshot~`",
    pair: "two run-time-queue `snapshot~`s in nested graphs",
    one: "a run-time-queue `snapshot~` in nested graphs",
};

/// The words for an hvcc-mode `tabwrite~` and its readers.
const HV_WHAT_TABLE: HvWhat = HvWhat {
    path: "a written table's `tabwrite~` and reader",
    pair: "a `tabwrite~` and a reader of its table",
    one: "a `tabwrite~` or a reader of its table",
};

/// The order of a signal receive / catch against a send / throw of its name in another graph.
const HV_WHAT_BUS: HvWhat = HvWhat {
    path: "a signal send / receive",
    pair: "a signal receive and a send of its name",
    one: "a signal receive or a send of its name",
};

/// The order of `dac~` adds into a shared output buffer.
const HV_WHAT_DAC: HvWhat = HvWhat {
    path: "a `dac~` that adds into a shared output buffer",
    pair: "two `dac~`s adding into one output buffer",
    one: "a `dac~` adding into a shared output buffer",
};

/// The canvas tree of an S5-flattened patch (`Patch::canvases`) and the per-graph order queries.
pub(super) struct HvGraphs<'p> {
    patch: &'p Patch,
    /// Model each sub-canvas's CONTROL outlet (`Patch::hv_outlets`, dropped by the splice) as
    /// the `__outlet` leaf hvcc keeps at its ordinal; an edge leaving a graph is then always
    /// explained by such an outlet (or a kept signal let), so the "spliced outlet" refusal does not
    /// arise. `false` (the delay-line caller): control outlets not modelled.
    lets: bool,
    what: &'static HvWhat,
}

impl<'p> HvGraphs<'p> {
    pub(super) fn delay(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: false,
            what: &HV_WHAT_DELAY,
        }
    }
    pub(super) fn snap(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: true,
            what: &HV_WHAT_SNAP,
        }
    }
    /// The order of the `__add~f` objects of several `dac~`s (quotes
    /// `crates/pdlang-codegen/testdata/dac/hvcc_quotes84.txt`): the snapshot~ model (control outlets
    /// modelled), with the dac~ words.
    pub(super) fn dac(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: true,
            what: &HV_WHAT_DAC,
        }
    }
    /// The order of an hvcc-mode `tabwrite~` and its table's readers (the delay-line model:
    /// control outlets not modelled). The writer and its readers may each be inside a signal sub-patch: the query
    /// compares them in their nearest common graph, where a sub-graph runs contiguously at its place.
    pub(super) fn table(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: false,
            what: &HV_WHAT_TABLE,
        }
    }
    /// The order of a signal receive's `__varread~f` against the `__varwrite~f` of a send of its name in another
    /// graph (`SendRecvPlan::cross_graph_read`): the delay-line model (control outlets not modelled), with the bus
    /// words.
    pub(super) fn bus(patch: &'p Patch) -> Self {
        HvGraphs {
            patch,
            lets: false,
            what: &HV_WHAT_BUS,
        }
    }
    fn canvas_of(&self, node: usize) -> usize {
        node / pdparse::SUB_BASE
    }
    /// The canvas tree: S5's `canvases` for the delay model, the tree of either flattening for the
    /// snapshot~ model (`Patch::hv_tree`).
    fn tree(&self) -> &'p std::collections::BTreeMap<usize, (usize, usize)> {
        if self.lets {
            &self.patch.hv_tree
        } else {
            &self.patch.canvases
        }
    }
    fn parent(&self, c: usize) -> Option<usize> {
        self.tree().get(&c).map(|p| p.0)
    }
    /// Canvas ids from `c` up to the root (0).
    fn chain(&self, c: usize) -> Vec<usize> {
        let mut v = vec![c];
        let mut x = c;
        while let Some(p) = self.parent(x) {
            v.push(p);
            x = p;
        }
        v
    }
    /// The item of graph `g` that holds `node` (None: `node` is not inside `g`).
    fn rep(&self, g: usize, node: usize) -> Option<HvItem> {
        let mut c = self.canvas_of(node);
        if c == g {
            return Some(HvItem::Node(node));
        }
        loop {
            let p = self.parent(c)?;
            if p == g {
                return Some(HvItem::Graph(c));
            }
            c = p;
        }
    }
    fn ordinal(&self, g: usize, it: HvItem) -> usize {
        match it {
            HvItem::Node(n) => n - g * pdparse::SUB_BASE,
            HvItem::Graph(c) => self.tree().get(&c).map(|p| p.1).unwrap_or(usize::MAX),
        }
    }
    /// hvcc's verdict for two objects `x`, `y` (node indices, x != y): does `x` run before `y`
    /// in the frame? `Err` where hvcc's order is not proven by the model (refused).
    pub(super) fn before(&self, x: usize, y: usize) -> Result<bool, Diag> {
        use std::collections::{BTreeSet, HashMap};
        let cx = self.chain(self.canvas_of(x));
        let cy = self.chain(self.canvas_of(y));
        let internal = |t: String| Diag::from(t).id(HV_ORDER_INTERNAL);
        let g = *cx
            .iter()
            .find(|c| cy.contains(c))
            .ok_or_else(|| internal("no common canvas (internal)".into()))?;
        let a = self
            .rep(g, x)
            .ok_or_else(|| internal("internal: no item for x".into()))?;
        let b = self
            .rep(g, y)
            .ok_or_else(|| internal("internal: no item for y".into()))?;
        if a == b {
            return Err(internal(format!(
                "internal: nodes {} and {} share an item",
                x, y
            )));
        }
        // The graph's connections between its items, and the items with an edge leaving the graph
        // that is not a kept signal let (a spliced control outlet: hvcc's leaf is the outlet object,
        // whose place the flattening lost).
        let mut preds: HashMap<HvItem, BTreeSet<HvItem>> = HashMap::new();
        let mut has_out: BTreeSet<HvItem> = BTreeSet::new();
        let mut ext: BTreeSet<HvItem> = BTreeSet::new();
        let mut items: BTreeSet<HvItem> = BTreeSet::new();
        for n in &self.patch.nodes {
            if n.kind == pdparse::NodeKind::Placeholder && n.name == "restore" {
                continue;
            }
            if let Some(it) = self.rep(g, n.index.untyped()) {
                items.insert(it);
            }
        }
        // The modelled control outlets (kept `__outlet` leaves) and the edges into them.
        let mut outs: BTreeSet<usize> = BTreeSet::new();
        if self.lets {
            for (o, srcs) in &self.patch.hv_outlets {
                let d = match self.rep(g, (*o).untyped()) {
                    Some(d) => d,
                    None => continue,
                };
                items.insert(d);
                if let HvItem::Node(n) = d {
                    outs.insert(n);
                }
                for s in srcs {
                    if let Some(s) = self.rep(g, (*s).untyped()) {
                        if s != d {
                            preds.entry(d).or_default().insert(s);
                            has_out.insert(s);
                        }
                    }
                }
            }
        }
        for e in &self.patch.edges {
            let s = self.rep(g, e.src_node.untyped());
            let d = self.rep(g, e.dst_node.untyped());
            match (s, d) {
                (Some(s), Some(d)) if s != d => {
                    preds.entry(d).or_default().insert(s);
                    has_out.insert(s);
                }
                // With the outlets modelled, an edge leaving `g` is a spliced outlet's (already an
                // edge into its `__outlet` above) or a kept signal let's.
                (Some(_), None) if self.lets => {}
                (Some(s), None) => {
                    let let_out = match s {
                        HvItem::Node(sn) => self
                            .patch
                            .node(NodeId::from_untyped(sn))
                            .map(|n| pdparse::is_sig_let(&n.name))
                            .unwrap_or(false),
                        HvItem::Graph(_) => false,
                    };
                    if !let_out {
                        ext.insert(s);
                    }
                }
                _ => {}
            }
        }
        let closure = |it: HvItem| -> BTreeSet<HvItem> {
            let mut seen: BTreeSet<HvItem> = BTreeSet::new();
            let mut st = vec![it];
            seen.insert(it);
            while let Some(z) = st.pop() {
                for p in preds.get(&z).into_iter().flatten() {
                    if seen.insert(*p) {
                        st.push(*p);
                    }
                }
            }
            seen
        };
        let ca = closure(a);
        let cb = closure(b);
        if cb.contains(&a) {
            return Ok(true);
        }
        if ca.contains(&b) {
            return Ok(false);
        }
        let name = |it: HvItem| -> String {
            match it {
                HvItem::Node(n) => self
                    .patch
                    .node(NodeId::from_untyped(n))
                    .map(|n| n.name.clone())
                    .unwrap_or_default(),
                HvItem::Graph(c) => format!("sub-canvas {}", c),
            }
        };
        // Leaves in hvcc's dict order: kept ones by ordinal, then (hvcc mode) the `__varwrite~f` of the graph's
        // connected signal sends in `remap_send_receive`'s order, then the replaced ones by ordinal.
        let remap = if self.patch.compat.rules().order_rules() == OrderRules::Pd {
            Vec::new()
        } else {
            hv_remap_order(self.patch)
        };
        let mut leaves: Vec<(u8, usize, HvItem)> = Vec::new();
        for it in items.iter().copied() {
            let cl = closure(it);
            let relevant = cl.contains(&a) || cl.contains(&b);
            if ext.contains(&it) && relevant {
                return Err(diag!(
                    "`{}` inside the sub-patch sends a message out of it on the path of {}: hvcc's \
                     leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang \
                     does not model",
                    name(it),
                    self.what.path
                ));
            }
            if has_out.contains(&it) {
                continue;
            }
            let rank: u8 = match it {
                HvItem::Graph(_) => 0,
                // A modelled control outlet is hvcc's kept `__outlet`.
                HvItem::Node(n) if outs.contains(&n) => 0,
                // A connected signal send is removed by `remap_send_receive`, which `add_object`s its
                // `__varwrite~f` (a leaf) at the end of the send's graph: after the kept objects, before the
                // objects reduce re-adds, the sends of the graph in remap order.
                HvItem::Node(n) if remap.contains(&n) => {
                    let k = remap.iter().position(|x| *x == n).unwrap_or(usize::MAX);
                    leaves.push((1, k, it));
                    continue;
                }
                HvItem::Node(n) => {
                    let nm = self
                        .patch
                        .node(NodeId::from_untyped(n))
                        .map(|n| n.name.as_str())
                        .unwrap_or("");
                    if HV_REPLACED.contains(&nm) {
                        2
                    } else if HV_KEPT_LIB.contains(&nm) || pdparse::is_sig_let(nm) {
                        0
                    } else if relevant {
                        return Err(diag!(
                            "`{}` ends a path through {} inside a signal sub-patch: whether hvcc \
                             keeps it in place or re-adds it at the end of its graph (reduce) is \
                             not modelled",
                            nm,
                            self.what.path
                        )
                        .code(Code::HvccGraph));
                    } else {
                        continue;
                    }
                }
            };
            leaves.push((rank, self.ordinal(g, it), it));
        }
        leaves.sort();
        let first = |it: HvItem| leaves.iter().position(|l| closure(l.2).contains(&it));
        match (first(a), first(b)) {
            (Some(fa), Some(fb)) if fa < fb => Ok(true),
            (Some(fa), Some(fb)) if fa > fb => Ok(false),
            (Some(_), Some(_)) => Err(diag!(
                "`{}` and `{}` ({}) are first reached from the same leaf: their order depends on \
                 hvcc's connection order there, which is not modelled",
                name(a),
                name(b),
                self.what.pair
            )),
            _ => Err(diag!(
                "`{}` or `{}` ({}) is reached from no leaf of its graph: hvcc's signal order for it \
                 is not modelled",
                name(a),
                name(b),
                self.what.one
            )),
        }
    }

    /// Does hvcc run the `__varread~f` of `r~` node `r` BEFORE the
    /// `__varwrite~f` of `s~` node `s` (both in ONE sub-canvas `g`)? Quotes
    /// `crates/pdlang-codegen/testdata/fm7/hvcc_quotes.txt`: remap_send_receive
    /// [R5] (before reduce [R4]) removes the s~ / r~ and add_object's the var objects at the END of `g`'s dict
    /// [R8]: after every kept object ([R9]: graphs, IR objects incl. `outlet~` [R13]), before every object reduce
    /// replaces (dac~ / adc~ / the HLang binops, [R9]). Leaves in dict order, parents depth-first [R10]-[R12]; the
    /// varread is a root, so it is placed by the first leaf whose parents reach it. Hence: read first iff the
    /// write's own input chain reaches the read, or a KEPT leaf of `g` does; write first iff only REPLACED leaves
    /// reach it. `vars` are the connected sends of `g` in remap order (`s` among them): the `__varwrite~f` of one
    /// listed before `s` is a leaf before `s`'s (it places the read first, as a kept leaf does), one listed after `s`
    /// a leaf after it (as a replaced leaf). Any other relevant leaf (a class whose kept / replaced status is not
    /// modelled, an edge leaving `g` that is not a kept signal let) or no leaf at all: `Err` (refused with its cause).
    pub(super) fn var_read_first(&self, s: usize, r: usize, vars: &[usize]) -> Result<bool, Diag> {
        use std::collections::{BTreeSet, HashMap};
        let g = self.canvas_of(s);
        if self.canvas_of(r) != g {
            return Err("internal: s~ and r~ in different graphs".into());
        }
        let mut preds: HashMap<HvItem, BTreeSet<HvItem>> = HashMap::new();
        let mut has_out: BTreeSet<HvItem> = BTreeSet::new();
        let mut ext: BTreeSet<HvItem> = BTreeSet::new();
        let mut items: BTreeSet<HvItem> = BTreeSet::new();
        for n in &self.patch.nodes {
            if n.kind == pdparse::NodeKind::Placeholder && n.name == "restore" {
                continue;
            }
            if let Some(it) = self.rep(g, n.index.untyped()) {
                items.insert(it);
            }
        }
        for e in &self.patch.edges {
            match (
                self.rep(g, e.src_node.untyped()),
                self.rep(g, e.dst_node.untyped()),
            ) {
                (Some(a), Some(b)) if a != b => {
                    preds.entry(b).or_default().insert(a);
                    has_out.insert(a);
                }
                (Some(a), None) => {
                    let let_out = match a {
                        HvItem::Node(sn) => self
                            .patch
                            .node(NodeId::from_untyped(sn))
                            .map(|n| pdparse::is_sig_let(&n.name))
                            .unwrap_or(false),
                        HvItem::Graph(_) => false,
                    };
                    if !let_out {
                        ext.insert(a);
                    }
                }
                _ => {}
            }
        }
        let closure = |it: HvItem| -> BTreeSet<HvItem> {
            let mut seen: BTreeSet<HvItem> = BTreeSet::new();
            let mut st = vec![it];
            seen.insert(it);
            while let Some(z) = st.pop() {
                for p in preds.get(&z).into_iter().flatten() {
                    if seen.insert(*p) {
                        st.push(*p);
                    }
                }
            }
            seen
        };
        let (rd, wr) = (HvItem::Node(r), HvItem::Node(s));
        if closure(wr).contains(&rd) {
            return Ok(true); // the write's input chain pulls the read first ([R11])
        }
        let (mut kept, mut replaced) = (false, false);
        for it in items.iter().copied() {
            if it == wr || !closure(it).contains(&rd) {
                continue;
            }
            let nm = match it {
                HvItem::Node(n) => self
                    .patch
                    .node(NodeId::from_untyped(n))
                    .map(|n| n.name.clone())
                    .unwrap_or_default(),
                HvItem::Graph(c) => format!("sub-canvas {}", c),
            };
            if ext.contains(&it) {
                return Err(diag!(
                    "`{}` inside the sub-patch sends a message out of it on the path of a signal `r~`: hvcc's \
                     leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang does not \
                     model",
                    nm
                ));
            }
            if has_out.contains(&it) {
                continue;
            }
            let var_pos = |n: usize| vars.iter().position(|v| *v == n);
            match it {
                HvItem::Graph(_) => kept = true,
                HvItem::Node(n) if var_pos(n).is_some() => {
                    if var_pos(n) < var_pos(s) {
                        kept = true
                    } else {
                        replaced = true
                    }
                }
                HvItem::Node(_) if HV_REPLACED.contains(&nm.as_str()) => replaced = true,
                HvItem::Node(_) if HV_KEPT_LIB.contains(&nm.as_str()) || pdparse::is_sig_let(&nm) => {
                    kept = true
                }
                HvItem::Node(_) => {
                    return Err(diag!(
                        "`{}` ends a path from a signal `r~` inside a signal sub-patch: whether hvcc keeps it in \
                         place or re-adds it at the end of its graph (reduce) is not modelled",
                        nm
                    )
                    .code(Code::HvccGraph))
                }
            }
        }
        match (kept, replaced) {
            (true, _) => Ok(true),
            (false, true) => Ok(false),
            (false, false) => Err(
                "a signal `r~` inside a signal sub-patch is reached from no leaf of its graph: hvcc's signal \
                 order for it is not modelled"
                    .into(),
            ),
        }
    }

    /// Which LEAVES of `rd`'s graph reach the `__varread~f` of the signal
    /// receive / catch node `rd` through their parent order, by the class that decides where hvcc places them in the
    /// graph's dict: a KEPT leaf (a graph such as `delwrite~`, a kept IR object, a signal let) comes before every var
    /// leaf, the VAR leaves (`__varwrite~f` of the connected sends `sends`, remap order) come next, a REPLACED leaf
    /// (dac~, the HLang binops) last. `rd` is a root of the signal order, so it is placed at the first leaf (in dict
    /// order) whose parents reach it. A leaf the model does not classify (an object that ends a path from `rd` and is
    /// neither a kept class, a replaced class nor a connected send), or one with an edge leaving the graph that is not a
    /// signal let, is `Err` with its cause. The caller turns the result into the read's kind.
    pub(super) fn var_reach(&self, rd: usize, sends: &[usize]) -> Result<VarReach, Diag> {
        use std::collections::{BTreeSet, HashMap};
        let g = self.canvas_of(rd);
        let mut preds: HashMap<HvItem, BTreeSet<HvItem>> = HashMap::new();
        let mut has_out: BTreeSet<HvItem> = BTreeSet::new();
        let mut ext: BTreeSet<HvItem> = BTreeSet::new();
        let mut items: BTreeSet<HvItem> = BTreeSet::new();
        for n in &self.patch.nodes {
            if n.kind == pdparse::NodeKind::Placeholder && n.name == "restore" {
                continue;
            }
            if let Some(it) = self.rep(g, n.index.untyped()) {
                items.insert(it);
            }
        }
        for e in &self.patch.edges {
            match (
                self.rep(g, e.src_node.untyped()),
                self.rep(g, e.dst_node.untyped()),
            ) {
                (Some(a), Some(b)) if a != b => {
                    preds.entry(b).or_default().insert(a);
                    has_out.insert(a);
                }
                (Some(a), None) => {
                    let let_out = match a {
                        HvItem::Node(sn) => self
                            .patch
                            .node(NodeId::from_untyped(sn))
                            .map(|n| pdparse::is_sig_let(&n.name))
                            .unwrap_or(false),
                        HvItem::Graph(_) => false,
                    };
                    if !let_out {
                        ext.insert(a);
                    }
                }
                _ => {}
            }
        }
        let closure = |it: HvItem| -> BTreeSet<HvItem> {
            let mut seen: BTreeSet<HvItem> = BTreeSet::new();
            let mut st = vec![it];
            seen.insert(it);
            while let Some(z) = st.pop() {
                for p in preds.get(&z).into_iter().flatten() {
                    if seen.insert(*p) {
                        st.push(*p);
                    }
                }
            }
            seen
        };
        let rdi = HvItem::Node(rd);
        let mut out = VarReach::default();
        for it in items.iter().copied() {
            if it == rdi || !closure(it).contains(&rdi) {
                continue;
            }
            let nm = match it {
                HvItem::Node(n) => self
                    .patch
                    .node(NodeId::from_untyped(n))
                    .map(|n| n.name.clone())
                    .unwrap_or_default(),
                HvItem::Graph(c) => format!("sub-canvas {}", c),
            };
            if ext.contains(&it) {
                return Err(diag!(
                    "`{}` inside a sub-patch sends a message out of it on the path of a signal receive: hvcc's \
                     leaf there is the sub-patch's `outlet`, whose place in the signal order pdlang does not \
                     model",
                    nm
                ));
            }
            if has_out.contains(&it) {
                continue;
            }
            match it {
                HvItem::Graph(_) => out.kept = true,
                HvItem::Node(n) if sends.contains(&n) => out.vars.push(n),
                HvItem::Node(_) if HV_REPLACED.contains(&nm.as_str()) => out.replaced = true,
                HvItem::Node(_) if HV_KEPT_LIB.contains(&nm.as_str()) || pdparse::is_sig_let(&nm) => {
                    out.kept = true
                }
                HvItem::Node(_) => {
                    return Err(diag!(
                        "`{}` ends a path from a signal receive in a patch with delay lines: whether hvcc keeps it \
                         in place or re-adds it at the end of its graph (reduce) is not modelled",
                        nm
                    )
                    .code(Code::HvccGraph))
                }
            }
        }
        Ok(out)
    }
}

/// The classes of the leaves that reach a signal receive (see [`HvGraphs::var_reach`]).
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct VarReach {
    /// A kept leaf (delay-line writer, kept IR object, signal let, sub-patch graph) reaches the read: it runs BEFORE
    /// every `__varwrite~f` of the graph.
    pub(super) kept: bool,
    /// A replaced leaf (dac~, a binop with no outlet) reaches it: it runs after every var write.
    pub(super) replaced: bool,
    /// The connected send nodes (`__varwrite~f` leaves) whose input chain reaches it.
    pub(super) vars: Vec<usize>,
}

/// Rule G: the order (indices into `nodes`, the queue plan's snapshot~ order) in which hvcc runs
/// the `__hv_sample_f` of each run-time-queue `snapshot~` of an S5-nested patch: every pair ordered by
/// `HvGraphs::before` with the control outlets modelled, Kahn with plan-index ties. Two snapshot~s
/// armed for one sample queue their floats at the same timestamp, so this is also their delivery order.
/// A pair the model does not prove adds no constraint: it takes the order the proven pairs and the plan-index
/// tie rule give, and the patch compiles with one [`warn::UNPROVEN_SIGNAL_ORDER`] warning naming the first such pair
/// and the order assumed (hvcc accepts the patch; a wrong guess is a one-block shift of a snapshot~'s value against
/// hvcc). A cycle in the proven pairs, or an internal failure of the model, is refused with its cause.
pub(super) fn hv_snap_order(patch: &Patch, nodes: &[usize]) -> Result<Vec<usize>, Diag> {
    use std::collections::BTreeSet;
    if patch.compat.rules().order_rules() == OrderRules::Pd {
        return pd_snap_order(patch, nodes);
    }
    let hg = HvGraphs::snap(patch);
    let n = nodes.len();
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg: Vec<usize> = vec![0; n];
    // The first pair `before` does not prove (indices into `nodes`) and its cause.
    let mut unproven: Option<(usize, usize, String)> = None;
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (nodes[i], nodes[j]);
            let first = match hg.before(a, b) {
                Ok(f) => f,
                Err(cause) if cause.is(HV_ORDER_INTERNAL) => {
                    return Err(diag!(
                        "control: `snapshot~` (node {}): two run-time-queue snapshot~s (nodes {} and {}) in a \
                         nested patch whose hvcc signal order pdlang cannot prove: {} (hvcc accepts it)",
                        a, a, b, cause
                    ).at_node(NodeId::from_untyped(a), "snapshot~"))
                }
                Err(cause) => {
                    unproven.get_or_insert((i, j, cause.into_text()));
                    continue;
                }
            };
            let (x, y) = if first { (i, j) } else { (j, i) };
            succ[x].push(y);
            indeg[y] += 1;
        }
    }
    let mut ready: BTreeSet<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
    let mut order: Vec<usize> = Vec::new();
    while let Some(&i) = ready.iter().next() {
        ready.remove(&i);
        order.push(i);
        for &k in &succ[i] {
            indeg[k] -= 1;
            if indeg[k] == 0 {
                ready.insert(k);
            }
        }
    }
    if order.len() != n {
        return Err(diag!(
            "control: `snapshot~` (node {}): the run-time-queue snapshot~s of this nested patch have no signal \
             order consistent with hvcc's per-graph order (a cycle in pdlang's model) (hvcc accepts it)",
            nodes[0]
        ).at_node(NodeId::from_untyped(nodes[0]), "snapshot~"));
    }
    if let Some((i, j, cause)) = unproven {
        let pos = |k: usize| order.iter().position(|x| *x == k).unwrap_or(usize::MAX);
        let (x, y) = if pos(i) < pos(j) { (i, j) } else { (j, i) };
        let why = cause.trim_end();
        warn::emit(warn::Warning::new(
            warn::UNPROVEN_SIGNAL_ORDER,
            Some(NodeId::from_untyped(nodes[x])),
            format!(
                "control: `snapshot~` (node {}): hvcc's order of the `snapshot~`s (nodes {} and {}) in a patch \
                 with sub-patches is not proven ({}); pdlang assumes node {} samples before node {}, so their values may \
                 differ from hvcc's by one block",
                nodes[x], nodes[x], nodes[y], why, nodes[x], nodes[y]
            ),
        )
        .about("snapshot~"));
    }
    Ok(order)
}

/// [`hv_snap_order`] in libpd / pdlang mode, where the reference is Pd and hvcc's per-graph order does not apply: the
/// plan order, as for a flat patch (a Pd `snapshot~` / `vsnapshot~` outputs when its control inlet is banged, so the
/// control order decides), except that 2+ `print~`, which post from their DSP routine, take their call slots in Pd's
/// DSP sort order (`delay::pd_dsp_order_tab`); refused when that order is not modelled.
fn pd_snap_order(patch: &Patch, nodes: &[usize]) -> Result<Vec<usize>, Diag> {
    let mut ord: Vec<usize> = (0..nodes.len()).collect();
    let prints: Vec<usize> = (0..nodes.len())
        .filter(|k| {
            patch
                .node(NodeId::from_untyped(nodes[*k]))
                .is_some_and(|n| n.kind == pdparse::NodeKind::Object && n.name == "print~")
        })
        .collect();
    if prints.len() >= 2 {
        let Some(dsp) = super::delay::pd_dsp_order_tab(patch) else {
            return Err(diag!(
                "print~ (node {}): under -fcompat=libpd or pdlang the blocks of {} `print~` are posted in Pd's DSP \
                 sort order, which pdlang does not model for this patch",
                nodes[prints[0]],
                prints.len()
            ).at_node(NodeId::from_untyped(nodes[prints[0]]), "print~"));
        };
        let pos = |k: usize| {
            dsp.iter()
                .position(|n| *n == NodeId::from_untyped(nodes[k]))
                .unwrap_or(usize::MAX)
        };
        let mut sorted = prints.clone();
        sorted.sort_by_key(|k| pos(*k));
        for (slot, k) in prints.iter().zip(sorted) {
            ord[*slot] = k;
        }
    }
    Ok(ord)
}

/// hvcc's order of the `__add~f` objects that add into ONE output buffer, one per connected
/// `(dac~ node, inlet)` in `adds`: each dac~ is replaced by its adds at the
/// end of its graph's dict, the leaves run in dict order with their parents depth-first, a sub-graph runs at its
/// place. Every pair is ordered by [`HvGraphs::before`] (Kahn, ties by position in `adds`); two adds of ONE
/// dac~ (a repeated channel argument) are a Python set in hvcc, so their order is not proven. A pair the
/// model does not prove, or a cycle, is refused with its cause (hvcc accepts the patch).
pub(super) fn hv_dac_order(
    patch: &Patch,
    adds: &[(usize, InletIdx)],
    channel: usize,
) -> Result<Vec<(usize, InletIdx)>, Diag> {
    use std::collections::BTreeSet;
    let hg = HvGraphs::dac(patch);
    let n = adds.len();
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg: Vec<usize> = vec![0; n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (adds[i].0, adds[j].0);
            let first = if a == b {
                Err(diag!(
                    "`dac~` (node {}) adds inlets {} and {} into one buffer: hvcc keeps one dac~'s adds in a \
                     Python set, whose order is not fixed",
                    a, adds[i].1, adds[j].1
                ).at_node(NodeId::from_untyped(a), "dac~"))
            } else {
                hg.before(a, b)
            }
            .map_err(|cause| {
                cause.map_text(|cause| {
                    format!(
                        "`dac~` (node {}): {} signal connections add into output channel {} and pdlang cannot \
                         prove hvcc's order of the adds (the sum is not associative): {} (hvcc accepts it)",
                        adds[0].0,
                        n,
                        channel + 1,
                        cause
                    )
                })
                .at_node(NodeId::from_untyped(adds[0].0), "dac~")
                .code(Code::HvccGraph)
            })?;
            let (x, y) = if first { (i, j) } else { (j, i) };
            succ[x].push(y);
            indeg[y] += 1;
        }
    }
    let mut ready: BTreeSet<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
    let mut order: Vec<(usize, InletIdx)> = Vec::new();
    while let Some(&i) = ready.iter().next() {
        ready.remove(&i);
        order.push(adds[i]);
        for &k in &succ[i] {
            indeg[k] -= 1;
            if indeg[k] == 0 {
                ready.insert(k);
            }
        }
    }
    if order.len() != n {
        return Err(diag!(
            "`dac~` (node {}): the dac~s adding into output channel {} have no order consistent with hvcc's \
             per-graph signal order (a cycle in pdlang's model) (hvcc accepts it)",
            adds[0].0,
            channel + 1
        ).at_node(NodeId::from_untyped(adds[0].0), "dac~"));
    }
    Ok(order)
}

/// Every read and write of the delay plan in an order hvcc's schedule
/// produces: each reader before / after its own table's writer as `HvGraphs::before` says, and
/// every reader in a writer's input chain (`anc`, all edges) before that writer (its value is
/// pulled when the write evaluates its input). Kahn's algorithm, ties by (node index); a cycle
/// is refused.
pub(super) fn hv_delay_seq(
    patch: &Patch,
    plan: &DelayPlan,
    anc: &[std::collections::HashSet<NodeId>],
    pd_wf: &std::collections::HashMap<NodeId, bool>,
) -> Result<Vec<DelOp>, Diag> {
    use std::collections::BTreeSet;
    let hg = HvGraphs::delay(patch);
    let mut ops: Vec<DelOp> = Vec::new();
    for (ti, t) in plan.tables.iter().enumerate() {
        if t.bare.is_none() {
            ops.push(DelOp::Write(ti));
        }
    }
    let readers: Vec<(usize, usize)> = plan
        .readers
        .iter()
        .map(|r| (r.node.untyped(), r.table))
        .chain(plan.vds.iter().map(|v| (v.node.untyped(), v.table)))
        .collect();
    for (n, _) in &readers {
        ops.push(DelOp::Read(*n));
    }
    let key = |o: &DelOp| -> usize {
        match o {
            DelOp::Read(n) => *n,
            DelOp::Write(ti) => plan.tables[*ti].writer.untyped(),
        }
    };
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new(); // (from op idx, to op idx)
    let idx = |o: DelOp| ops.iter().position(|x| *x == o).expect("op");
    for (n, t) in &readers {
        if plan.tables[*t].bare.is_some() {
            continue;
        }
        let w = plan.tables[*t].writer;
        let (ri, wi) = (idx(DelOp::Read(*n)), idx(DelOp::Write(*t)));
        // A pd-mode reader takes Pd's DSP order against its writer (`pd_writer_first`).
        if let Some(wf) = pd_wf.get(&NodeId::from_untyped(*n)) {
            if *wf {
                edges.insert((wi, ri));
            } else {
                edges.insert((ri, wi));
            }
            continue;
        }
        if hg.before(*n, w.untyped())? {
            edges.insert((ri, wi));
        } else {
            edges.insert((wi, ri));
        }
    }
    for (ti, a) in anc.iter().enumerate() {
        if plan.tables[ti].bare.is_some() {
            continue;
        }
        for (n, _) in readers
            .iter()
            .filter(|(n, _)| a.contains(&NodeId::from_untyped(*n)))
        {
            edges.insert((idx(DelOp::Read(*n)), idx(DelOp::Write(ti))));
        }
    }
    let mut indeg: Vec<usize> = vec![0; ops.len()];
    for (_, b) in &edges {
        indeg[*b] += 1;
    }
    let mut ready: BTreeSet<(usize, usize)> = (0..ops.len())
        .filter(|i| indeg[*i] == 0)
        .map(|i| (key(&ops[i]), i))
        .collect();
    let mut seq: Vec<DelOp> = Vec::new();
    while let Some(&(k, i)) = ready.iter().next() {
        ready.remove(&(k, i));
        seq.push(ops[i]);
        for (_, b) in edges.iter().filter(|(a, _)| *a == i) {
            indeg[*b] -= 1;
            if indeg[*b] == 0 {
                ready.insert((key(&ops[*b]), *b));
            }
        }
    }
    if seq.len() != ops.len() {
        // In libpd / pdlang mode each read's place against its writer and the input chains are both Pd's DSP sort
        // (`pd_writer_first`, Pd's signal connections only), so a cycle is the model's, not Pd's: refused with Pd's terms.
        if patch.compat.rules().order_rules() == OrderRules::Pd {
            return Err(
                "the delay-line reads and writes of this patch have no order consistent with Pd's DSP sort \
                 and their signal input chains (a cycle): not lowered"
                    .into(),
            );
        }
        return Err(
            "the delay-line reads and writes of this patch have no order consistent with \
                    hvcc's schedule and their input chains (a cycle): not lowered"
                .into(),
        );
    }
    Ok(seq)
}

/// hvcc's table capacity for `delwrite~ .. <wms>` at sample rate `sr`, in its
/// exact float32 chain (`samplerate` -> `/ 1000` -> `* ms` -> `resize ceilf`):
/// `ceil(f32(f32(f32(sr) / 1000) * wms))`. Monotone in sr (every f32 op is),
/// so the capacity at the compile-time max sr bounds every `sr <= max`.
pub(super) fn delay_size_at(sr: u32, wms: f32) -> u64 {
    let n = ((sr as f32) / 1000.0f32) * wms;
    n.ceil().max(1.0) as u64
}

/// The connected signal sends (`s~` / `send~` / `throw~` with an inlet connection) in the order hvcc's
/// `remap_send_receive` (hv2ir `HeavyGraph.py`) gives their `__varwrite~f`: the names in the order each was first
/// registered (its first send or receive object as the graphs are built: file order, a sub-patch's boxes at the place
/// of its `#N canvas` line, `Patch::nesting`), and per name its sends in that order. Each var write is
/// `add_object`ed at the end of its send's graph, so inside one graph the var leaves follow this order.
pub(super) fn hv_remap_order(patch: &Patch) -> Vec<usize> {
    let file_pos = |ni: usize| {
        patch
            .nesting
            .get(&NodeId::from_untyped(ni))
            .map(|d| d.1)
            .unwrap_or(ni)
    };
    let mut objs: Vec<(usize, bool, String)> = patch
        .nodes
        .iter()
        .filter_map(|n| {
            let is_send = sendrecv_class(&n.name)?;
            match n.args.as_slice() {
                [pdparse::Arg::Sym(s)] => Some((
                    n.index.untyped(),
                    is_send,
                    format!("{}{}", sendrecv_ns(&n.name), s),
                )),
                _ => None,
            }
        })
        .collect();
    objs.sort_by_key(|(ni, _, _)| (file_pos(*ni), *ni));
    let mut names: Vec<&str> = Vec::new();
    for (_, _, nm) in &objs {
        if !names.contains(&nm.as_str()) {
            names.push(nm.as_str());
        }
    }
    let connected = |ni: usize| {
        patch
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::from_untyped(ni))
    };
    let mut out: Vec<usize> = Vec::new();
    for nm in names {
        out.extend(
            objs.iter()
                .filter(|(ni, s, n)| *s && n == nm && connected(*ni))
                .map(|(ni, _, _)| *ni),
        );
    }
    out
}

pub(super) fn sendrecv_class(name: &str) -> Option<bool> {
    match name {
        // `throw~` / `catch~` are hvcc's SAME send/receive objects
        // (PdParser.py:819/824 -> PdSendObject / PdReceiveObject), only the
        // registered name prefix differs (`sendrecv_ns`).
        "s~" | "send~" | "throw~" => Some(true),
        "r~" | "receive~" | "catch~" => Some(false),
        _ => None,
    }
}

/// hvcc's registered-name prefix of a signal send/receive:
/// `PdSendObject.to_hv` / `PdReceiveObject.to_hv` name `s~`/`send~`/`r~`/
/// `receive~` `sndrcv_sig_<name>` and `throw~`/`catch~` `thrwctch_sig_<name>`,
/// so `throw~ a` never meets `s~ a`: two namespaces of ONE `LocalVars` dict
/// (names still registered in file order of their first object, across both).
pub(super) fn sendrecv_ns(name: &str) -> &'static str {
    match name {
        "throw~" | "catch~" => "thrwctch_sig_",
        _ => "sndrcv_sig_",
    }
}
