//! The code of each error: a stable kebab-case name of the rule a refusal names, printed at the end of the error's
//! message (` [<code>]`) and as JSON's `code` (docs/DIAGNOSTICS.md, one row per code).
//!
//! A lowering or loader refusal carries its code from where it is raised ([`Code`]); the driver prints that code,
//! and [`FALLBACK`] for a refusal raised with none. A message that joins a static-route refusal and the run-time
//! queue's own cause carries the cause's code, as the error is the queue's. The driver's other errors
//! (`unknown-class`, `unsupported-class`, `bad-connection`, `parse`, ...) have their code where they are made;
//! [`DRIVER_CODES`] lists them.

use super::diag::Diagnostic;
use pdlang_front::diag::Code;

/// The code of a refusal raised with no code.
pub(crate) const FALLBACK: &str = "refused";

/// The code of a lowering refusal that names the class driving a signal inlet (`is driven by `X``): its `class`
/// with no `node` where set, else read from its text (`diag::lowering_at`).
pub(crate) const UNSUPPORTED_CLASS: &str = "unsupported-class";

/// The codes a diagnostic is made with before its raise's code is taken: the lowering's and the loader's refusals,
/// which [`assign`] names.
const GENERIC: &[&str] = &["lowering", FALLBACK];

/// The error codes the driver makes directly, each where its diagnostic is made (docs/DIAGNOSTICS.md lists them
/// with [`Code::ALL`]'s; its test reads the page against them).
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

/// `d` with its code `set` (the code set where the refusal `d`'s message is read from was raised), [`FALLBACK`] when
/// none was, when it was made with a generic code (a lowering or a loader refusal); any other diagnostic as it is.
pub(crate) fn assign(mut d: Diagnostic, set: Option<Code>) -> Diagnostic {
    if GENERIC.contains(&d.code) {
        d.code = set.map_or(FALLBACK, Code::name);
    }
    d
}
