//! The `help:` lines that name an edit to the patch (docs/CLI.md, "Diagnostics"): where a refusal has an obvious
//! edit that builds, the diagnostic says what to change, in the patch's own terms (the box as written, the box to
//! put in).
//!
//! Each help is keyed on the refusal's cause, never on its wording: the text constant the refusal is built from
//! (its `id`) or a field the diagnostic carries (its code, the class it names), and on the
//! boxes it is placed at ([`Where::places`]). A help is given only for the shapes a driver test compiles edited as
//! the help says (`help_tests.rs`).
//!
//! | Refusal | Mode | Help |
//! |---|---|---|
//! | `[r NAME WORD...]` (a receive with words after its name, none an `@` flag, the second a non-zero integer: hvcc's receiver priority; the pd modes drop every such word themselves) | hvcc | `write [r NAME] here: ...` |
//! | `unknown object class 'output~'` | all | `replace [output~] with [dac~]` (pd modes: or `-I` Pd's `extra` folder) |
//! | `[select]` / `[sel]` with no argument (`bad-argument`) | hvcc | `write [select 0] here: ...` |
//! | any refusal of a patch with an `unexposed-receive` warning that builds with `--host-receive-all` | all | `this patch builds with --host-receive-all ...` |

use super::diag::{Diagnostic, Where};
use pdlang_control::control::warn::UNEXPOSED_RECEIVE;
use pdlang_front::compat::RefusalText;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;
use pdlang_front::pdparse::{CompatMode, Patch};

/// The receive classes whose words after the name Pd ignores (`receive_new` reads one symbol) and hvcc reads as a
/// priority (a send's words are each dropped in every mode).
const BUS_CLASSES: [&str; 2] = ["r", "receive"];

/// The names of Pd's `select` class (`select_new` takes no argument as one float argument 0).
const SELECT_CLASSES: [&str; 2] = ["sel", "select"];

/// The help lines for a lowering refusal: `refusals` are the lowering's own refusals the diagnostic `d` was made from
/// (the static route's refusal and the run-time queue's cause); `_patch` loads the patch, for a help that needs its
/// edges (none does today).
pub(crate) fn lowering_help(
    refusals: &[&Diag],
    d: &Diagnostic,
    w: &Where,
    _patch: impl FnOnce() -> Option<Patch>,
) -> Vec<String> {
    let mut out = Vec::new();
    if refusals
        .iter()
        .any(|e| e.holds_any(&["MULTI_ARG_BUS_REFUSAL"]))
    {
        out.extend(bus_words(d, w));
    }
    if d.code == "bad-argument" {
        out.extend(select_no_argument(d, w));
    }
    out
}

/// The help line for a refused patch that builds with `--host-receive-all`, given once, on its first error: `ds` are
/// the compile's diagnostics, `host_receive_all` whether the compile had the flag, and `builds` builds the patch as
/// it is in the same mode with the flag added. The build is tried only when `ds` holds an `unexposed-receive`
/// warning (a receive with no sender that the default receive rule does not expose to the host), so a refusal
/// without one costs no build. With the flag every plain receive is a host entry, as a host that sends to its
/// receives (an OWL patch's parameters) builds the patch.
pub(crate) fn host_receive_help(
    ds: &[Diagnostic],
    host_receive_all: bool,
    builds: impl FnOnce() -> bool,
) -> Option<String> {
    if host_receive_all || !ds.iter().any(|d| d.code == UNEXPOSED_RECEIVE) || !builds() {
        return None;
    }
    Some(
        "this patch builds with --host-receive-all, which makes every plain receive a host input (the receives \
         the -Wunexposed-receive warnings name never fire without it)"
            .to_string(),
    )
}

/// The help lines for a refusal of the check before the lowering (an unknown class), in mode `compat`.
pub(crate) fn check_help(d: &Diagnostic, compat: CompatMode) -> Vec<String> {
    if d.code == "unknown-class" && d.message == "unknown object class 'output~'" {
        return vec![if compat.rules().refusal_text() == RefusalText::PdMode {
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

/// `[r jf 5]` in hvcc mode (hvcc mode drops the words hvcc ignores, so what is left refused is a receiver priority;
/// the pd modes drop a number after the name too, so no pd-mode refusal reaches this): Pd's `r` reads only its name,
/// so the words after it change nothing in Pd; `[r jf]` builds. Not for a word that is an `@` flag (`@hv_param`: the
/// words are hvcc's) or a name that is a number.
fn bus_words(d: &Diagnostic, w: &Where) -> Option<String> {
    let p = w.places.get(&NodeId::from_untyped(d.node?))?;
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

/// `[select]` / `[sel]` with no argument, which hvcc refuses (the pd modes' front end writes in Pd's `0` first, so
/// only hvcc mode refuses it): Pd's `select_new` takes no argument as one argument `0` (src/x_connective.c), so
/// `[select 0]` is the same box to Pd and builds in hvcc mode.
fn select_no_argument(d: &Diagnostic, w: &Where) -> Option<String> {
    let p = w.places.get(&NodeId::from_untyped(d.node?))?;
    let words: Vec<&str> = p.text.split_whitespace().collect();
    let [class] = words.as_slice() else {
        return None;
    };
    if !SELECT_CLASSES.contains(class) {
        return None;
    }
    Some(format!(
        "write [{} 0] here: Pd's `{}` with no argument matches 0",
        class, class
    ))
}
