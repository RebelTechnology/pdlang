//! The code of each error: a stable kebab-case name of the rule a refusal names, printed at the end of the error's
//! message (` [<code>]`) and as JSON's `code` (docs/DIAGNOSTICS.md, one row per code).
//!
//! The lowering and the loader report a refusal as text. The driver names its rule by the stable words of that text:
//! [`RULES`] lists, per code, the fragments that identify it, the first rule with a fragment in the message wins
//! (so a narrower rule comes before a wider one), and a text no rule names keeps [`FALLBACK`]. A message that joins
//! a static-route refusal and the run-time queue's own cause (`<static>; the run-time control queue refuses it:
//! <cause>`) is named by its cause first, as the error is the queue's. The driver's other errors (`unknown-class`,
//! `unsupported-class`, `bad-connection`, `parse`, ...) have their code where they are made; [`DRIVER_CODES`] lists them.

use super::diag::{Diagnostic, QUEUE_REFUSES_IT};
use pdlang_control::control as ctl;
use pdlang_front::diag::Code;

/// The code of a refusal no rule of [`RULES`] names.
pub(crate) const FALLBACK: &str = "refused";

/// The code of a lowering refusal that names the class driving a signal inlet (`is driven by `X``), read from its
/// text before [`RULES`] (`diag::lowering_at`), not by a rule.
pub(crate) const UNSUPPORTED_CLASS: &str = "unsupported-class";

/// The codes a diagnostic is made with before its text is read: the lowering's and the loader's refusals, which
/// [`assign`] names.
const GENERIC: &[&str] = &["lowering", FALLBACK];

/// One rule: its code and the fragments of the refusal texts that name it (any one).
pub(crate) struct Rule {
    pub(crate) code: &'static str,
    pub(crate) texts: &'static [&'static str],
}

/// The error codes the driver makes directly, each where its diagnostic is made (docs/DIAGNOSTICS.md lists them
/// with [`RULES`]' codes and [`FALLBACK`]; its test reads the page against them).
#[cfg(test)]
pub(crate) const DRIVER_CODES: &[&str] = &[
    "unknown-class",
    UNSUPPORTED_CLASS,
    "bad-connection",
    "signal-into-control",
    "parse",
    "unterminated-record",
    "error-limit",
    "write",
    "emit",
    "internal",
];

/// The rules, the first one with a fragment in the message naming it.
pub(crate) const RULES: &[Rule] = &[
    // The run-time queue's loops and the static route's message recursion.
    Rule {
        code: "message-loop",
        texts: &[
            "message chain is nested more than 256 boxes deep",
            "a synchronous message loop the run-time control queue cannot build",
            "a counted loop's body sends into a box whose pending messages",
            "a bang starts a loop that nothing in the patch stops",
            "control message recursion (a message loop)",
            "while its own output is still being propagated (a feedback path)",
            "whose loop no bang into the right inlet stops",
            "a self-retriggering del / metro-like loop",
        ],
    },
    Rule {
        code: "undriven-signal-edge",
        texts: &[ctl::CTL_EDGE_UNDRIVEN],
    },
    Rule {
        code: "garray-method",
        texts: &["(Pd's garray method"],
    },
    Rule {
        code: "hvcc-ir-object",
        texts: &["an hvcc IR object, not a Pd object"],
    },
    Rule {
        code: "ext-descriptor",
        texts: &[".desc: descriptor of `", "the --ext-path directory '"],
    },
    Rule {
        code: "old-dial",
        texts: &["is vanilla Pd's old dial"],
    },
    Rule {
        code: "external-method",
        texts: &[
            "a signal inlet of a C external past the first takes only",
            "into the main signal inlet of a C external that reaches it beside",
        ],
    },
    Rule {
        code: "toplevel-lets",
        texts: &[
            "top-level graphs may not contain inlet~ or outlet~",
            "on the top-level patch is not lowered by pdlang",
        ],
    },
    Rule {
        code: "host-parameter",
        texts: &[
            "conflicting input parameter names",
            "conflicting input event names",
            "conflicting min/max/default values for parameter",
            "has conflicting extern types",
            "parameter and event names may only contain",
            "this host parameter declaration is not lowered",
            "default parameter value is",
            "into an extern parameter send",
            "into an extern MIDI output send",
            "an extern `",
        ],
    },
    Rule {
        code: "hvcc-undefined",
        texts: &[
            "is undefined in C",
            "undefined in C (",
            "overflows int in C",
            "overflows an int",
            "its sign / payload is target-defined",
            "is libm-defined",
            "(undefined), so it is not supported",
            "past its end: undefined",
            "conversion is undefined",
            "is undefined there",
            "conversion of such an index",
            "sample count is undefined",
            "hvcc writes past the end",
            "sample timestamps wrap",
            "C undefined behaviour in hvcc",
            "divides by zero in C",
            "hvcc frees the old buffer",
            "its pointer bits",
            "copies only the pointer",
            "stores only the pointer",
        ],
    },
    Rule {
        code: "soundfiler",
        texts: &[
            ctl::soundfiler::SF_ABSTRACTION_REFUSAL,
            ctl::soundfiler::SF_RUNTIME_REFUSAL,
            ctl::soundfiler::SF_WRITE_REFUSAL,
            "read` at run time is not built",
        ],
    },
    Rule {
        code: "bad-connection",
        texts: &[
            "connects to inlet ",
            "is connected to its own inlet",
            "`#X connect ",
            "inlet(s) of the C external",
        ],
    },
    Rule {
        code: "list-function",
        texts: &[
            "after the sub-selector",
            "(its types: append prepend split store trim length)",
            "upper-cases the list type",
            "has no list function",
        ],
    },
    Rule {
        code: "no-table-name",
        texts: &[
            "with no table name",
            "other than one table name",
            "has no table name",
            "needs a table name",
            "with no text name",
            "without a text name",
        ],
    },
    Rule {
        code: "table-access",
        texts: &[
            "only over a patch table",
            "only as the one writer",
            "only as libs/pd/tabosc",
            "may write it (a second writer",
            "(a bang outputs a pointer to its table)",
            "\"couldn't find named array\"",
            "no such array",
            "\"no such table\"",
            "for a table declared once",
            "tables are one public namespace",
            "re-targets the table",
            "re-targets `",
        ],
    },
    Rule {
        code: "delay-line",
        texts: &[
            "has no delread~ / vd~",
            "but no delwrite~ writes it",
            "is already written by delwrite~",
            "has no delay time",
            "delay time `",
            "delay time arg is not a number",
            "ms must be a positive finite number",
            "args (<name> <ms>)",
            "runtime delay-time messages",
            "is longer than its delwrite~",
            "delay time depends on the delay-line read",
            "with cascaded delay lines",
            "dollar-argument names are not supported",
            "zeroes the delay line",
        ],
    },
    Rule {
        code: "signal-bus",
        texts: &[
            "an unnamed signal send/receive",
            "connected s~ with that name",
            "connected s~: only",
            "connected throw~ with that name",
            "signal sends have one inlet",
            "takes exactly one name argument",
        ],
    },
    Rule {
        code: "mixed-inlet",
        texts: &[
            "has both a signal and a control connection",
            "AND a connection into inlet",
            "has a signal on its frequency inlet",
        ],
    },
    Rule {
        code: "hvcc-port",
        texts: &[
            "inlet(s) in hvcc",
            "in hvcc (no inlet",
            "has no inlet ",
            "has no outlet ",
            "is connected to it, but hvcc's",
            "is connected to it, but a heavy",
            "and no inlet ",
            "has a single signal inlet",
            "has two signal inlets",
            "has four signal inlets",
            "has one inlet (signal in",
            "has one signal inlet",
            "has one inlet in hvcc",
            "receive has no inlet",
            "hvcc's adc has no inlet",
        ],
    },
    Rule {
        code: "message-into-signal",
        texts: &[
            "into the signal-only object",
            "signal inlet (Pd's scalar input)",
            "a message through a signal sub-patch",
            "a message into this signal object",
            "messages into the frequency inlet",
            "out of the signal-graph scope",
            "is out of scope (from object",
            "takes only control messages",
            "is lowered only on the run",
            "only a constant osc~",
            "a message edge into",
            "has an incoming connection",
            "has an incoming edge",
        ],
    },
    Rule {
        code: "signal-into-control",
        texts: &[
            "a signal -> control edge",
            "is connected to a control inlet of",
            "control that reads a signal",
            "a signal into a signal -> control object inlet other than its left",
            "a signal fan-in into a signal -> control object",
        ],
    },
    Rule {
        code: "io-channel",
        texts: &[
            "is outside 1..",
            "channel argument `",
            "pdlang renders stereo only",
        ],
    },
    Rule {
        code: "no-output",
        texts: &["has no connected inlet", "has a connected inlet"],
    },
    Rule {
        code: "runtime-value",
        texts: &["output that reaches anything but"],
    },
    Rule {
        code: "hvcc-graph",
        texts: &[
            "cannot prove hvcc",
            "the order of their outputs within one sample",
            "hvcc runs a sub-graph",
            "hvcc rewrites the abstraction's inner graph",
            "hvcc reduces the abstraction's inner graph",
            "whether hvcc keeps",
            "is deleted by hvcc",
            "which hvcc deletes",
            "reads its zero buffer",
            "zero buffer",
            "hvcc leaves such a sub-graph out",
            "through the identity object",
            "whether hvcc sends the message there",
            "`inlet~` passes the message out of its right outlet",
            "zero-buffer",
            "hvcc orders the two by",
        ],
    },
    Rule {
        code: "symbol-value",
        texts: &[
            "a symbol stored by a value object",
            "(hvcc stores the symbol's hash",
            "(hvcc stores a hash",
            "stores it as a hash",
            "symbols other than",
            "hvcc hashes a symbol",
            "a symbol message into",
            "a symbol into `",
            "a symbol into a `",
            "symbol-valued",
            "its hash is not ve",
            "with the same hash",
        ],
    },
    Rule {
        code: "runtime-symbol",
        texts: &[
            "a symbol made at run time",
            "whose selector is a run-time symbol",
            "holds a run-time symbol",
        ],
    },
    Rule {
        code: "no-method",
        texts: &[
            "has no method for",
            "no method for",
            "takes a bang only",
            "\"inlet: expected",
            "\"wrong type",
            "its usage error",
            "(other messages are not supported)",
            "a message other than",
            "the right inlet, which posts an inlet error",
            "left inlet other than a bang",
        ],
    },
    Rule {
        code: "send-receive",
        texts: &[
            "a control send / receive with more than one argument",
            "numeric control send / receive name",
            "a connection into a control receive",
            "the right inlet of a control send",
            "receiver priority",
            "remote messages",
            "remote send on the run-time",
            "a send to `",
            "a receive reached by",
            "with a send/receive name",
            "with a send / receive name",
            "a GUI object with the receive name",
        ],
    },
    Rule {
        code: "time-unit",
        texts: &["time unit", "time units"],
    },
    Rule {
        code: "static-schedule",
        // The class-level texts the queue fallback reads (`ctl::warn::STATIC_CLASS_REFUSALS`) first, but for
        // `STATIC_NOT_PART`, a placeholder box's, whose code is the fallback's; the fragments after them name the
        // other static-schedule refusals.
        texts: &[
            ctl::warn::STATIC_RUNTIME_INPUT,
            ctl::warn::STATIC_VALUE_COMPUTATION,
            ctl::warn::STATIC_TIMED_CLASS,
            ctl::warn::STATIC_GUI_ATOM,
            ctl::warn::STATIC_TABLES,
            ctl::warn::STATIC_SIGNAL_READ,
            ctl::warn::STATIC_CONTROL_OUTPUT,
            "outside the static loadbang schedule",
            "not modelled by the static loadbang schedule",
            "by the static schedule",
            "(runtime input) is not supported",
            "is runtime host input",
            "is runtime / host input",
            "only the loadbang instant",
            "needs hvcc's run-time message queue",
            "needs hvcc's libs/pd/metro.pd",
        ],
    },
    Rule {
        code: "bad-argument",
        texts: &[
            "is not a number",
            "is not a finite number",
            "is not finite",
            "is not a symbol: vanilla Pd does not create",
            "is the text `",
            "bad arguments",
            "needs at least one argument",
            "has no numeric freq arg",
            "creation args of a",
            "creation arg is dropped",
            "creation arg in hvcc",
            "creation arg or one number",
            "creation arg(s) in hvcc",
            "creation args: hvcc",
            "creation args; hvcc",
            "creation argument(s): hvcc",
            "has creation arguments",
            "with more than one creation arg",
            "whose creation arg is",
            "trigger cast `",
            "(hvcc: ERROR_PACK_FLOAT_ARGUMENTS)",
            "seed whose conversion",
            "is missing its value",
            "an empty expression",
            "not a non-negative integer",
            "is more than the",
            "name may only hold",
            "numeric `",
            "(hvcc parses it with int())",
            "print label `",
            "message atom `",
            "inf / nan text",
            "are not covered by the descriptor of `",
            "a C external with lets other than its `inlets` / `outlets` lines",
        ],
    },
    Rule {
        code: "reblock",
        texts: &["reblocks its canvas"],
    },
    Rule {
        code: "outside-scope",
        texts: &[
            "outside pdlang's scope",
            "deferred until the core objects are built",
        ],
    },
    Rule {
        code: "hvcc-unknown-class",
        texts: &["(ERROR_UNKNOWN_OBJECT"],
    },
    Rule {
        code: "control-source",
        texts: &["is not a supported control source"],
    },
    Rule {
        code: "control-target",
        texts: &["is not a supported control target"],
    },
    Rule {
        code: "queue-class",
        texts: &[
            "is not lowered by the run-time control queue",
            "is not lowered by the run-time queue",
            "on the run-time control queue path is not lowered",
            "on the run-time control queue (",
        ],
    },
    Rule {
        code: "class-not-lowered",
        texts: &[ctl::B50_NOT_LOWERED],
    },
];

/// The code of the refusal `msg`: the first rule of [`RULES`] with a fragment in it, the queue's cause read before
/// the static refusal it is joined to; [`FALLBACK`] when no rule names it.
pub(crate) fn classify(msg: &str) -> &'static str {
    let parts: Vec<&str> = match msg.split_once(QUEUE_REFUSES_IT) {
        Some((static_route, cause)) => vec![cause, static_route],
        None => vec![msg],
    };
    parts
        .iter()
        .find_map(|p| {
            RULES
                .iter()
                .find(|r| r.texts.iter().any(|t| p.contains(t)))
                .map(|r| r.code)
        })
        .unwrap_or(FALLBACK)
}

/// `d` with its code the rule its message names ([`classify`]), when it was made with a generic code (a lowering
/// or a loader refusal); any other diagnostic as it is.
///
/// A refusal reaches it only when no code was set where it was raised. In a debug build it panics when the message
/// reads as any code but [`FALLBACK`], so a raise left without its code stops the suite before the text reading is
/// deleted, after which such a refusal prints [`FALLBACK`].
pub(crate) fn assign(mut d: Diagnostic) -> Diagnostic {
    if GENERIC.contains(&d.code) {
        d.code = classify(&d.message);
        if cfg!(debug_assertions) && d.code != FALLBACK {
            panic!(
                "a refusal reads as the code {} but none was set where it was raised\nmessage: {}",
                d.code, d.message
            );
        }
    }
    d
}

/// [`assign`], taking `set` (the code set on the refusal `d`'s message is read from) where [`assign`] would read
/// the message. In a debug build it panics when the message reads as another code, so a site whose message's
/// first line names another rule stops the suite instead of printing another code.
pub(crate) fn assign_set(mut d: Diagnostic, set: Option<Code>) -> Diagnostic {
    let Some(code) = set.filter(|_| GENERIC.contains(&d.code)) else {
        return assign(d);
    };
    if cfg!(debug_assertions) && classify(&d.message) != code.name() {
        panic!(
            "a lowering refusal's code {} is not its message's {}\nmessage: {}",
            code.name(),
            classify(&d.message),
            d.message
        );
    }
    d.code = code.name();
    d
}
