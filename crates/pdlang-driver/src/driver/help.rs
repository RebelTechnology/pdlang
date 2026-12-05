//! The `help:` lines that name an edit to the patch (docs/CLI.md, "Diagnostics"): where a refusal has an obvious
//! edit that builds, the diagnostic says what to change, in the patch's own terms (the box as written, the box to
//! put in).
//!
//! Each help is keyed on the refusal's cause, never on its wording: the text constant the refusal is built from
//! (imported from the control layer) or a field the diagnostic carries (its code, the class it names), and on the
//! boxes it is placed at ([`Where::places`]). A help is given only for the shapes a driver test compiles edited as
//! the help says (`help_tests.rs`).
//!
//! | Refusal | Mode | Help |
//! |---|---|---|
//! | `[s NAME WORD...]` / `[r NAME WORD...]` (a send / receive with words after its name, none an `@` flag, one a number: the words each mode drops itself are gone) | all | `write [s NAME] here: ...` |
//! | `unknown object class 'output~'` | all | `replace [output~] with [dac~]` (pd modes: or `-I` Pd's `extra` folder) |
//! | a control box into `tabread~` / `tabread4~`'s left inlet, refused by the run-time queue | hvcc | `put a [sig~] between ...` |

use super::diag::{node_numbers, Diagnostic, Where};
use pdlang_control::control::{CTL_EDGE_UNDRIVEN, MULTI_ARG_BUS_REFUSAL};
use pdlang_front::pdparse::{CompatMode, Patch};

/// The send / receive classes whose words after the name Pd ignores (`send_new` / `receive_new` read one symbol).
const BUS_CLASSES: [&str; 4] = ["s", "send", "r", "receive"];

/// The signal objects whose left inlet takes a float as a constant signal (Pd's main signal inlet), which the
/// run-time queue does not drive: a `[sig~]` before the inlet gives the same signal on a box the queue drives.
const SIG_INLET0_CLASSES: [&str; 2] = ["tabread~", "tabread4~"];

/// The help lines for a lowering refusal: `texts` are the lowering's own texts the diagnostic `d` was made from (the
/// static route's refusal and the run-time queue's cause, node numbers unrewritten); `patch` loads the patch, only
/// when a help needs its edges.
pub(crate) fn lowering_help(
    texts: &[&str],
    d: &Diagnostic,
    w: &Where,
    patch: impl FnOnce() -> Option<Patch>,
) -> Vec<String> {
    let mut out = Vec::new();
    if texts.iter().any(|t| t.contains(MULTI_ARG_BUS_REFUSAL)) {
        out.extend(bus_words(d, w));
    }
    if let Some(at) = texts
        .iter()
        .find_map(|t| t.find(CTL_EDGE_UNDRIVEN).map(|i| &t[i..]))
    {
        out.extend(patch().and_then(|p| sig_before(at, w, &p)));
    }
    out
}

/// The help lines for a refusal of the check before the lowering (an unknown class), in mode `compat`.
pub(crate) fn check_help(d: &Diagnostic, compat: CompatMode) -> Vec<String> {
    if d.code == "unknown-class" && d.message == "unknown object class 'output~'" {
        return vec![if compat.follows_pd() {
            "[output~] is an abstraction of Pd's `extra` folder (a volume control in front of [dac~]): replace it \
             with [dac~], or pass -I with the folder holding Pd's `extra/output~.pd`"
                .to_string()
        } else {
            "[output~] is an abstraction of Pd's `extra` folder (a volume control in front of [dac~]) that hvcc mode \
             does not build: replace it with [dac~]"
                .to_string()
        }];
    }
    Vec::new()
}

/// `[s jf 3]` in the pd modes, `[r jf 5]` in hvcc mode (each mode drops the words its reference ignores, so what is
/// left refused holds a number): Pd's `s` / `r` reads only its name, so the words after it change nothing in Pd;
/// `[s jf]` builds. Not for a word that is an `@` flag (`@hv_param`: the words are hvcc's) or a name that is a number.
fn bus_words(d: &Diagnostic, w: &Where) -> Option<String> {
    let p = w.places.get(&d.node?)?;
    let words: Vec<&str> = p.text.split_whitespace().collect();
    let (class, name, rest) = match words.as_slice() {
        [c, n, rest @ ..] if !rest.is_empty() => (*c, *n, rest),
        _ => return None,
    };
    if !BUS_CLASSES.contains(&class)
        || name.parse::<f64>().is_ok()
        || rest.iter().any(|r| r.starts_with('@'))
    {
        return None;
    }
    let ignored: Vec<String> = rest.iter().map(|r| format!("`{}`", r)).collect();
    Some(format!(
        "write [{} {}] here: Pd's `{}` reads only its name and ignores {}",
        class,
        name,
        class,
        ignored.join(" ")
    ))
}

/// A control box into `tabread~`'s left inlet (`at`: the queue's text from [`CTL_EDGE_UNDRIVEN`] on, `` `S` (node
/// a) outlet o -> `D` (node b) inlet i ``): put a `[sig~]` between them. Only when that wire is the inlet's only
/// one (a signal wire into it too would be summed with the `[sig~]`, where Pd ignores the float).
fn sig_before(at: &str, w: &Where, patch: &Patch) -> Option<String> {
    let at = at.lines().next().unwrap_or(at);
    let (src, dst) = match node_numbers(at).as_slice() {
        [s, d, ..] => (*s, *d),
        _ => return None,
    };
    // The inlet: the number after ` inlet ` past the `->`.
    let tail = &at[at.find("->")?..];
    let digits: String = tail[tail.find(" inlet ")? + " inlet ".len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let inlet: usize = digits.parse().ok()?;
    let d = patch.node(dst)?;
    if inlet != 0 || !SIG_INLET0_CLASSES.contains(&d.name.as_str()) {
        return None;
    }
    let wires = patch
        .edges
        .iter()
        .filter(|e| e.dst_node == dst && e.dst_inlet == inlet)
        .count();
    if wires != 1 {
        return None;
    }
    let (ps, pd) = (w.places.get(&src)?, w.places.get(&dst)?);
    Some(format!(
        "put a [sig~] between [{}] and [{}]: a float into `{}`'s left inlet is a constant signal, as [sig~] \
         outputs, and the run-time queue drives [sig~]",
        ps.text, pd.text, d.name
    ))
}
