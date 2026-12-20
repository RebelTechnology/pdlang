//! libpd / pdlang mode: vanilla Pd's `clone` (src/g_clone.c at f009fd8d) of an abstraction, expanded by the loader into one `[pd]` sub-patch of vanilla boxes that does what the class does (docs/DESIGN-clone.md 3.2).
//!
//! `clone [-s <start>] [-x] <name> <n> [args...]` (or the count before the name) makes `n` instances of the
//! abstraction `name`, instance `j`'s `$1` the number `start + j` (none with `-x`) and its next `$` the arguments
//! (`clone_new`, `clone_setn`). The box has the abstraction's inlets and outlets. A message `<k> ...` into an inlet
//! goes to that inlet of instance `k - start`, the number removed (`clone_in_list`), and `all ...` to that inlet of
//! every instance, instance 0 first (`clone_in_all`, `clone_in_this`, which drops an `all` with nothing after it);
//! every message an instance sends leaves the clone's outlet as one list led by its instance number
//! (`clone_out_anything`). `next`, `this` and `set` use the clone's round-robin phase (`clone_in_next`,
//! `clone_in_this`, `clone_in_set`). Anything else is dropped: Pd posts an error, or for `vis` opens a window.
//!
//! A signal inlet or outlet of the abstraction is one of the clone: the input signal reaches every instance and the
//! clone's output is the sum of the instances' (`clone_dsp`), built as an `inlet~` into each instance and a `[+~]`
//! chain in instance order into an `outlet~` ([`router`]). A message into a signal inlet or out of a signal outlet
//! goes through the sub-patch's `inlet~` / `outlet~`, which the lowering refuses as it refuses such a message in any
//! sub-patch. The control ports are routed as follows.
//!
//! The sub-patch ([`router`]) holds, in box order, one `inlet` (or `inlet~`) per inlet, the `n` instances, then per control inlet
//! `[route all]` -> `[route bang]` (an `all` with nothing after it reaches it as a bang, which it drops; when no
//! source of the clone can send a bare `all`, left out, [`Paths`]) ->
//! `[t a ... a]` (instance 0 on its rightmost outlet, so first) and the reject outlet of `[route all]` -> `[route
//! start ... start+n-1]` (`route` sends a list whose first float matches its argument without that float, a selector
//! after it as the selector, as `clone_in_list` does) into the instances, and per outlet and instance `[list prepend
//! <its number>]` into one `outlet`, which makes what `clone_out_anything` makes (a list, a float, a bang, a symbol
//! and a selector message, each led by the number). When a message box wired to the clone sends `next`, `this` or
//! `set`, or any other box (an `[r]`, a `[t a]`, whose messages are known only at run time) is wired to it, the
//! phase's boxes follow ([`phase_boxes`]); a clone fed only by message boxes that send none of them has no phase.
//! A clone fed by such another box is warned of ([`run_time_source_text`]): the refusals below cannot read its
//! messages.
//!
//! Refused: the multichannel flags `-d` / `-di` / `-do`; a count or a start that is not an integer written in the
//! patch (after its parent's `$` arguments), a start outside 0 to 2^24 or a count below 1; an abstraction that is
//! not found or is a built-in class; and a message box wired to a control inlet of the clone whose message starts with a method of the clone's inlet this expansion does not build (`fwd`, `resize`), is
//! `all` followed by `bang` or by a bare `list` while the router keeps `all`'s `[route bang]` (which cannot tell them
//! from a bare `all`), `next` / `this` followed by `bang` or by a bare `list` while it keeps the phase's (the same),
//! or `set` of a symbol or of nothing. A bare `clone` is Pd's empty box: no instance, no inlet and no outlet.

use crate::diag::Code;

/// The class name.
pub const CLASS: &str = "clone";

/// The highest instance number `route` matches exactly: every integer up to 2^24 is a binary32 float.
const MAX_NUMBER: i64 = 1 << 24;

/// A `clone` box's creation arguments, read as `clone_new` reads them.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// `-s`: the first instance's number.
    pub start: i64,
    /// `-x`: no instance number before the arguments.
    pub suppress: bool,
    /// The abstraction.
    pub name: String,
    /// The number of instances.
    pub n: usize,
    /// The creation arguments after the name and the count.
    pub args: Vec<String>,
    /// The index in the box's arguments of the first of `args`.
    pub args_at: usize,
}

/// What a `clone` box's arguments make.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    /// No argument: Pd's empty clone.
    Empty,
    Spec(Spec),
}

/// A refusal of the box: its code and text.
pub type Refusal = (Code, String);

fn usage(why: &str) -> Refusal {
    (
        Code::BadArgument,
        format!(
            "clone: {}: vanilla Pd posts \"usage: clone [flags] <name> <number> [arguments]\" and creates no box",
            why
        ),
    )
}

/// An integer written as `t` (a Pd float with no fraction), if it is one.
fn integer(t: &str) -> Option<i64> {
    let v = crate::pdlex::pd_float_text(t)?;
    (v.fract() == 0.0 && v.abs() <= 1e15).then_some(v as i64)
}

/// Is `t` a symbol atom (not a Pd float)?
fn is_symbol(t: &str) -> bool {
    crate::pdlex::pd_float_text(t).is_none()
}

/// The box's arguments (the atoms after the class, `$`-resolved), read as `clone_new` reads them
/// (src/g_clone.c:609-662): the flags, then the name and the count in either order, then the arguments.
pub fn read(atoms: &[String]) -> Result<Read, Refusal> {
    if atoms.is_empty() {
        return Ok(Read::Empty);
    }
    let mut at = 0;
    let mut start = 0i64;
    let mut suppress = false;
    while at < atoms.len() && is_symbol(&atoms[at]) && atoms[at].starts_with('-') {
        match atoms[at].as_str() {
            "-s" if atoms.get(at + 1).is_some_and(|t| !is_symbol(t)) => {
                let t = &atoms[at + 1];
                match integer(t) {
                    Some(s) if (0..=MAX_NUMBER).contains(&s) => start = s,
                    _ => {
                        return Err((
                            Code::BadArgument,
                            format!(
                                "clone: the first instance number (`-s {}`) must be an integer from 0 to {}, \
                                 written in the patch",
                                t, MAX_NUMBER
                            ),
                        ))
                    }
                }
                at += 2;
            }
            "-x" => {
                suppress = true;
                at += 1;
            }
            f @ ("-d" | "-di" | "-do") => {
                return Err((
                    Code::ClassNotLowered,
                    format!(
                        "clone: the flag `{}` (multichannel signals) is not lowered by pdlang",
                        f
                    ),
                ))
            }
            "-s" => return Err(usage("`-s` is not followed by a number")),
            f => return Err(usage(&format!("`{}` is not a flag of `clone`", f))),
        }
    }
    let rest = &atoms[at..];
    if rest.len() < 2 {
        return Err(usage("no abstraction name and number of instances"));
    }
    // `atom_getfloatarg` reads a symbol as 0: a symbol second is the name, whatever the first is
    let (count, name) = if is_symbol(&rest[1]) {
        (&rest[0], &rest[1])
    } else if is_symbol(&rest[0]) {
        (&rest[1], &rest[0])
    } else {
        return Err(usage("no abstraction name"));
    };
    let n = match integer(count) {
        Some(n) if n >= 1 && (n as u64) <= MAX_NUMBER as u64 => n as usize,
        _ => {
            return Err((
                Code::BadArgument,
                format!(
                    "clone: the number of instances must be an integer of 1 or more, written in the patch \
                     (`{}` here)",
                    count
                ),
            ))
        }
    };
    if start + n as i64 - 1 > MAX_NUMBER {
        return Err((
            Code::BadArgument,
            format!(
                "clone: the instance numbers {} to {} pass {}, past which `route` does not match a float exactly",
                start,
                start + n as i64 - 1,
                MAX_NUMBER
            ),
        ));
    }
    Ok(Read::Spec(Spec {
        start,
        suppress,
        name: name.clone(),
        n,
        args: rest[2..].to_vec(),
        args_at: at + 2,
    }))
}

impl Spec {
    /// The `$1..` of instance `j`: its number, then the arguments (the arguments alone with `-x`).
    pub fn instance_args(&self, j: usize) -> Vec<String> {
        let own = (!self.suppress).then(|| (self.start + j as i64).to_string());
        own.into_iter().chain(self.args.iter().cloned()).collect()
    }
}

/// Does one of `messages` (a message box wired into a clone, each message its atoms' text) send a method of the
/// round-robin phase (`next`, `this`, `set`)? The router builds the phase then, and for a clone fed by any box
/// that is not a message box.
pub fn sends_phase(messages: &[Vec<String>]) -> bool {
    messages
        .iter()
        .any(|m| matches!(m.first().map(String::as_str), Some("next" | "this" | "set")))
}

/// What one of the router's paths does with a bang or an empty list after its method: `all`'s (one per inlet), and
/// the phase's `this` path, which `next` takes after its step. `[route all]` and `[route next this set]` send what
/// follows the method on, so a bare `all`, `next` or `this` leaves them as an empty list, for which Pd sends nothing
/// (`clone_in_this` returns on no argument); `bang` with or without arguments as a bang, and a bare `list` as an
/// empty list, which Pd sends to the instances as they are. A `bang` with arguments needs no box of its own: the
/// path's `[t a]`, as every box, takes it as a bang (`pd_typedmess`, src/m_class.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// `[route bang]` drops the bang and the empty list: a bare method may reach the path.
    Drop,
    /// Straight on: `[t a]` and the instance's `inlet` pass a bang and an empty list as they are.
    Pass,
}

/// The router's two paths ([`After`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paths {
    pub all: After,
    pub this: After,
}

impl Paths {
    /// The paths a clone needs whose message boxes send `boxes` (each box's messages, each its atoms' text): a
    /// path drops when one of the messages may be its bare method or the clone has another source (`run_time`),
    /// whose messages are known only at run time; else it passes. A one-atom message holding a `$` may be any
    /// method.
    pub fn of<'a>(boxes: impl IntoIterator<Item = &'a [Vec<String>]>, run_time: bool) -> Paths {
        let (mut bare_all, mut bare_this) = (run_time, run_time);
        for m in boxes.into_iter().flatten() {
            if let [a] = m.as_slice() {
                let any = a.contains('$');
                bare_all |= any || a == "all";
                bare_this |= any || a == "next" || a == "this";
            }
        }
        let after = |bare: bool| if bare { After::Drop } else { After::Pass };
        Paths {
            all: after(bare_all),
            this: after(bare_this),
        }
    }
}

/// Is `m` a method followed by `bang` (with or without arguments) or by a bare `list`, which a dropping path
/// ([`After::Drop`]) cannot tell from the bare method?
fn bang_led(m: &[String]) -> bool {
    m.get(1).is_some_and(|a| a == "bang") || bare_list(m)
}

/// Is `m` a method followed by a bare `list`?
fn bare_list(m: &[String]) -> bool {
    m.len() == 2 && m[1] == "list"
}

/// The refusal of a message box whose messages are `messages` (each its atoms' text) wired into a clone whose router
/// has `paths`, when one of them is a method of the clone's inlet the expansion does not build (`clone_in_class`,
/// src/g_clone.c:765-781), or one it builds but cannot tell from another.
pub fn message_refusal(messages: &[Vec<String>], paths: Paths) -> Option<Refusal> {
    for m in messages {
        let Some(first) = m.first() else {
            continue;
        };
        let why = match first.as_str() {
            "resize" => ": the number of instances is fixed when the patch is loaded",
            "next" | "this" if paths.this == After::Drop && bang_led(m) => {
                return Some((
                    Code::ClassNotLowered,
                    format!(
                        "clone: a message `{} {}` to a clone is not lowered by pdlang: the expansion cannot tell \
                         it from a bare `{}`, for which vanilla Pd sends nothing",
                        first, m[1], first
                    ),
                ))
            }
            // `clone_in_set` takes a float: Pd posts "Bad arguments" for a symbol and keeps the phase, where
            // `[t f]` makes `symbol x` a 0
            "set" if m.get(1).is_some_and(|a| is_symbol(a) && !a.starts_with('$')) => {
                return Some((
                    Code::ClassNotLowered,
                    "clone: a message `set` with a symbol argument to a clone is not lowered by pdlang: vanilla Pd \
                     posts \"Bad arguments for message 'set' to object 'clone-inlet'\" and keeps the phase"
                        .to_string(),
                ))
            }
            // the float is not optional (`A_FLOAT`): a bare `set` is the same error, where `[t f]` makes it a 0
            "set" if m.len() == 1 => {
                return Some((
                    Code::ClassNotLowered,
                    "clone: a message `set` with no argument to a clone is not lowered by pdlang: vanilla Pd posts \
                     \"Bad arguments for message 'set' to object 'clone-inlet'\" and keeps the phase"
                        .to_string(),
                ))
            }
            "fwd" => "",
            "all" if paths.all == After::Drop && bang_led(m) => {
                return Some((
                    Code::ClassNotLowered,
                    format!(
                        "clone: a message `all {}` to a clone is not lowered by pdlang: the expansion cannot tell \
                         it from a bare `all`, which vanilla Pd drops",
                        m[1]
                    ),
                ))
            }
            _ => continue,
        };
        return Some((
            Code::ClassNotLowered,
            format!(
                "clone: a message `{}` to a clone is not lowered by pdlang{}",
                first, why
            ),
        ));
    }
    None
}

/// The text of the `clone-run-time-source` warning of the clone box written `clone` fed by `sources` (each a box
/// that is not a message box, as `` `r cx` (line 5) ``), whose messages the loader cannot read: what the router does
/// unlike `clone_in_class` with a message from them. `[route all]`, `[route next this set]` and the instance
/// numbers' `[route]` drop `fwd` and `resize`; the phase's and `all`'s `[route bang]` drop a `bang` or a bare `list`
/// after `all`, `next` or `this` (a `next` still steps the phase), which Pd sends to the instances; `set`'s `[t f]`
/// makes a bare `set` and `set symbol ...` a 0, where Pd's `A_FLOAT` method posts "Bad arguments" and keeps the
/// phase. `set` followed by another symbol is a message `[t f]` does not convert: the phase is kept as in Pd.
pub fn run_time_source_text(clone: &str, sources: &[String]) -> String {
    format!(
        "`{}` takes messages known only at run time from {}: pdlang drops `fwd` and `resize`, and a `bang` or a \
         bare `list` after `all`, `next` or `this` (vanilla Pd forwards, resizes or sends the bang), and reads a \
         bare `set` or `set symbol ...` as phase 0 (Pd keeps the phase)",
        clone,
        sources.join(", ")
    )
}

/// Which of an abstraction's inlets and outlets are signal ones, in Pd's port order: `boxes` are the root canvas's
/// `inlet` / `inlet~` / `outlet` / `outlet~` boxes in file order as (class, x); ports are ranked by x, equal x in
/// reverse file order (`canvas_resortinlets`, src/g_canvas.c).
pub fn port_kinds(boxes: &[(&str, f64)]) -> (Vec<bool>, Vec<bool>) {
    let side = |names: [&str; 2]| -> Vec<bool> {
        let mut v: Vec<(f64, usize, bool)> = boxes
            .iter()
            .enumerate()
            .filter(|(_, (c, _))| names.contains(c))
            .map(|(i, (c, x))| (*x, i, c.ends_with('~')))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        v.into_iter().map(|(_, _, s)| s).collect()
    };
    (side(["inlet", "inlet~"]), side(["outlet", "outlet~"]))
}

/// The records (without their `;`) of the sub-patch of a clone of `n` instances numbered from `start`, `inlets` and
/// `outlets` the abstraction's ports: `head` the `inlet` boxes (box 0 ..), which the `n` instances follow, then
/// `tail`, the router's boxes and every connection.
pub struct Router {
    pub head: Vec<String>,
    pub tail: Vec<String>,
}

/// The router of [`Router`]. An abstraction with no inlet gets one `inlet` wired to nothing: Pd's clone has one
/// inlet then, which drops every message but the clone's methods (src/g_clone.c:683, `clone_in_list` and
/// `clone_in_this` return when the abstraction has no inlet).
///
/// The number of boxes a path's `after` adds ([`after_boxes`]).
fn after_len(after: After) -> usize {
    match after {
        After::Drop => 1,
        After::Pass => 0,
    }
}

/// The box a path whose boxes are numbered from `first` is entered by: its first box, or `to` when it has none.
fn after_entry(after: After, first: usize, to: usize) -> usize {
    if after == After::Pass {
        to
    } else {
        first
    }
}

/// A path's boxes, numbered from `first` at (x, y) and below, and their wires into box `to` (what enters the path
/// is wired to [`after_entry`] by the caller): `[route bang]`, its reject outlet into `to` ([`After::Drop`]), or
/// none ([`After::Pass`]).
fn after_boxes(
    after: After,
    objs: &mut Vec<String>,
    wires: &mut Vec<String>,
    (x, y): (usize, usize),
    first: usize,
    to: usize,
) {
    if after != After::Pass {
        objs.push(format!("#X obj {} {} route bang", x, y));
        wires.push(format!("#X connect {} 1 {} 0", first, to));
    }
}

/// With `phase` (the phase Pd holds when the patch is loaded: n-1, or what the box's last `#A set` record left) the
/// router also takes `next`, `this` and `set` ([`phase_boxes`]), its boxes after all the others; `paths` says what
/// its `all` and `this` paths do with a bang or an empty list.
///
/// `inlets` and `outlets` are the ports' kinds in Pd's order ([`port_kinds`], `true` a signal port). A signal inlet
/// is an `inlet~` wired straight into that inlet of every instance (`clone_dsp`, src/g_clone.c:541-561, gives each
/// instance the clone's input signal); a signal outlet an `outlet~` fed by a chain of `[+~]` in instance order,
/// instance 0 and 1 into the first, each next instance with the sum so far into the next (`clone_dsp` copies
/// instance 0's output and adds each later one to it, :573-597), instance 0 straight into it when there is one. The
/// router's control boxes are only those of the control ports.
pub fn router(
    inlets: &[bool],
    outlets: &[bool],
    n: usize,
    start: i64,
    phase: Option<i64>,
    paths: Paths,
) -> Router {
    let boxes = inlets.len().max(1);
    let head = (0..boxes)
        .map(|k| {
            let tilde = if inlets.get(k) == Some(&true) {
                "~"
            } else {
                ""
            };
            format!("#X obj {} 10 inlet{}", 10 + 100 * k, tilde)
        })
        .collect();
    let mut objs: Vec<String> = Vec::new();
    let mut wires: Vec<String> = Vec::new();
    let inst = |j: usize| boxes + j;
    let mut next = boxes + n;
    let numbers: Vec<String> = (0..n).map(|j| (start + j as i64).to_string()).collect();
    // each control inlet's `[route all]`, which the phase's `[route next this set]` feeds in place of the inlet
    let mut alls = Vec::new();
    for (k, &signal) in inlets.iter().enumerate() {
        if signal {
            for j in 0..n {
                wires.push(format!("#X connect {} 0 {} {}", k, inst(j), k));
            }
            continue;
        }
        let x = 10 + 100 * k;
        let all = next;
        objs.push(format!("#X obj {} 40 route all", x));
        alls.push((k, wires.len(), all));
        wires.push(format!("#X connect {} 0 {} 0", k, all));
        let t = all + 1 + after_len(paths.all);
        wires.push(format!(
            "#X connect {} 0 {} 0",
            all,
            after_entry(paths.all, all + 1, t)
        ));
        after_boxes(paths.all, &mut objs, &mut wires, (x, 70), all + 1, t);
        let num = t + 1;
        objs.push(format!("#X obj {} 100 t{}", x, " a".repeat(n)));
        objs.push(format!("#X obj {} 130 route {}", x, numbers.join(" ")));
        wires.push(format!("#X connect {} 1 {} 0", all, num));
        for j in 0..n {
            wires.push(format!("#X connect {} {} {} {}", t, n - 1 - j, inst(j), k));
            wires.push(format!("#X connect {} {} {} {}", num, j, inst(j), k));
        }
        next = num + 1;
    }
    for (o, &signal) in outlets.iter().enumerate() {
        let x = 10 + 100 * o;
        if signal {
            // the `n - 1` adders, then the `outlet~`
            let out = next + n - 1;
            for j in 1..n {
                let plus = next + j - 1;
                objs.push(format!("#X obj {} {} +~", x, 170 + 30 * j));
                let sum = if j == 1 { (inst(0), o) } else { (plus - 1, 0) };
                wires.push(format!("#X connect {} {} {} 0", sum.0, sum.1, plus));
                wires.push(format!("#X connect {} {} {} 1", inst(j), o, plus));
            }
            objs.push(format!("#X obj {} {} outlet~", x, 200 + 30 * n));
            let last = if n == 1 { (inst(0), o) } else { (out - 1, 0) };
            wires.push(format!("#X connect {} {} {} 0", last.0, last.1, out));
            next = out + 1;
            continue;
        }
        let out = next + n;
        for (j, number) in numbers.iter().enumerate() {
            objs.push(format!("#X obj {} 200 list prepend {}", x, number));
            wires.push(format!("#X connect {} {} {} 0", inst(j), o, next + j));
            wires.push(format!("#X connect {} 0 {} 0", next + j, out));
        }
        objs.push(format!("#X obj {} 230 outlet", x));
        next = out + 1;
    }
    if let Some(at) = phase.filter(|_| !alls.is_empty()) {
        let cells = Cells::of(n, at);
        phase_boxes(&mut objs, &mut wires, &alls, boxes, cells, next, paths.this);
    }
    objs.extend(wires);
    Router { head, tail: objs }
}

/// The start values of the phase's two cells for a clone of `n` instances whose phase is `at` when the patch is
/// loaded: `step`, the `[f]` that `next` adds 1 to, and `view`, the `[f]` a `this` reads. A phase in 0..n-1 is both.
/// A phase outside it (an `#A set` record's) sends `this` to instance 0 and makes `next` step to instance 0
/// (`clone_in_this`, `clone_in_next`, src/g_clone.c:91-112, map an out-of-range phase to 0 and `next`'s step past
/// the range to 0), which a step of n-1 and a view of 0 do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cells {
    pub n: usize,
    pub step: usize,
    pub view: usize,
}

impl Cells {
    pub fn of(n: usize, at: i64) -> Cells {
        match usize::try_from(at).ok().filter(|&p| p < n) {
            Some(p) => Cells {
                n,
                step: p,
                view: p,
            },
            None => Cells {
                n,
                step: n - 1,
                view: 0,
            },
        }
    }
}

/// The round-robin phase (`clone_in_next`, `clone_in_this`, `clone_in_set`, src/g_clone.c:91-119): one phase per
/// clone, shared by its inlets, starting at n-1 (`clone_new`, :707) or where the box's `#A set` records leave it
/// (`clone_set`, :320-324). A message reaches its instance through one
/// `[spigot]` per instance and inlet, as it was sent (no list is made of it). `clone_in_this` reads the phase once,
/// so the spigots are set from the phase when a `this` starts and all closed when one passes, before the message
/// reaches its instance: a `next` or `set` that the instance sends back into the clone moves the phase but opens
/// no spigot of the fan-out still running. The boxes, numbered from `first`, are in this order:
///
/// - shared: `[f n-1]` -> `[+ 1]` -> `[mod n]` (`next`'s step, n wrapping to 0) into `[t f f]`, which stores the
///   new phase back into the `[f]` and into a second `[f n-1]`, the phase a `this` reads; `set`'s value into
///   `[t f]` (a list its first atom; a bare `set` is refused) -> `[i]` (Pd's `(int)`) -> `[moses 0]` -> `[moses n]`,
///   the two out-of-range outlets into `[* 0]`, a phase of 0, then into the `[t f f]`; `[f -1]`, which closes
///   every spigot; the second `[f]` and the `[f -1]` into `[== j]` per instance, each into spigot `j` of every
///   control inlet;
/// - per control inlet (`alls`: its number, the index in `wires` of its wire into its `[route all]`, and that
///   box): `[route next this set]` between the inlet and its `[route all]` (its reject outlet), `next` into
///   `[t a b]` (the step, then as `this`), `this` through the path's boxes ([`after_boxes`]; with
///   [`After::Drop`] a `[route bang]`, which drops a bare `this`, for which Pd sends nothing) into `[t a b]` (the
///   phase read into the `[== j]`s, then the message into the inlet's spigots), the spigots, then per instance
///   `[t a b]`, spigot `j` into the `j`th: the `[f -1]`, then the inlet of instance `j`.
///
/// `all` does not touch the phase (`clone_in_all` restores it). The two `[f]` start at [`Cells`]'s values.
fn phase_boxes(
    objs: &mut Vec<String>,
    wires: &mut [String],
    alls: &[(usize, usize, usize)],
    first_instance: usize,
    Cells {
        n,
        step: step_at,
        view: view_at,
    }: Cells,
    first: usize,
    this_path: After,
) {
    let mut add: Vec<String> = Vec::new();
    let inst = |j: usize| first_instance + j;
    let (f, inc, wrap, store, set, int, low, high, zero, view, close) = (
        first,
        first + 1,
        first + 2,
        first + 3,
        first + 4,
        first + 5,
        first + 6,
        first + 7,
        first + 8,
        first + 9,
        first + 10,
    );
    let eq = |j: usize| first + 11 + j;
    for (o, y) in [
        (format!("f {}", step_at), 260),
        ("+ 1".to_string(), 290),
        (format!("mod {}", n), 320),
        ("t f f".to_string(), 350),
    ] {
        objs.push(format!("#X obj 10 {} {}", y, o));
    }
    for (o, y) in [
        ("t f".to_string(), 260),
        ("i".to_string(), 290),
        ("moses 0".to_string(), 320),
        (format!("moses {}", n), 350),
        ("* 0".to_string(), 380),
    ] {
        objs.push(format!("#X obj 110 {} {}", y, o));
    }
    objs.push(format!("#X obj 210 260 f {}", view_at));
    objs.push("#X obj 210 290 f -1".to_string());
    add.push(format!("#X connect {} 0 {} 0", f, inc));
    add.push(format!("#X connect {} 0 {} 0", inc, wrap));
    add.push(format!("#X connect {} 0 {} 0", wrap, store));
    add.push(format!("#X connect {} 1 {} 1", store, f));
    add.push(format!("#X connect {} 0 {} 1", store, view));
    add.push(format!("#X connect {} 0 {} 0", set, int));
    add.push(format!("#X connect {} 0 {} 0", int, low));
    add.push(format!("#X connect {} 0 {} 0", low, zero));
    add.push(format!("#X connect {} 1 {} 0", low, high));
    add.push(format!("#X connect {} 0 {} 0", high, store));
    add.push(format!("#X connect {} 1 {} 0", high, zero));
    add.push(format!("#X connect {} 0 {} 0", zero, store));
    for j in 0..n {
        objs.push(format!("#X obj {} 410 == {}", 10 + 60 * j, j));
        add.push(format!("#X connect {} 0 {} 0", view, eq(j)));
        add.push(format!("#X connect {} 0 {} 0", close, eq(j)));
    }
    let mut next = eq(n);
    for &(k, wire, all) in alls {
        let x = 10 + 100 * k;
        let (route, step) = (next, next + 1);
        // `this` (and `next` after its step) through the path's boxes into the `[t a b]` that reads the phase
        let own = 3 + after_len(this_path);
        let arm = next + own - 1;
        let this = after_entry(this_path, next + 2, arm);
        let spigot = |j: usize| next + own + j;
        let pass = |j: usize| next + own + n + j;
        objs.push(format!("#X obj {} 440 route next this set", x));
        objs.push(format!("#X obj {} 470 t a b", x));
        let mut path_objs = Vec::new();
        let mut path_wires = Vec::new();
        after_boxes(
            this_path,
            &mut path_objs,
            &mut path_wires,
            (x, 500),
            next + 2,
            arm,
        );
        objs.extend(path_objs);
        objs.push(format!("#X obj {} 530 t a b", x));
        wires[wire] = format!("#X connect {} 0 {} 0", k, route);
        add.push(format!("#X connect {} 3 {} 0", route, all));
        add.push(format!("#X connect {} 0 {} 0", route, step));
        add.push(format!("#X connect {} 1 {} 0", route, this));
        add.push(format!("#X connect {} 2 {} 0", route, set));
        add.push(format!("#X connect {} 1 {} 0", step, f));
        add.push(format!("#X connect {} 0 {} 0", step, this));
        add.extend(path_wires);
        add.push(format!("#X connect {} 1 {} 0", arm, view));
        for j in 0..n {
            objs.push(format!("#X obj {} 560 spigot", x + 10 * j));
            add.push(format!("#X connect {} 0 {} 0", arm, spigot(j)));
            add.push(format!("#X connect {} 0 {} 1", eq(j), spigot(j)));
            add.push(format!("#X connect {} 0 {} 0", spigot(j), pass(j)));
        }
        for j in 0..n {
            objs.push(format!("#X obj {} 590 t a b", x + 10 * j));
            add.push(format!("#X connect {} 1 {} 0", pass(j), close));
            add.push(format!("#X connect {} 0 {} {}", pass(j), inst(j), k));
        }
        next += own + 2 * n;
    }
    objs.extend(add);
}

#[cfg(test)]
mod tests;
