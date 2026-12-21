//! Vanilla Pd's `vu` meter in libpd / pdlang mode (`src/g_vumeter.c` at pure-data f009fd8d, `vu_new`, `vu_float`,
//! `vu_ft1`, `vu_bang`), lowered on the run-time control queue. hvcc has no `vu`: hvcc mode keeps the class refused.
//!
//! A `vu` is a control object with two float inlets and two float outlets, left outlet first:
//!
//! * left inlet, `float rms`: a bad float (NaN, inf, denormal; `PD_BADFLOAT`) is ignored, anything else is rounded to
//!   hundredths, stored as the last left value `x_fr` and sent out of the LEFT outlet;
//! * right inlet, `ft1 peak`: the same rule, stored as `x_fp` and sent out of the RIGHT outlet; an `ft1 peak` message
//!   into the left inlet is the same method;
//! * `bang`: `x_fp` out of the right outlet, then `x_fr` out of the left one (both start at -101);
//! * `size`, `scale`, `delta`, `pos`, `color`, `label`, `label_pos`, `label_font`, `zoom` and `dialog` only change
//!   how the box is drawn and are accepted as no-ops; `receive <name>` re-binds the receive name at run time and is
//!   refused; any other message is Pd's "no method" error and is refused too.
//!
//! The record `w h rcv label ldx ldy fontstyle fontsize bcol lcol scale [isa]` names the box's receiver (atom 2); the
//! send name is forced to none, so a `vu` never sends. [`lower_pd_vu_receive`] turns the receive name into a
//! generated `receive` box wired to the left inlet, as the IEM value GUIs get theirs.
//!
//! The rounding is `i = (int)(100.0 * rms + 10000.5); rms = 0.01 * (t_float)(i - 10000)` with the sum in double,
//! the `cvttsd2si` result `INT_MIN` out of the int range and the `int` subtraction wrapping (libpd.a's
//! `vu_float` / `vu_ft1`): [`pd_vu_model`] is the same computation in Rust. The queue has f32 values only, so the
//! quantiser is three of Pd's `expr` boxes' expressions whose 64-bit integers make the double sum exact (the real
//! value `100 * x + 10000.5` of a float `x` is an integer multiple of `2^-31` once `|x| >= 2^-8`, and every
//! smaller `|x|` rounds to 0 either way): [`VU_SCALE`] clamps the input to the range that overflows the int anyway
//! and scales it by `2^31` (exact), [`VU_QUANT`] truncates `(100 * W + 10000.5 * 2^31) / 2^31` in `long` arithmetic,
//! applies the int range and wrap and divides the float of the result by 100 (the correctly rounded quotient equals
//! the double product `0.01 * k` rounded to float: the integers `k` of a float are never within 1e-9 relative of a
//! float midpoint after the division).

use super::{cerr, Arg, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, GUI_GEN_TAG, QE, QV};
use crate::control::CellId;
use crate::expr::{self, pdfold, Ex, Profile};
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "vu_tests.rs"]
mod vu_tests;

/// The value `x_fr` and `x_fp` hold until the first float arrives.
pub(crate) const VU_START: f32 = -101.0;

/// `PD_BADFLOAT` as an expression of `$f1` (m_pd.h:932; the fast-math build compares a NaN equal to anything, so a
/// NaN is the value equal to both 0 and 1): 1 for a denormal, an infinity or a NaN, else 0.
pub(crate) const VU_BAD: &str =
    "(abs($f1)<1.17549435e-38&&$f1!=0)||abs($f1)>3.40282347e38||($f1==0&&$f1==1)";

/// The input clamped to the +-3e7 that overflow the int either way, times `2^31`: an exact float.
pub(crate) const VU_SCALE: &str = "min(max($f1,0-30000000),30000000)*2147483648.0";

/// The quantiser over `$i1` = [`VU_SCALE`]'s value as a `long` (the literals past 2^31 are built from the int
/// `2^30` because Pd's expr reads a literal that does not survive a float as a float).
pub(crate) const VU_QUANT: &str =
    "float(int(if((100*$i1+20001*1073741824)/(2*1073741824)>2*1073741824-1,\
0-2*1073741824,if((100*$i1+20001*1073741824)/(2*1073741824)<0-2*1073741824,0-2*1073741824,\
(100*$i1+20001*1073741824)/(2*1073741824)))-10000))/100";

/// A `receive <name>` message: it re-binds the receive name at run time.
pub(crate) const VU_RECEIVE_REFUSAL: &str =
    "a `receive` message into `vu` re-binds its receive name at run time and is not lowered";

/// A list, a symbol or a bang the inlet takes no method for (Pd posts an error and outputs nothing).
pub(crate) const VU_NO_METHOD_REFUSAL: &str =
    "a message `vu` has no method for (Pd posts an error) is not lowered";

/// A list whose second atom is not a float: `obj_list` hands it to the other inlet, whose typed `ft1` method
/// posts an error.
pub(crate) const VU_LIST_REFUSAL: &str =
    "a list into `vu` whose second atom is not a float (Pd posts an error) is not lowered";

/// The messages that only change how a `vu` is drawn (`class_addmethod` in `g_vumeter_setup`).
const VU_DRAW_METHODS: &[&str] = &[
    "size",
    "scale",
    "delta",
    "pos",
    "color",
    "label",
    "label_pos",
    "label_font",
    "zoom",
    "dialog",
];

/// Is `n` a `vu` box?
pub(crate) fn is_pd_vu_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "vu"
}

/// `PD_BADFLOAT` on the bits of `x` (m_pd.h).
#[cfg(test)]
pub(crate) fn pd_badfloat(x: f32) -> bool {
    let e = x.to_bits() & 0x7f80_0000;
    e == 0x7f80_0000 || (e == 0 && x != 0.0)
}

/// x86 `cvttsd2si` to a 32-bit register: C's `(int) d`, `INT_MIN` out of range or NaN.
#[cfg(test)]
fn d2i(d: f64) -> i32 {
    if d.is_nan() || d >= 2_147_483_648.0 || d <= -2_147_483_649.0 {
        i32::MIN
    } else {
        d as i32
    }
}

/// What `vu_float` / `vu_ft1` output for the float `x`, or `None` when it ignores it: libpd.a's computation (a double
/// sum, `cvttsd2si`, an int subtraction that wraps, a double product stored into a float).
#[cfg(test)]
pub(crate) fn pd_vu_model(x: f32) -> Option<f32> {
    if pd_badfloat(x) {
        return None;
    }
    let i = d2i(100.0 * (x as f64) + 10000.5);
    let k = i.wrapping_sub(10000);
    Some((0.01 * ((k as f32) as f64)) as f32)
}

/// The `receive` name of a `vu` record (`vu_new`: `iemgui_new_getnames(&gui, 1, argv)` reads the receive name from
/// atom 2, `empty` or a non-name is none, a float is its `%d` text). `None` for a box without one, for a bare `vu`
/// and for an argument list `vu_new` does not read (any other record leaves every default).
pub(crate) fn pd_vu_receive_name(n: &Node) -> Option<String> {
    let a = &n.args;
    let float = |i: usize| matches!(a.get(i), Some(Arg::Num(_)));
    let namey = |i: usize| a.get(i).is_some();
    if a.len() < 11
        || !(float(0) && float(1) && namey(2) && namey(3))
        || !(4..=7).all(float)
        || !float(10)
    {
        return None;
    }
    match &a[2] {
        Arg::Sym(s) if s == "empty" => None,
        Arg::Sym(s) => Some(s.clone()),
        Arg::Num(v) => Some(format!("{}", *v as f32 as i32)),
    }
}

/// libpd / pdlang mode: a generated `receive <name>` box into the left inlet of every `vu` with a receive name.
pub(crate) fn lower_pd_vu_receive(patch: &Patch) -> Patch {
    let named: Vec<(NodeId, String)> = patch
        .nodes
        .iter()
        .filter(|n| is_pd_vu_box(n))
        .filter_map(|n| pd_vu_receive_name(n).map(|r| (n.index, r)))
        .collect();
    if named.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = p.next_id();
    for (gui, name) in named {
        p.nodes.push(Node {
            index: next,
            kind: NodeKind::Object,
            name: "receive".to_string(),
            args: vec![Arg::Sym(name)],
            body: vec![GUI_GEN_TAG.to_string(), "vu".to_string(), gui.to_string()],
        });
        p.edges.push(super::Edge {
            src_node: next,
            src_outlet: OutletIdx::new(0),
            dst_node: gui,
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = patch.nesting.get(&gui).cloned() {
            p.nesting.insert(next, m);
        }
        next = next.succ();
    }
    p
}

/// One expression of Pd's `expr` grammar, parsed (the text is one of the constants above).
fn vu_expr(text: &str) -> Ex {
    let b = expr::parse_box(&[text.to_string()], Profile::Control)
        .unwrap_or_else(|e| panic!("vu expression `{}`: {}", text, e.render()));
    pdfold::check(&b.exprs).unwrap_or_else(|e| panic!("vu expression `{}`: {:?}", text, e));
    b.exprs[0].clone()
}

impl<'a> QSim<'a> {
    /// The two state cells of `vu` node `node`: `x_fr`, `x_fp`, both -101 at creation.
    fn pd_vu_cells(&mut self, node: NodeId) -> (u32, u32) {
        if let Some(c) = self.pd_vu_cell.get(&node.untyped()) {
            return ((*c).untyped(), (*c).untyped() + 1);
        }
        let c = CellId::new(self.cells.len() as u32);
        self.cells.push(VU_START);
        self.cells.push(VU_START);
        self.pd_vu_cell.insert(node.untyped(), c);
        (c.untyped(), c.untyped() + 1)
    }

    /// A message into `vu` node `node` (libpd / pdlang mode).
    pub(super) fn pd_vu_q(
        &mut self,
        node: NodeId,
        n: &Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if inlet > InletIdx::new(1) {
            return Err(
                cerr::<Diag>(n, &format!("`vu` has no inlet {}", inlet)).code(Code::HvccPort)
            );
        }
        let (fr, fp) = self.pd_vu_cells(node);
        // `pd_defaultlist`: a list of no atom is a bang, of one float a float; a leading `list` selector is the same.
        let body: &[QAtom] = match msg {
            [QAtom::Sym(s), rest @ ..] if s == "list" => rest,
            _ => msg,
        };
        match body {
            [QAtom::Sym(s), ..] if s == "receive" => Err(cerr(n, VU_RECEIVE_REFUSAL)),
            [QAtom::Sym(s), ..] if VU_DRAW_METHODS.contains(&s.as_str()) => Ok(()),
            // `ft1 peak` into the left inlet is the class's own `ft1` method (`A_FLOAT`: atoms past the first are
            // ignored), what a float into the right inlet calls.
            [QAtom::Sym(s), QAtom::F(a), ..] if s == "ft1" && inlet == InletIdx::new(0) => {
                self.pd_vu_float(node, InletIdx::new(1), a, (fr, fp), out, depth)
            }
            [QAtom::Bang] | [] if inlet == InletIdx::new(0) => {
                // `vu_bang`: the peak out of the right outlet, then the rms out of the left one.
                let p = self.let_(out, QE::Load(CellId::new(fp)))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(1),
                    &[QAtom::F(p)],
                    out,
                    depth,
                )?;
                let r = self.let_(out, QE::Load(CellId::new(fr)))?;
                self.emit(
                    node.untyped(),
                    OutletIdx::new(0),
                    &[QAtom::F(r)],
                    out,
                    depth,
                )
            }
            [QAtom::F(a), rest @ ..] => {
                if inlet == InletIdx::new(0) {
                    // `obj_list`: atom 1 goes to the box's other inlet (`ft1`) first, then atom 0 to the float
                    // method; atoms past the second have no inlet and are dropped.
                    match rest {
                        [] => {}
                        [QAtom::F(b), ..] => {
                            self.pd_vu_float(node, InletIdx::new(1), b, (fr, fp), out, depth)?
                        }
                        _ => return Err(cerr(n, VU_LIST_REFUSAL)),
                    }
                }
                // A list into the typed `ft1` inlet is `ft1` with its first atom; the rest is dropped.
                self.pd_vu_float(node, inlet, a, (fr, fp), out, depth)
            }
            _ => Err(cerr::<Diag>(n, VU_NO_METHOD_REFUSAL).code(Code::NoMethod)),
        }
    }

    /// `vu_float` (`inlet` 0) or `vu_ft1` (1) on the float `v`: a bad float is ignored; else the rounded value is
    /// stored as `x_fr` / `x_fp` and sent out of the left / right outlet.
    fn pd_vu_float(
        &mut self,
        node: NodeId,
        inlet: InletIdx,
        v: &QV,
        (fr, fp): (u32, u32),
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let bad = self.let_(out, QE::PdExpr(Box::new(vu_expr(VU_BAD)), vec![v.clone()]))?;
        let w = self.let_(
            out,
            QE::PdExpr(Box::new(vu_expr(VU_SCALE)), vec![v.clone()]),
        )?;
        let q = self.let_(out, QE::PdExpr(Box::new(vu_expr(VU_QUANT)), vec![w]))?;
        let (cell, outlet) = if inlet == InletIdx::new(0) {
            (fr, 0)
        } else {
            (fp, 1)
        };
        let mut run = Vec::new();
        self.push(&mut run, QStmt::Store(CellId::new(cell), q.clone()))?;
        self.emit(
            node.untyped(),
            OutletIdx::new(outlet),
            &[QAtom::F(q)],
            &mut run,
            depth,
        )?;
        self.push(out, QStmt::If(QCond::NonZero(bad), Vec::new(), run))
    }
}
