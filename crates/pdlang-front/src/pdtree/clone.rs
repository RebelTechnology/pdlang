//! libpd / pdlang mode: vanilla Pd's `clone` (src/g_clone.c at f009fd8d) of a control-only abstraction, expanded by
//! the loader into one `[pd]` sub-patch of vanilla boxes that does what the class does (docs/DESIGN-clone.md 3.2).
//!
//! `clone [-s <start>] [-x] <name> <n> [args...]` (or the count before the name) makes `n` instances of the
//! abstraction `name`, instance `j`'s `$1` the number `start + j` (none with `-x`) and its next `$` the arguments
//! (`clone_new`, `clone_setn`). The box has the abstraction's inlets and outlets. A message `<k> ...` into an inlet
//! goes to that inlet of instance `k - start`, the number removed (`clone_in_list`), and `all ...` to that inlet of
//! every instance, instance 0 first (`clone_in_all`, `clone_in_this`, which drops an `all` with nothing after it);
//! every message an instance sends leaves the clone's outlet as one list led by its instance number
//! (`clone_out_anything`). Anything else is dropped: Pd posts an error, or for `vis` opens a window.
//!
//! The sub-patch ([`router`]) holds, in box order, one `inlet` per inlet, the `n` instances, then per inlet
//! `[route all]` -> `[route bang]` (an `all` with nothing after it reaches it as a bang, which it drops) ->
//! `[route float]` -> `[t a ... a]` (instance 0 on its rightmost outlet, so first) and the reject outlet of `[route
//! all]` -> `[route start ... start+n-1]` (`route` sends a list whose first float matches its argument without that
//! float, a selector after it as the selector, as `clone_in_list` does) -> one `[route float]` per instance (see
//! [`router`]), and per outlet and instance `[list prepend <its
//! number>]` into one `outlet`, which makes what `clone_out_anything` makes (a list, a float, a bang, a symbol and
//! a selector message, each led by the number).
//!
//! Refused: the multichannel flags `-d` / `-di` / `-do`; a count or a start that is not an integer written in the
//! patch (after its parent's `$` arguments), a start outside 0 to 2^24 or a count below 1; an abstraction that is
//! not found, is a built-in class or has a signal inlet or outlet; and a message box wired to the
//! clone whose message starts with a method of the clone's inlet this expansion does not build (`next`, `this`,
//! `set`, `fwd`, `resize`) or is `all bang` (which `[route bang]` cannot tell from a bare `all`). A bare `clone` is
//! Pd's empty box: no instance, no inlet and no outlet.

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

/// The refusal of a message box whose messages are `messages` (each its atoms' text) wired into a clone, when one of
/// them is a method of the clone's inlet the expansion does not build (`clone_in_class`, src/g_clone.c:765-781).
pub fn message_refusal(messages: &[Vec<String>]) -> Option<Refusal> {
    for m in messages {
        let Some(first) = m.first() else {
            continue;
        };
        let why = match first.as_str() {
            "resize" => ": the number of instances is fixed when the patch is loaded",
            "next" | "this" | "set" => " (the instance it reaches depends on the clone's round-robin phase)",
            "fwd" => "",
            "all" if m.len() == 2 && m[1] == "bang" => {
                return Some((
                    Code::ClassNotLowered,
                    "clone: a message `all bang` to a clone is not lowered by pdlang: the expansion cannot tell it \
                     from a bare `all`, which vanilla Pd drops"
                        .to_string(),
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
pub fn router(inlets: usize, outlets: usize, n: usize, start: i64) -> Router {
    let boxes = inlets.max(1);
    let head = (0..boxes)
        .map(|k| format!("#X obj {} 10 inlet", 10 + 100 * k))
        .collect();
    let mut objs: Vec<String> = Vec::new();
    let mut wires: Vec<String> = Vec::new();
    let inst = |j: usize| boxes + j;
    let mut next = boxes + n;
    let numbers: Vec<String> = (0..n).map(|j| (start + j as i64).to_string()).collect();
    // `[route float]` with both outlets into one inlet passes every message on as Pd does, and sends a message whose
    // selector is `float` (`<k> float 5`, `all float 5`) as the float Pd's `outlet_anything` makes of it, where
    // pdlang's `route` case would send on the selector `float`
    let float = |from: usize, to: usize, inlet: usize, wires: &mut Vec<String>| {
        wires.push(format!("#X connect {} 0 {} {}", from, to, inlet));
        wires.push(format!("#X connect {} 1 {} {}", from, to, inlet));
    };
    for k in 0..inlets {
        let x = 10 + 100 * k;
        let (all, bang, fall, t, num) = (next, next + 1, next + 2, next + 3, next + 4);
        let fnum = |j: usize| next + 5 + j;
        objs.push(format!("#X obj {} 40 route all", x));
        objs.push(format!("#X obj {} 70 route bang", x));
        objs.push(format!("#X obj {} 100 route float", x));
        objs.push(format!("#X obj {} 130 t{}", x, " a".repeat(n)));
        objs.push(format!("#X obj {} 160 route {}", x, numbers.join(" ")));
        wires.push(format!("#X connect {} 0 {} 0", k, all));
        wires.push(format!("#X connect {} 0 {} 0", all, bang));
        wires.push(format!("#X connect {} 1 {} 0", bang, fall));
        float(fall, t, 0, &mut wires);
        wires.push(format!("#X connect {} 1 {} 0", all, num));
        for j in 0..n {
            objs.push(format!("#X obj {} 190 route float", x));
            wires.push(format!("#X connect {} {} {} {}", t, n - 1 - j, inst(j), k));
            wires.push(format!("#X connect {} {} {} 0", num, j, fnum(j)));
            float(fnum(j), inst(j), k, &mut wires);
        }
        next += 5 + n;
    }
    for o in 0..outlets {
        let x = 10 + 100 * o;
        let out = next + n;
        for (j, number) in numbers.iter().enumerate() {
            objs.push(format!("#X obj {} 200 list prepend {}", x, number));
            wires.push(format!("#X connect {} {} {} 0", inst(j), o, next + j));
            wires.push(format!("#X connect {} 0 {} 0", next + j, out));
        }
        objs.push(format!("#X obj {} 230 outlet", x));
        next = out + 1;
    }
    objs.extend(wires);
    Router { head, tail: objs }
}

#[cfg(test)]
mod tests;
