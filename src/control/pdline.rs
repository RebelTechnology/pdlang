//! Cycle 107 (w1-linel, B105 step 3 part 3; docs/DESIGN-pd-ticks.md section 1 rule L, section 3 item 5):
//! the reference model of Pd 0.56-5's `line~` under `-fcompat=pdlib`, a copy of `d_ctl.c:92-124` (perform),
//! `:164-184` (float / stop) and `:193` (`x_dspticktomsec`), in Pd's f32 arithmetic.
//!
//! pdlang keeps seven cells per pd-mode `line~` (docs/STATE-ABI.md, "pd mode"): ticksleft (i32), value,
//! inc, target, biginc, the running `f` (f32) and `retarget` (i32). `retarget` is Pd's `x_retarget` flag
//! carrying the ramp's tick count: the message computes `nticks` from its ms (`pd_line_nticks`, the same
//! f32 product Pd's perform computes from `x_inletwas`, which only the message sets) and the kernel's
//! tick-start prologue consumes it, so the retarget and the denormal flush happen in Pd's order.

/// `x_dspticktomsec = s_sr / (1000 * s_n)` with `s_sr` a `t_float` and `s_n = 64` (`d_ctl.c:193`).
pub fn pd_line_dtm(sr: f64) -> f32 {
    (sr as f32) / 64000.0f32
}

/// `nticks = x_inletwas * x_dspticktomsec; if (!nticks) nticks = 1` (`d_ctl.c:101-102`): an f32 product
/// truncated to int. `ms` must be > 0 (a ramp; `ms <= 0` is a jump, `pd_line_is_ramp`).
pub fn pd_line_nticks(ms: f32, sr: f64) -> i32 {
    let n = (ms * pd_line_dtm(sr)) as i32;
    if n == 0 {
        1
    } else {
        n
    }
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
        match ms {
            Some(ms) if pd_line_is_ramp(ms) => self.ramp(v, pd_line_nticks(ms, sr)),
            _ => self.jump(v),
        }
    }

    /// The ramp branch: `x_target = f; x_retarget = 1; x_inletwas = ms` (nticks precomputed).
    pub fn ramp(&mut self, v: f32, nticks: i32) {
        self.target = v;
        self.retarget = nticks;
    }

    /// The jump branch: `x_target = x_value = f; x_ticksleft = x_retarget = 0`.
    pub fn jump(&mut self, v: f32) {
        self.target = v;
        self.value = v;
        self.ticksleft = 0;
        self.retarget = 0;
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
        let lo = now & 63;
        if lo == 0 {
            if pd_bigorsmall(self.value) {
                self.value = 0.0;
            }
            if self.retarget != 0 {
                let n = self.retarget;
                self.ticksleft = n;
                self.biginc = (self.target - self.value) / (n as f32);
                self.inc = (1.0f32 / 64.0) * self.biginc;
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
        if lo == 63 && self.ticksleft != 0 {
            self.value += self.biginc;
            self.ticksleft -= 1;
        }
        y
    }
}
