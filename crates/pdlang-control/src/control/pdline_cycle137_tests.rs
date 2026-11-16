//! Cycle 137 (w1-pdline, D2): Pd 0.56-5's control `line` (`x_time.c`, `pdctlline.rs`) under `-fcompat=libpd` /
//! `pdlang` on the run-time queue, against an independent model of Pd's object and scheduler (double re-arm times,
//! delivery at 64-sample tick starts). hvcc mode keeps hvcc's `libs/pd/line.pd`. Renders against libpd:
//! `35ea9b65:harness/evidence/pdline-cycle137/RESULTS.md`.

use super::*;
use crate::pdparse::{parse_patch, CompatMode};

fn queue(pd: &str, compat: CompatMode) -> QueuePlan {
    let mut p = parse_patch(pd).expect("parses");
    p.compat = compat;
    ControlPlan::build(&p)
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The (sample, value) of every print `L`.
fn line_prints(tr: &[(u32, String, Vec<TVal>)]) -> Vec<(u32, f32)> {
    tr.iter()
        .filter(|(_, l, _)| l == "L")
        .map(|(t, _, v)| match v.as_slice() {
            [TVal::F(x)] => (*t, *x),
            o => panic!("print L: {o:?}"),
        })
        .collect()
}

/// `loadbang`, then for each `(ms, msg)` a `[delay ms]` -> `[msg(` into `[line <args>]`'s left inlet; the line's
/// output into `[print L]`.
fn patch(args: &str, events: &[(f32, &str)]) -> String {
    let mut s = String::from("#N canvas 0 0 450 300 10;\n#X obj 10 10 loadbang;\n");
    s.push_str(&format!(
        "#X obj 10 300 line{args};\n#X obj 10 330 print L;\n"
    ));
    let mut conns = String::from("#X connect 1 0 2 0;\n");
    for (i, (ms, m)) in events.iter().enumerate() {
        let d = 3 + 2 * i;
        s.push_str(&format!(
            "#X obj {} 100 delay {ms};\n#X msg {} 150 {m};\n",
            40 * i,
            40 * i
        ));
        conns.push_str(&format!(
            "#X connect 0 0 {d} 0;\n#X connect {d} 0 {} 0;\n#X connect {} 0 1 0;\n",
            d + 1,
            d + 1
        ));
    }
    s + &conns
}

/// Pd 0.56-5's `line` (x_time.o, `35ea9b65:harness/evidence/fm3sr-cycle136/line_tick.dis`), in Pd time units, written from
/// the disassembly independently of `pdctlline.rs`: its clock re-arms in double.
struct PdLine {
    t: f32,
    s: f32,
    prev: f64,
    tt: f64,
    inv: f64,
    in1: f64,
    grain: f32,
    got: bool,
    clock: Option<f64>,
}

const U: f64 = 14112.0;

impl PdLine {
    fn new(f: f32, grain: f32) -> Self {
        PdLine {
            t: f,
            s: f,
            prev: 0.0,
            tt: 0.0,
            inv: 1.0,
            in1: 0.0,
            grain,
            got: false,
            clock: None,
        }
    }
    fn val(&self, now: f64) -> f32 {
        (((self.t - self.s) as f64 * self.inv) * (now - self.prev) + self.s as f64) as f32
    }
    fn arm(&mut self, now: f64, ms: f64) {
        if self.grain <= 0.0 {
            self.grain = 20.0;
        }
        let d = if (self.grain as f64) < ms {
            self.grain as f64
        } else {
            ms
        };
        self.clock = Some(now + U * d.max(0.0));
    }
    fn float(&mut self, now: f64, f: f32, out: &mut Vec<(f64, f32)>) {
        if self.got && self.in1 > 0.0 {
            self.s = if now > self.tt { self.t } else { self.val(now) };
            self.prev = now;
            self.tt = now + U * self.in1;
            self.t = f;
            if (now - self.tt) / U > -1e-9 {
                out.push((now, self.t));
            } else {
                out.push((now, self.val(now)));
            }
            self.inv = 1.0 / (self.tt - now);
            let i1 = self.in1;
            self.arm(now, i1);
        } else {
            self.clock = None;
            self.s = f;
            self.t = f;
            out.push((now, f));
        }
        self.got = false;
    }
    fn tick(&mut self, now: f64, out: &mut Vec<(f64, f32)>) {
        self.clock = None;
        let since = (now - self.tt) / U;
        if since > -1e-9 {
            out.push((now, self.t));
        } else {
            out.push((now, self.val(now)));
            self.arm(now, -since);
        }
    }
    fn stop(&mut self, now: f64) {
        self.s = if now >= self.tt {
            self.t
        } else {
            self.val(now)
        };
        self.t = self.s;
        self.clock = None;
    }
    /// One message box's text (as `pd_line_msg` reads it: floats, `stop`, `set f`).
    fn msg(&mut self, now: f64, m: &str, out: &mut Vec<(f64, f32)>) {
        let w: Vec<&str> = m.split_whitespace().collect();
        match w[0] {
            "stop" => self.stop(now),
            "set" => {
                // A_FLOAT: no argument is "bad arguments" (no call)
                if let Some(f) = w.get(1).map(|x| x.parse::<f32>().unwrap()) {
                    self.clock = None;
                    self.t = f;
                    self.s = f;
                }
            }
            _ => {
                let a: Vec<f32> = w.iter().map(|x| x.parse().unwrap()).collect();
                if a.len() >= 2 {
                    self.in1 = a[1] as f64;
                    self.got = true;
                }
                if a.len() >= 3 {
                    self.grain = a[2];
                }
                self.float(now, a[0], out);
            }
        }
    }
}

/// The model's outputs over `ms` at `sr`: messages at `pd_time(0, ms_i)`, clocks, delivered at tick starts in time
/// order (Pd's `sched_tick`: every clock with time < the tick end, `A += TPT`).
fn model(f: f32, grain: f32, events: &[(f32, &str)], sr: f64, ms: f64) -> Vec<(u32, f32)> {
    let mut l = PdLine::new(f, grain);
    let mut ev: Vec<(f64, &str)> = events.iter().map(|(d, m)| (pd_time(0.0, *d), *m)).collect();
    let mut out = Vec::new();
    let tpt = pd_tpt(sr);
    let mut a = 0.0f64;
    while a < ms * U {
        a += tpt;
        loop {
            let e = ev
                .iter()
                .enumerate()
                .filter(|(_, (s, _))| *s < a)
                .min_by(|x, y| x.1 .0.partial_cmp(&y.1 .0).unwrap())
                .map(|(i, (s, _))| (i, *s));
            let c = l.clock.filter(|s| *s < a);
            match (e, c) {
                (Some((i, s)), c) if c.map(|c| s <= c).unwrap_or(true) => {
                    let (_, m) = ev.remove(i);
                    l.msg(s, m, &mut out);
                }
                (_, Some(s)) => l.tick(s, &mut out),
                _ => break,
            }
        }
    }
    out.into_iter()
        .map(|(s, v)| (pd_print_ts(s, sr), v))
        .collect()
}

fn check(args: &str, f: f32, grain: f32, events: &[(f32, &str)], ms: f64) {
    for sr in [48000.0, 44100.0, 22050.0] {
        let want = model(f, grain, events, sr, ms);
        let n = (ms * sr / 1000.0) as u64;
        let pd = patch(args, events);
        let lib = line_prints(&queue(&pd, CompatMode::Libpd).run(sr, n));
        let pdl = line_prints(&queue(&pd, CompatMode::Pdlang).run(sr, n));
        // The run delivers every tick it starts; the model runs to the tick holding `ms`.
        let k = lib.len();
        assert!(
            k + 2 >= want.len() && k > 1,
            "{args} {events:?} at {sr}: {k} of {}",
            want.len()
        );
        for (i, (g, w)) in lib.iter().zip(&want).enumerate() {
            assert_eq!(
                (g.0, g.1.to_bits()),
                (w.0, w.1.to_bits()),
                "libpd {args} {events:?} at {sr}, output {i}: {g:?} vs Pd {w:?}"
            );
        }
        // K4: pdlang mode equals libpd mode with no host offsets.
        assert_eq!(
            pdl.iter()
                .map(|(t, v)| (*t, v.to_bits()))
                .collect::<Vec<_>>(),
            lib.iter()
                .map(|(t, v)| (*t, v.to_bits()))
                .collect::<Vec<_>>(),
            "pdlang {args} {events:?} at {sr}"
        );
    }
}

/// DoD 1: `[line]` 0 -> 1 in 300 ms, grain 20: the value at 60 ms is Pd's `f32(0.2)` = 0.20000000298 (hvcc's
/// float-slope line.pd: 0.20000001788, cycle 136 w4).
#[test]
fn pd_line_ramp_60ms_is_pds() {
    let pd = patch(" 0 20", &[(0.0, "1 300")]);
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for sr in [48000.0, 22050.0] {
            let p = line_prints(&queue(&pd, mode).run(sr, (0.4 * sr) as u64));
            assert_eq!(p[0].1, 0.0);
            assert_eq!(
                p[3].1.to_bits(),
                0.2f32.to_bits(),
                "{mode:?} at {sr}: {:?}",
                p[3]
            );
            assert_eq!(p[3].1 as f64, 0.20000000298023224);
            assert_eq!(p.last().map(|x| x.1), Some(1.0), "{mode:?}");
            assert_eq!(
                p.len(),
                16,
                "{mode:?} at {sr}: 0, 20 .. 280 ms, then 1 at 300 ms"
            );
        }
    }
    check(" 0 20", 0.0, 20.0, &[(0.0, "1 300")], 400.0);
    check(" 0 20", 0.0, 20.0, &[(0.0, "0 0"), (10.0, "1 700")], 800.0);
}

#[test]
fn pd_line_retarget_mid_ramp() {
    check("", 0.0, 0.0, &[(0.0, "1 300"), (50.0, "0 100")], 400.0);
    check(
        " 3 7",
        3.0,
        7.0,
        &[(0.0, "-2 33.3"), (21.7, "10 55.5")],
        200.0,
    );
    // a ramp time that is not a whole number of grains; a retarget after the segment ended
    check(
        " 0 13",
        0.0,
        13.0,
        &[(0.0, "1 30"), (77.1, "0.5 41.9")],
        200.0,
    );
}

#[test]
fn pd_line_jump() {
    check(
        " 0 20",
        0.0,
        20.0,
        &[(0.0, "1 300"), (90.0, "5"), (120.0, "7")],
        400.0,
    );
}

#[test]
fn pd_line_stop() {
    check(
        " 0 20",
        0.0,
        20.0,
        &[(0.0, "1 300"), (90.0, "stop"), (130.0, "0 50")],
        300.0,
    );
}

#[test]
fn pd_line_set() {
    check(
        " 0 20",
        0.0,
        20.0,
        &[(0.0, "1 300"), (90.0, "set 3"), (130.0, "0 50")],
        300.0,
    );
    check(" 0 20", 0.0, 20.0, &[(10.0, "set"), (30.0, "1 40")], 120.0);
}

#[test]
fn pd_line_grain_0_and_negative() {
    // no grain argument: 0, which becomes 20 at the first re-arm
    check("", 0.0, 0.0, &[(0.0, "1 100")], 200.0);
    check(" 0 -4", 0.0, -4.0, &[(0.0, "1 100")], 200.0);
    // the grain from a list's third atom
    check(" 0 20", 0.0, 20.0, &[(0.0, "1 100 7.5")], 200.0);
}

#[test]
fn pd_line_zero_ms_ramp_is_a_jump() {
    check(
        " 0 20",
        0.0,
        20.0,
        &[(0.0, "1 0"), (20.0, "2 -5"), (40.0, "3 50")],
        200.0,
    );
}

/// hvcc mode keeps hvcc's line.pd (C3): its float slope gives 0.20000001788 at 60 ms.
#[test]
fn hvcc_line_pinned() {
    let pd = patch(" 0 20", &[(0.0, "1 300")]);
    let p = line_prints(&queue(&pd, CompatMode::Hvcc).run(48000.0, 19200));
    assert_eq!(p[3].1 as f64, 0.20000001788139343);
}

#[test]
fn pd_line_go_rounds_up() {
    assert_eq!(pd_line_go(-20.0), 20.0);
    let x = 0.1f64; // not an f32
    let g = pd_line_go(-x);
    assert!(g as f64 >= x && ((g as f64) - x) < 1e-8);
    assert_eq!(pd_line_go(-(0.1f32 as f64)), 0.1f32);
    assert!(pd_line_done(0.0) && pd_line_done(-0.9e-9) && !pd_line_done(-1e-9));
}
