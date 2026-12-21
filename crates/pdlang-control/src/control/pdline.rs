//! docs/DESIGN-pd-ticks.md section 1 rule L, section 3 item 5:
//! the reference model of Pd 0.56-5's `line~` under `-fcompat=libpd`, a copy of `d_ctl.c:92-124` (perform),
//! `:164-184` (float / stop) and `:193` (`x_dspticktomsec`), in Pd's f32 arithmetic.
//!
//! pdlang keeps seven cells per pd-mode `line~` (docs/STATE-ABI.md, "pd mode"): ticksleft (i32), value,
//! inc, target, biginc, the running `f` (f32) and `retarget` (i32). `retarget` is Pd's `x_retarget` flag
//! carrying the ramp's tick count: the message computes `nticks` from its ms (`pd_line_nticks`, the same
//! f32 product Pd's perform computes from `x_inletwas`, which only the message sets) and the kernel's
//! tick-start prologue consumes it, so the retarget and the denormal flush happen in Pd's order.

use pdlang_front::diag::Diag;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
#[cfg(test)]
#[path = "pdmeth_tests.rs"]
mod pdmeth_tests;

/// `x_dspticktomsec = s_sr / (1000 * s_n)` with `s_sr` a `t_float` and `s_n = 64` (`d_ctl.c:193`).
pub(crate) fn pd_line_dtm(sr: f64) -> f32 {
    (sr as f32) / 64000.0f32
}

/// The block of a `line~` in a reblocked canvas (`block~ n overlap`: a region, or a canvas below one tick): Pd runs
/// its perform once a run of the canvas over `n` samples, at the canvas's rate `s_sr = sr * overlap`
/// (`src/d_ugen.c:1143`, f32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineBlock {
    pub n: u32,
    pub overlap: u32,
}

impl LineBlock {
    /// The root's block: 64 samples at the patch's rate.
    pub const ROOT: LineBlock = LineBlock { n: 64, overlap: 1 };
}

/// `x_dspticktomsec = s_sr / (1000 * s_n)` (`d_ctl.c:193`) for a `line~` of block `b`: `s_sr = (float) sr *
/// overlap` (a `t_float` product), divided by the int `1000 * n` as a float.
pub fn pd_line_dtm_at(sr: f64, b: LineBlock) -> f32 {
    if b == LineBlock::ROOT {
        return pd_line_dtm(sr);
    }
    ((sr as f32) * (b.overlap as f32)) / ((1000 * b.n) as f32)
}

/// `nticks = x_inletwas * x_dspticktomsec; if (!nticks) nticks = 1` (`d_ctl.c:101-102`): an f32 product
/// truncated to int. `ms` must be > 0 (a ramp; `ms <= 0` is a jump, `pd_line_is_ramp`).
pub fn pd_line_nticks(ms: f32, sr: f64) -> i32 {
    pd_line_nticks_at(ms, sr, LineBlock::ROOT)
}

/// [`pd_line_nticks`] for a `line~` of block `b` ([`pd_line_dtm_at`]): the ramp's runs of its canvas.
pub fn pd_line_nticks_at(ms: f32, sr: f64, b: LineBlock) -> i32 {
    let n = (ms * pd_line_dtm_at(sr, b)) as i32;
    if n == 0 {
        1
    } else {
        n
    }
}

/// The block of the `line~` `node` in `patch` (libpd / pdlang mode): the block of the nearest canvas up its owner
/// chain that holds a `block~` or `switch~`, when that is a reblocking `block~ N [overlap]` with `N` a multiple of 64
/// above 64 or an overlap above 1 (a region), or a `block~ N` with `N` a power of two below 64 and no overlap (a canvas
/// below one tick, which Pd runs `64 / N` times a tick); `lower/unit/region.rs` builds both and its checks refuse the
/// other shapes. `None` at the root block. A plain sub-patch below such a canvas runs in its parent's chain, so its
/// `line~` is the canvas's.
pub fn line_block(patch: &crate::pdparse::Patch, node: usize) -> Option<LineBlock> {
    use crate::pdparse::{Arg, NodeKind};
    if !patch.compat.rules().clock().is_pd() {
        return None;
    }
    let mut c = NodeId::from_untyped(node).canvas();
    for _ in 0..64 {
        if c == 0 {
            return None;
        }
        if let Some(b) = patch.nodes.iter().find(|b| {
            b.kind == NodeKind::Object
                && matches!(b.name.as_str(), "block~" | "switch~")
                && b.index.canvas() == c
        }) {
            if b.name != "block~" {
                return None;
            }
            let num = |i: usize| match b.args.get(i) {
                Some(Arg::Num(v)) => Some(*v),
                Some(Arg::Sym(_)) => None,
                None => Some(0.0),
            };
            let (n, o) = (num(0)?, num(1)?);
            let n = if n <= 0.0 { 64 } else { n as u32 };
            let o = if o < 1.0 { 1 } else { o as u32 };
            if n < 64 && n.is_power_of_two() && o == 1 {
                return Some(LineBlock { n, overlap: 1 });
            }
            if n % 64 != 0 || (n == 64 && o == 1) || n / o < 64 {
                return None;
            }
            return Some(LineBlock { n, overlap: o });
        }
        match patch.canvases.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return None,
        }
    }
    None
}

/// `line_tilde_float`'s branch (`d_ctl.c:166`): `x_inletvalue <= 0` is a jump. A NaN ms is a jump here
/// (Pd would ramp with `(int) NaN` ticks, undefined in C); see the fragment's limits.
pub fn pd_line_is_ramp(ms: f32) -> bool {
    ms > 0.0
}

/// `PD_BIGORSMALL` for a 32-bit float (`m_pd.h:940-945`): exponent outside (-64, 64), zero included.
pub fn pd_bigorsmall(f: f32) -> bool {
    let u = f.to_bits();
    (u & 0x2000_0000) == ((u >> 1) & 0x2000_0000)
}

/// One pd-mode `line~` (the seven cells).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PdLine {
    pub ticksleft: i32,
    pub value: f32,
    pub inc: f32,
    pub target: f32,
    pub biginc: f32,
    pub f: f32,
    pub retarget: i32,
}

impl PdLine {
    /// A `<v> <ms>` message (or `<v>` with `ms = None`): `line_tilde_float` with the right inlet set first.
    pub fn msg(&mut self, v: f32, ms: Option<f32>, sr: f64) {
        self.msg_at(v, ms, sr, LineBlock::ROOT);
    }

    /// [`PdLine::msg`] for a `line~` of block `b`: the ramp's tick count is in runs of its canvas
    /// ([`pd_line_nticks_at`]).
    pub fn msg_at(&mut self, v: f32, ms: Option<f32>, sr: f64, b: LineBlock) {
        match ms {
            Some(ms) if pd_line_is_ramp(ms) => self.ramp(v, pd_line_nticks_at(ms, sr, b)),
            _ => self.jump(v),
        }
    }

    /// The ramp branch: `x_target = f; x_retarget = 1; x_inletwas = ms` (nticks precomputed).
    pub(crate) fn ramp(&mut self, v: f32, nticks: i32) {
        self.target = v;
        self.retarget = nticks;
    }

    /// The jump branch: `x_target = x_value = f; x_ticksleft = x_retarget = 0`.
    pub(crate) fn jump(&mut self, v: f32) {
        self.target = v;
        self.value = v;
        self.ticksleft = 0;
        self.retarget = 0;
    }

    /// `-fcompat=pdlang`: the value the kernel outputs next, mid-tick: `f` during a ramp, else
    /// `target`.
    pub(crate) fn current(&self) -> f32 {
        if self.ticksleft != 0 {
            self.f
        } else {
            self.target
        }
    }

    /// `-fcompat=pdlang`: a message delivered at offset `o` (1..=63) of a tick, before that
    /// sample (only a host message, or what its body schedules, is delivered mid-tick). A ramp starts at once from
    /// the current output `c` and reaches `v` at the end of its `n`-th tick (Pd's `nticks`), `L = 64 n - o` samples:
    /// `inc = (v - c) / L`, `biginc = 64 inc`, `f = c`, and `value = c - o inc`, so the kernel's tick-end
    /// `value += biginc` meets the running `f` at every later tick start. A jump is Pd's (it shows at once).
    pub fn msg_mid(&mut self, v: f32, ms: Option<f32>, sr: f64, o: u32) {
        match ms {
            Some(ms) if pd_line_is_ramp(ms) => {
                let n = pd_line_nticks(ms, sr);
                let c = self.current();
                // `L` in f32: `(float) n * 64 - (float) o`
                let l = (n as f32) * 64.0 - (o as f32);
                let inc = (v - c) / l;
                self.target = v;
                self.ticksleft = n;
                self.retarget = 0;
                self.inc = inc;
                self.biginc = 64.0 * inc;
                self.f = c;
                self.value = c - (o as f32) * inc;
            }
            _ => self.jump(v),
        }
    }

    /// `line_tilde_stop` mid-tick holds the current output, not the last tick end's value.
    pub fn stop_mid(&mut self) {
        let c = self.current();
        self.value = c;
        self.stop();
    }

    /// `line_tilde_stop`: `x_target = x_value; x_ticksleft = x_retarget = 0`.
    pub fn stop(&mut self) {
        self.target = self.value;
        self.ticksleft = 0;
        self.retarget = 0;
    }

    /// One output sample at absolute sample `now` (the kernel pdlang emits, one sample at a time):
    /// the perform prologue at a tick start (`now & 63 == 0`), the output, and the tick-end update at
    /// `now & 63 == 63`.
    pub fn sample(&mut self, now: u32) -> f32 {
        self.sample_of(now & 63, 64)
    }

    /// One output sample at sample `lo` (`0..block`) of a perform over `block` samples: the prologue at `lo == 0`,
    /// the tick-end update at `lo == block - 1`, `inc = (1 / block) * biginc` (Pd's `x_1overn`, `d_ctl.c:106`, `:191`).
    /// A region's `line~` runs it over the canvas's block, once a run.
    pub fn sample_of(&mut self, lo: u32, block: u32) -> f32 {
        if lo == 0 {
            if pd_bigorsmall(self.value) {
                self.value = 0.0;
            }
            if self.retarget != 0 {
                let n = self.retarget;
                self.ticksleft = n;
                self.biginc = (self.target - self.value) / (n as f32);
                self.inc = ((1.0f64 / block as f64) as f32) * self.biginc;
                self.retarget = 0;
            }
            if self.ticksleft != 0 {
                self.f = self.value;
            } else {
                self.value = self.target;
            }
        }
        let y = if self.ticksleft != 0 {
            let y = self.f;
            self.f += self.inc;
            y
        } else {
            self.target
        };
        if lo == block - 1 && self.ticksleft != 0 {
            self.value += self.biginc;
            self.ticksleft -= 1;
        }
        y
    }
}

impl super::sim::Sim<'_> {
    /// A message into a pd-mode `line~` on the static schedule (`d_ctl.c:164-184`, `:200`): a float into the right
    /// inlet is `x_inletvalue` (a `floatinlet_new`), used by the next float into the left inlet only (a ramp when
    /// it is > 0, then reset to 0) and kept by `stop`. A list `<v> <ms>` into the left inlet is Pd's distribution:
    /// `ms` into the right inlet, then `v`. A bang or another symbol has no method (Pd's post): nothing.
    pub(super) fn pd_line_tilde(
        &mut self,
        node: NodeId,
        inlet: InletIdx,
        msg: &[super::MAtom],
        ops: &mut Vec<super::CtlOp>,
    ) -> Result<(), Diag> {
        use super::{CtlOp, MAtom};
        if inlet == InletIdx::new(1) {
            if let [MAtom::F(ms)] = msg {
                self.pd_line_in.insert(node.untyped(), *ms);
            }
            return Ok(());
        }
        let v = match msg {
            [MAtom::Stop, ..] => {
                ops.push(CtlOp::LineStop {
                    node: node.untyped(),
                });
                return Ok(());
            }
            [MAtom::F(v), rest @ ..] => {
                if let Some(MAtom::F(ms)) = rest.first() {
                    self.pd_line_in.insert(node.untyped(), *ms);
                }
                *v
            }
            _ => return Ok(()),
        };
        let ms = self.pd_line_in.get(&node.untyped()).copied().unwrap_or(0.0);
        if pd_line_is_ramp(ms) {
            self.pd_line_in.insert(node.untyped(), 0.0);
            ops.push(CtlOp::LineRamp {
                node: node.untyped(),
                v,
                ms,
            });
        } else {
            ops.push(CtlOp::LineJump {
                node: node.untyped(),
                v,
            });
        }
        Ok(())
    }
}
