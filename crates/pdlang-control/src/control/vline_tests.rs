//! The ring model of `vline~` ([`super`]) against a direct port of `d_ctl.c:217-425` with Pd's unbounded linked list.

use super::*;

#[derive(Clone, Copy, Debug)]
struct Seg {
    tt: f64,
    st: f64,
    target: f32,
}

/// `t_vline` as d_ctl.c keeps it, the list a `Vec` (head first).
#[derive(Clone, Debug)]
struct RefVline {
    value: f64,
    inc: f64,
    targettime: f64,
    target: f32,
    inlet1: f32,
    inlet2: f32,
    list: Vec<Seg>,
}

impl RefVline {
    fn new() -> Self {
        RefVline {
            value: 0.0,
            inc: 0.0,
            targettime: 1e20,
            target: 0.0,
            inlet1: 0.0,
            inlet2: 0.0,
            list: Vec::new(),
        }
    }

    fn stop(&mut self) {
        self.list.clear();
        self.inc = 0.0;
        self.inlet1 = 0.0;
        self.inlet2 = 0.0;
        self.target = self.value as f32;
        self.targettime = 1e20;
    }

    fn float(&mut self, f: f32, timenow: f64) {
        let inlet1 = if self.inlet1 > 0.0 { self.inlet1 } else { 0.0 };
        let inlet2 = self.inlet2;
        let starttime = timenow + inlet2 as f64;
        let f = if pd_bigorsmall(f) { 0.0 } else { f };
        if inlet2 < 0.0 {
            self.value = f as f64;
            self.stop();
            return;
        }
        let snew = Seg {
            tt: starttime + inlet1 as f64,
            st: starttime,
            target: f,
        };
        let n = self.list.len();
        let tail = self.list.last().copied();
        if tail.is_some_and(|t| {
            t.st < starttime || (t.st == starttime && t.tt <= t.st && inlet1 > 0.0)
        }) {
            self.list.push(snew);
        } else if n == 0
            || self.list[0].st > starttime
            || (self.list[0].st == starttime
                && (self.list[0].tt > self.list[0].st || inlet1 <= 0.0))
        {
            self.list.clear();
            self.list.push(snew);
        } else {
            let mut at = n;
            for k in 1..n {
                let s2 = self.list[k];
                if s2.st > starttime || (s2.st == starttime && (s2.tt > s2.st || inlet1 <= 0.0)) {
                    at = k;
                    break;
                }
            }
            self.list.truncate(at);
            self.list.push(snew);
        }
        self.inlet1 = 0.0;
        self.inlet2 = 0.0;
    }

    /// `vline_tilde_perform` over 64 samples at logical time `lt` (ms).
    fn perform(&mut self, lt: f64, msecpersamp: f64, out: &mut Vec<f32>) {
        let mut f = self.value;
        let mut inc = self.inc;
        let mut timenow = lt - 64.0 * msecpersamp;
        for _ in 0..64 {
            let timenext = timenow + msecpersamp;
            while let Some(s) = self.list.first().copied() {
                if s.st.partial_cmp(&timenext) != Some(std::cmp::Ordering::Less) {
                    break;
                }
                if self.targettime <= timenext {
                    f = self.target as f64;
                }
                if s.tt <= s.st {
                    f = s.target as f64;
                    inc = 0.0;
                } else {
                    let incpermsec = (s.target as f64 - f) / (s.tt - s.st);
                    f += (timenext - s.st) * incpermsec;
                    inc = incpermsec * msecpersamp;
                }
                self.inc = inc;
                self.target = s.target;
                self.targettime = s.tt;
                self.list.remove(0);
            }
            if self.targettime <= timenext {
                f = self.target as f64;
                inc = 0.0;
                self.inc = 0.0;
                self.targettime = 1e20;
                out.push(f as f32);
            } else {
                out.push(f as f32);
                f += inc;
            }
            timenow = timenext;
        }
        self.value = f;
    }
}

/// One event of a script: at tick `tick`, offset `ms` into it (logical time `tick * TICK + ms`), a float into an
/// inlet or a `stop`.
#[derive(Clone, Copy, Debug)]
enum Ev {
    F(u32, f64, u32, f32),
    Stop(u32),
}

const SR: f64 = 48000.0;
const TICK: f64 = 18816.0;

/// Pd's logical time (ms) of tick `k`'s end, as Pd's clock adds `TPT` (Pd units) per tick.
fn tick_end(k: u32) -> f64 {
    (k as f64 + 1.0) * TICK / 14112.0
}

/// Both models through `ticks` ticks: their output samples and whether the cell model dropped a segment.
fn run(cap: u32, evs: &[Ev], ticks: u32) -> (Vec<f32>, Vec<f32>, bool) {
    let msp = 1000.0 / SR;
    let mut r = RefVline::new();
    let mut c = vline_init_cells(cap);
    let (mut ro, mut co, mut dropped) = (Vec::new(), Vec::new(), false);
    for k in 0..ticks {
        let start = k as f64 * TICK;
        for e in evs {
            match *e {
                Ev::F(t, ms, inlet, v) if t == k => {
                    let now = (start + ms * 14112.0) / 14112.0;
                    match inlet {
                        0 => {
                            r.float(v, now);
                            dropped |= vline_float(&mut c, cap, v, now);
                        }
                        1 => {
                            r.inlet1 = v;
                            c[VL_IN1 as usize] = v;
                        }
                        _ => {
                            r.inlet2 = v;
                            c[VL_IN2 as usize] = v;
                        }
                    }
                }
                Ev::Stop(t) if t == k => {
                    r.stop();
                    vline_stop(&mut c);
                }
                _ => {}
            }
        }
        r.perform(tick_end(k), msp, &mut ro);
        for i in 0..64 {
            let tick = (i == 0).then(|| tick_end(k));
            co.push(vline_sample(&mut c, cap, tick, msp));
        }
    }
    (ro, co, dropped)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// A float with its ramp time and delay (`<f> <ramp> <delay>` as a list: the right inlets first).
fn seg3(t: u32, ms: f64, f: f32, ramp: f32, delay: f32) -> [Ev; 3] {
    [
        Ev::F(t, ms, 2, delay),
        Ev::F(t, ms, 1, ramp),
        Ev::F(t, ms, 0, f),
    ]
}

fn same(evs: &[Ev], ticks: u32) -> Vec<f32> {
    let (r, c, dropped) = run(VLINE_MIN_CAP, evs, ticks);
    assert!(!dropped);
    assert_eq!(bits(&r), bits(&c));
    c
}

#[test]
fn keep_appends_after_a_later_tail() {
    let st = |k: u32| [0.0, 5.0][k as usize];
    let tt = |k: u32| [1.0, 6.0][k as usize];
    assert_eq!(vline_keep(2, 7.0, 1.0, &st, &tt), 2);
    // An equal start after an instantaneous tail appends only for a ramp.
    let tt0 = |k: u32| [1.0, 5.0][k as usize];
    assert_eq!(vline_keep(2, 5.0, 1.0, &st, &tt0), 2);
    assert_eq!(vline_keep(2, 5.0, 0.0, &st, &tt0), 1);
}

#[test]
fn keep_supplants_the_head_or_replaces_from_the_first_later() {
    let st = |k: u32| [2.0, 5.0, 9.0][k as usize];
    let tt = |k: u32| [3.0, 6.0, 9.0][k as usize];
    assert_eq!(vline_keep(0, 1.0, 1.0, &st, &tt), 0);
    assert_eq!(vline_keep(3, 1.0, 1.0, &st, &tt), 0);
    // An equal start supplants a ramp head.
    assert_eq!(vline_keep(3, 2.0, 1.0, &st, &tt), 0);
    assert_eq!(vline_keep(3, 4.0, 1.0, &st, &tt), 1);
    // Equal to the second (a ramp): replaced; equal to the third (instantaneous): kept for a ramp only.
    assert_eq!(vline_keep(3, 5.0, 1.0, &st, &tt), 1);
    assert_eq!(vline_keep(3, 9.0, 1.0, &st, &tt), 3);
    assert_eq!(vline_keep(3, 9.0, 0.0, &st, &tt), 2);
}

#[test]
fn a_ramp_with_and_without_delay_matches_pd() {
    let mut evs = vec![Ev::F(0, 0.0, 0, 0.0)];
    evs.extend(seg3(0, 0.0, 1.0, 20.0, 0.0));
    evs.extend(seg3(0, 0.0, 0.5, 10.0, 5.0));
    evs.extend(seg3(0, 0.0, 0.25, 0.0, 30.0));
    let out = same(&evs, 40);
    // The jump and the ramp share the start: the ramp is appended and slides from the first sample's end.
    assert_eq!(out[0], (1000.0f64 / SR / 20.0) as f32);
    assert_eq!(*out.last().unwrap(), 0.25);
}

#[test]
fn delays_mid_tick_and_between_samples_match_pd() {
    let mut evs = Vec::new();
    evs.extend(seg3(1, 0.7, 1.0, 3.1, 0.0));
    evs.extend(seg3(2, 0.3, -0.5, 1.3, 0.01));
    evs.extend(seg3(3, 1.1, 0.75, 0.0, 0.0104));
    evs.extend(seg3(4, 0.0, 0.2, 0.33, 0.6667));
    same(&evs, 12);
}

#[test]
fn equal_start_times_supplant_or_append_as_pd() {
    let mut evs = Vec::new();
    // An instantaneous segment at +2 ms, then a ramp at the same start (appended: jump and slide).
    evs.extend(seg3(0, 0.0, 1.0, 0.0, 2.0));
    evs.extend(seg3(0, 0.0, 0.0, 4.0, 2.0));
    // A ramp at +10 ms, then another at the same start (supplants it).
    evs.extend(seg3(3, 0.0, 0.5, 3.0, 10.0));
    evs.extend(seg3(3, 0.0, -1.0, 2.0, 10.0));
    same(&evs, 30);
}

#[test]
fn negative_delay_and_stop_match_pd() {
    let mut evs = Vec::new();
    evs.extend(seg3(0, 0.0, 1.0, 50.0, 0.0));
    evs.extend(seg3(0, 0.0, 0.4, 5.0, 20.0));
    evs.extend(seg3(10, 0.5, 0.3, 0.0, -1.0));
    evs.extend(seg3(12, 0.0, 1.0, 30.0, 0.0));
    evs.push(Ev::Stop(20));
    same(&evs, 30);
}

#[test]
fn right_inlets_reset_after_each_float() {
    let evs = [
        Ev::F(0, 0.0, 1, 10.0),
        Ev::F(0, 0.0, 2, 3.0),
        Ev::F(0, 0.0, 0, 1.0),
        Ev::F(2, 0.0, 0, 0.5),
        Ev::F(5, 0.0, 1, -4.0),
        Ev::F(5, 0.0, 0, 0.1),
    ];
    same(&evs, 12);
}

#[test]
fn a_seeded_random_script_matches_pd() {
    let mut s: u32 = 12345;
    let mut next = || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        s >> 8
    };
    let mut evs = Vec::new();
    for t in 0..200u32 {
        if next() % 3 == 0 {
            let ms = (next() % 1333) as f64 / 1000.0;
            let f = (next() % 2000) as f32 / 1000.0 - 1.0;
            let ramp = [0.0, 0.5, 3.0, 17.3][(next() % 4) as usize];
            let delay = [0.0, 0.0104, 1.0, 7.7, -1.0][(next() % 5) as usize];
            evs.extend(seg3(t, ms, f, ramp, delay));
        }
    }
    same(&evs, 220);
}

#[test]
fn an_insertion_past_the_cap_drops_the_new_segment() {
    let cap = 4;
    let mut evs = Vec::new();
    for k in 0..6 {
        evs.extend(seg3(0, 0.0, k as f32, 1.0, 1.0 + k as f32));
    }
    let (r, c, dropped) = run(cap, &evs, 20);
    assert!(dropped);
    // The first four segments are Pd's; the dropped fifth and sixth (at 5 and 6 ms) move the tail.
    let five_ms = (5.0 * SR / 1000.0) as usize;
    assert_eq!(bits(&r[..five_ms]), bits(&c[..five_ms]));
    assert_eq!(*c.last().unwrap(), 3.0);
    assert_eq!(*r.last().unwrap(), 5.0);
    // Within the cap nothing is dropped.
    let (_, _, d4) = run(cap, &evs[..12], 20);
    assert!(!d4);
}

#[test]
fn the_cap_counts_a_message_box_s_segments() {
    let src = "#N canvas 0 0 450 300 12;\n#X msg 10 10 1 \\, 2 \\, 3;\n#X obj 10 40 vline~;\n#X connect 0 0 1 0;\n";
    let p = libpd_patch(src);
    let n = p.nodes.iter().find(|n| n.name == "vline~").unwrap();
    assert_eq!(vline_cap(&p, n), VLINE_MIN_CAP);
    assert!(q_vline_target(&p, n));
    let many: String = (0..40).map(|i| format!("{} \\, ", i)).collect();
    let src = format!(
        "#N canvas 0 0 450 300 12;\n#X msg 10 10 {}9;\n#X obj 10 40 vline~;\n#X connect 0 0 1 0;\n",
        many
    );
    let p = libpd_patch(&src);
    let n = p.nodes.iter().find(|n| n.name == "vline~").unwrap();
    assert_eq!(vline_cap(&p, n), 41);
}

fn libpd_patch(src: &str) -> pdlang_front::pdparse::Patch {
    let mut p = pdlang_front::pdparse::parse_patch(src).expect("parses");
    p.compat = pdlang_front::pdparse::CompatMode::Libpd;
    p
}

const LOAD_SEQ: &str = "#N canvas 0 0 450 300 12;\n#X obj 10 10 loadbang;\n#X msg 10 40 0 \\, 1 20 \\, 0.5 10 5 \\, stop;\n\
#X obj 10 70 vline~;\n#X obj 10 100 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

#[test]
fn a_load_time_sequence_builds_on_the_queue_in_the_pd_modes_only() {
    use crate::control::{ControlPlan, QStmt};
    for mode in [
        pdlang_front::pdparse::CompatMode::Libpd,
        pdlang_front::pdparse::CompatMode::Pdlang,
    ] {
        let mut p = pdlang_front::pdparse::parse_patch(LOAD_SEQ).expect("parses");
        p.compat = mode;
        let q = ControlPlan::build(&p)
            .expect("lowers")
            .expect("engaged")
            .queue
            .expect("a run-time queue plan");
        assert_eq!(q.vline_cells.len(), 1, "{:?}", mode);
        let (_, c, cap) = q.vline_cells[0];
        assert_eq!(cap, VLINE_MIN_CAP);
        let init = &q.cells[c.index()..(c.get() + vline_words(cap)) as usize];
        assert_eq!(init, &vline_init_cells(cap)[..]);
        // The loadbang's body: three floats (the list's right atoms stored first) and a stop, in order.
        fn walk(b: &[QStmt], out: &mut Vec<Option<()>>) {
            for s in b {
                match s {
                    QStmt::PdVline { f, .. } => out.push(f.as_ref().map(|_| ())),
                    QStmt::If(_, a, b) => {
                        walk(a, out);
                        walk(b, out);
                    }
                    _ => {}
                }
            }
        }
        let mut seen = Vec::new();
        for t in &q.targets {
            walk(&t.body, &mut seen);
        }
        assert_eq!(seen, vec![Some(()), Some(()), Some(()), None], "{:?}", mode);
    }
    let mut p = pdlang_front::pdparse::parse_patch(LOAD_SEQ).expect("parses");
    p.compat = pdlang_front::pdparse::CompatMode::Hvcc;
    let e = crate::control::ControlPlan::build(&p).expect_err("hvcc mode refuses vline~");
    assert!(e.text().contains("vline~"), "{}", e);
}

#[test]
fn a_signal_into_vline_is_refused_by_name() {
    let src = "#N canvas 0 0 450 300 12;\n#X obj 10 10 sig~ 1;\n#X obj 10 70 vline~;\n#X obj 10 100 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = libpd_patch(src);
    let n = p.nodes.iter().find(|n| n.name == "vline~").unwrap();
    assert!(!q_vline_target(&p, n));
    let e = vline_shape_refusal(&p, n).expect("refused");
    assert!(e.contains("a signal into inlet 0"), "{}", e);
}
