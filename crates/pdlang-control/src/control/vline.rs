//! Pd's `vline~` (`src/d_ctl.c:217-425` at f009fd8d) on the run-time queue's cells, libpd / pdlang mode.
//!
//! The box's state is a run of 32-bit cells from its first cell `c` ([`vline_words`]): the doubles `x_value`,
//! `x_inc`, the running sample time, `x_targettime`; the floats `x_target`, `x_inlet1`, `x_inlet2`; the segment
//! list as a ring of `cap` segments (head, count), each `s_targettime`, `s_starttime` (doubles) and `s_target`
//! (a float). A double takes two cells, low word first. Every insertion of `vline_tilde_float` keeps a prefix of
//! the list and appends the new segment after it (all three branches of `d_ctl.c:336-385` make the new segment the
//! tail and free what follows it), so the list is that ring: an insertion sets the count to the kept prefix plus
//! one and the perform consumes from the head. The list in Pd is unbounded; here it holds `cap` segments
//! ([`vline_cap`]) and an insertion past it drops the new segment (docs/DESIGN-vline.md).
//!
//! The functions below are the reference the IR mirrors (`lower/eval/vline.rs`), operation for operation as
//! libpd.a's `-ffast-math` build runs them (`inlet1` is `maxss(x_inlet1, 0)`, so a NaN reads as 0; the perform's
//! "target reached" branch keeps `f` as the target, adding no zero increment).

use super::pd_bigorsmall;
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::pdparse::{Edge, Node, NodeKind, Patch};

/// `x_value` (f64).
pub const VL_VALUE: u32 = 0;
/// `x_inc` (f64).
pub const VL_INC: u32 = 2;
/// The time of the next sample's start in ms (f64): Pd's `timenow`, set at each tick start from the logical time
/// (`x_nextblocktime = logicaltimenow - 64 * msecpersamp`) and stepped by `msecpersamp` per sample.
pub const VL_TNOW: u32 = 4;
/// `x_targettime` (f64), `1e20` when no target is pending.
pub const VL_TTIME: u32 = 6;
/// `x_target` (f32).
pub const VL_TARGET: u32 = 8;
/// `x_inlet1`, `x_inlet2` (f32): the ramp time and the delay, set by floats into inlets 1 and 2.
pub const VL_IN1: u32 = 9;
pub const VL_IN2: u32 = 10;
/// The ring's head index and segment count (u32 bits).
pub const VL_HEAD: u32 = 11;
pub const VL_CNT: u32 = 12;
/// 1 (u32 bits) once the dropped-segment post was made (it is made once per box).
pub const VL_OVF: u32 = 13;
/// pdlang mode only (the sample clock): Pd's logical time in Pd units (f64), grown by Pd's `SYSTIMEPERTICK` at each
/// tick start as `sched_tick` grows `pd_systime` (`src/m_sched.c:367-386`), so the perform's time is Pd's double; the
/// sample clock holds the tick end exactly, which differs from Pd's rounded sum in the last bits.
pub const VL_SYS: u32 = 14;
/// The first segment's cells.
pub const VL_SEGS: u32 = 16;
/// One segment: `s_targettime` (f64), `s_starttime` (f64), `s_target` (f32).
pub const VL_SEG_WORDS: u32 = 5;
pub const VS_TTIME: u32 = 0;
pub const VS_STIME: u32 = 2;
pub const VS_TARGET: u32 = 4;
/// The fewest segments a box holds ([`vline_cap`]).
pub const VLINE_MIN_CAP: u32 = 32;
/// Pd's "no target" time (`x_targettime = 1e20`).
pub const VL_NEVER: f64 = 1e20;
/// The post a box makes, once, when an insertion would pass its cap (the label of a `print` line).
pub const VLINE_OVERFLOW_LABEL: &str = "vline~";
pub const VLINE_OVERFLOW_TEXT: &[&str] = &["segment", "list", "full,", "segment", "dropped"];

/// The cells of a box of `cap` segments.
pub const fn vline_words(cap: u32) -> u32 {
    VL_SEGS + VL_SEG_WORDS * cap
}

/// The segment cap of `vline~` box `n`: the most local messages any message box wired straight into its left inlet
/// sends at once (each may add a segment in one logical instant), and at least [`VLINE_MIN_CAP`].
pub fn vline_cap(p: &Patch, n: &Node) -> u32 {
    let most = p
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
        .filter_map(|e| p.node(e.src_node))
        .filter(|m| m.kind == NodeKind::Placeholder && m.name == "msg")
        .filter_map(|m| super::msg::split_msg_in(p.compat, m).ok())
        .map(|s| s.local.len() as u32)
        .max()
        .unwrap_or(0);
    most.max(VLINE_MIN_CAP)
}

/// Is `n` a pd-mode `vline~` the run-time queue drives: every edge into it from a control object into inlet 0, 1
/// or 2 (it has no signal inlet)?
pub fn q_vline_target(p: &Patch, n: &Node) -> bool {
    if p.compat.rules().class_model() == ClassModel::Hvcc
        || n.kind != NodeKind::Object
        || n.name != "vline~"
    {
        return false;
    }
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(super::is_signal_obj)
            .unwrap_or(false)
    };
    p.edges
        .iter()
        .filter(|e| e.dst_node == n.index)
        .all(|e| !is_sig(e) && e.dst_inlet <= InletIdx::new(2))
}

/// The refusal of a `vline~` shape the queue does not build.
pub fn vline_shape_refusal(p: &Patch, n: &Node) -> Option<String> {
    if n.kind != NodeKind::Object
        || n.name != "vline~"
        || p.compat.rules().class_model() == ClassModel::Hvcc
    {
        return None;
    }
    let is_sig = |e: &Edge| {
        p.node(e.src_node)
            .map(super::is_signal_obj)
            .unwrap_or(false)
    };
    let ins = p.edges.iter().filter(|e| e.dst_node == n.index);
    for e in ins {
        if is_sig(e) {
            return Some(format!(
                "`vline~` (node {}): a signal into inlet {} is not lowered (Pd's `vline~` has no signal inlet)",
                n.index, e.dst_inlet
            ));
        }
        if e.dst_inlet > InletIdx::new(2) {
            return Some(format!(
                "`vline~` (node {}) has no inlet {}",
                n.index, e.dst_inlet
            ));
        }
    }
    None
}

/// The initial cells (`vline_tilde_new`): all zero but `x_targettime = 1e20`.
pub fn vline_init_cells(cap: u32) -> Vec<f32> {
    let mut v = vec![0.0f32; vline_words(cap) as usize];
    wr64(&mut v, VL_TTIME as usize, VL_NEVER);
    v
}

fn rd64(c: &[f32], i: usize) -> f64 {
    f64::from_bits(c[i].to_bits() as u64 | ((c[i + 1].to_bits() as u64) << 32))
}

fn wr64(c: &mut [f32], i: usize, v: f64) {
    let b = v.to_bits();
    c[i] = f32::from_bits(b as u32);
    c[i + 1] = f32::from_bits((b >> 32) as u32);
}

fn rdu(c: &[f32], i: usize) -> u32 {
    c[i].to_bits()
}

fn wru(c: &mut [f32], i: usize, v: u32) {
    c[i] = f32::from_bits(v);
}

/// The first cell of ring slot `k`.
fn seg(cap: u32, head: u32, k: u32) -> usize {
    (VL_SEGS + VL_SEG_WORDS * ((head + k) % cap)) as usize
}

/// `vline_tilde_stop` on the box's cells `c` (from its first cell).
pub fn vline_stop(c: &mut [f32]) {
    wru(c, VL_CNT as usize, 0);
    wru(c, VL_HEAD as usize, 0);
    wr64(c, VL_INC as usize, 0.0);
    c[VL_IN1 as usize] = 0.0;
    c[VL_IN2 as usize] = 0.0;
    c[VL_TARGET as usize] = rd64(c, VL_VALUE as usize) as f32;
    wr64(c, VL_TTIME as usize, VL_NEVER);
}

/// Where `vline_tilde_float` puts a segment starting at `start` (`inlet1` the clamped ramp time) in a list of `cnt`
/// segments whose `k`-th has start / target times `st(k)` / `tt(k)`: the number of segments it keeps before the new
/// one (`d_ctl.c:336-385`: append after the tail, supplant the head, or replace from the first later segment).
pub fn vline_keep(
    cnt: u32,
    start: f64,
    inlet1: f32,
    st: &dyn Fn(u32) -> f64,
    tt: &dyn Fn(u32) -> f64,
) -> u32 {
    if cnt > 0 {
        let l = cnt - 1;
        if st(l) < start || (st(l) == start && tt(l) <= st(l) && inlet1 > 0.0) {
            return cnt;
        }
    }
    let later = |k: u32| st(k) > start || (st(k) == start && (tt(k) > st(k) || inlet1 <= 0.0));
    if cnt == 0 || later(0) {
        return 0;
    }
    (1..cnt).find(|k| later(*k)).unwrap_or(cnt)
}

/// `vline_tilde_float` of `f` at logical time `now` (ms since the box was made) on cells `c` of a box of `cap`
/// segments. Returns true when the segment was dropped because the list was full.
pub fn vline_float(c: &mut [f32], cap: u32, f: f32, now: f64) -> bool {
    let in1 = c[VL_IN1 as usize];
    let inlet1 = if in1 > 0.0 { in1 } else { 0.0 };
    let inlet2 = c[VL_IN2 as usize];
    let start = now + inlet2 as f64;
    let f = if pd_bigorsmall(f) { 0.0 } else { f };
    if inlet2 < 0.0 {
        wr64(c, VL_VALUE as usize, f as f64);
        vline_stop(c);
        return false;
    }
    let head = rdu(c, VL_HEAD as usize);
    let cnt = rdu(c, VL_CNT as usize);
    let keep = {
        let cr: &[f32] = c;
        let st = |k: u32| rd64(cr, seg(cap, head, k) + VS_STIME as usize);
        let tt = |k: u32| rd64(cr, seg(cap, head, k) + VS_TTIME as usize);
        vline_keep(cnt, start, inlet1, &st, &tt)
    };
    c[VL_IN1 as usize] = 0.0;
    c[VL_IN2 as usize] = 0.0;
    if keep >= cap {
        return true;
    }
    let s = seg(cap, head, keep);
    wr64(c, s + VS_TTIME as usize, start + inlet1 as f64);
    wr64(c, s + VS_STIME as usize, start);
    c[s + VS_TARGET as usize] = f;
    wru(c, VL_CNT as usize, keep + 1);
    false
}

/// One sample of `vline_tilde_perform` on cells `c`: `tick` is the logical time (ms) at the perform of the tick
/// this sample starts, `None` inside a tick; `msecpersamp` is `1000.0 / sr`.
pub fn vline_sample(c: &mut [f32], cap: u32, tick: Option<f64>, msecpersamp: f64) -> f32 {
    if let Some(lt) = tick {
        wr64(c, VL_TNOW as usize, lt - 64.0 * msecpersamp);
    }
    let timenext = rd64(c, VL_TNOW as usize) + msecpersamp;
    let mut f = rd64(c, VL_VALUE as usize);
    let mut inc = rd64(c, VL_INC as usize);
    loop {
        let cnt = rdu(c, VL_CNT as usize);
        let head = rdu(c, VL_HEAD as usize);
        if cnt == 0 {
            break;
        }
        let s = seg(cap, head, 0);
        let st = rd64(c, s + VS_STIME as usize);
        // Taken only when `st < timenext` (ordered).
        if st.partial_cmp(&timenext) != Some(std::cmp::Ordering::Less) {
            break;
        }
        let tt = rd64(c, s + VS_TTIME as usize);
        let target = c[s + VS_TARGET as usize];
        if rd64(c, VL_TTIME as usize) <= timenext {
            f = c[VL_TARGET as usize] as f64;
        }
        if tt <= st {
            f = target as f64;
            inc = 0.0;
        } else {
            let incpermsec = (target as f64 - f) / (tt - st);
            f += (timenext - st) * incpermsec;
            inc = incpermsec * msecpersamp;
        }
        wr64(c, VL_INC as usize, inc);
        c[VL_TARGET as usize] = target;
        wr64(c, VL_TTIME as usize, tt);
        wru(c, VL_HEAD as usize, (head + 1) % cap);
        wru(c, VL_CNT as usize, cnt - 1);
    }
    let out;
    if rd64(c, VL_TTIME as usize) <= timenext {
        let t = c[VL_TARGET as usize];
        out = t;
        f = t as f64;
        wr64(c, VL_INC as usize, 0.0);
        wr64(c, VL_TTIME as usize, VL_NEVER);
    } else {
        out = f as f32;
        f += inc;
    }
    wr64(c, VL_VALUE as usize, f);
    wr64(c, VL_TNOW as usize, timenext);
    out
}

#[cfg(test)]
#[path = "vline_tests.rs"]
mod vline_tests;
