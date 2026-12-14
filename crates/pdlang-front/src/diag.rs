//! A refusal or warning of the compiler's layers as a value: its text, exactly as it is printed, and beside it the
//! fields the driver otherwise reads back from that text (its code, the box it is about, an `expr` token, the
//! run-time queue's own cause). A field left `None` is not set yet: the driver reads the text for it.
//!
//! The text is never re-derived from the fields, so carrying a `Diag` in place of a `String` cannot reword a message.
//! `From<String>` and `From<Diag> for String` let functions returning either meet with `?`.

use std::fmt;

use crate::expr::Loc;

/// Diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// The code a refusal is named by (docs/DIAGNOSTICS.md, one row per code), in the order of the driver's rules;
/// [`Code::Refused`] is the code of a refusal no rule names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    MessageLoop,
    UndrivenSignalEdge,
    GarrayMethod,
    HvccIrObject,
    ExtDescriptor,
    OldDial,
    ExternalMethod,
    ToplevelLets,
    HostParameter,
    HvccUndefined,
    Soundfiler,
    BadConnection,
    ListFunction,
    NoTableName,
    TableAccess,
    DelayLine,
    SignalBus,
    MixedInlet,
    HvccPort,
    MessageIntoSignal,
    SignalIntoControl,
    IoChannel,
    NoOutput,
    RuntimeValue,
    HvccGraph,
    SymbolValue,
    RuntimeSymbol,
    NoMethod,
    SendReceive,
    TimeUnit,
    StaticSchedule,
    BadArgument,
    Reblock,
    OutsideScope,
    HvccUnknownClass,
    ControlSource,
    ControlTarget,
    QueueClass,
    ClassNotLowered,
    Refused,
}

impl Code {
    /// Every code, in the driver's rule order, [`Code::Refused`] last.
    pub const ALL: &'static [Code] = &[
        Code::MessageLoop,
        Code::UndrivenSignalEdge,
        Code::GarrayMethod,
        Code::HvccIrObject,
        Code::ExtDescriptor,
        Code::OldDial,
        Code::ExternalMethod,
        Code::ToplevelLets,
        Code::HostParameter,
        Code::HvccUndefined,
        Code::Soundfiler,
        Code::BadConnection,
        Code::ListFunction,
        Code::NoTableName,
        Code::TableAccess,
        Code::DelayLine,
        Code::SignalBus,
        Code::MixedInlet,
        Code::HvccPort,
        Code::MessageIntoSignal,
        Code::SignalIntoControl,
        Code::IoChannel,
        Code::NoOutput,
        Code::RuntimeValue,
        Code::HvccGraph,
        Code::SymbolValue,
        Code::RuntimeSymbol,
        Code::NoMethod,
        Code::SendReceive,
        Code::TimeUnit,
        Code::StaticSchedule,
        Code::BadArgument,
        Code::Reblock,
        Code::OutsideScope,
        Code::HvccUnknownClass,
        Code::ControlSource,
        Code::ControlTarget,
        Code::QueueClass,
        Code::ClassNotLowered,
        Code::Refused,
    ];

    /// The code's kebab-case name, as the driver prints it (` [<code>]`).
    pub const fn name(self) -> &'static str {
        match self {
            Code::MessageLoop => "message-loop",
            Code::UndrivenSignalEdge => "undriven-signal-edge",
            Code::GarrayMethod => "garray-method",
            Code::HvccIrObject => "hvcc-ir-object",
            Code::ExtDescriptor => "ext-descriptor",
            Code::OldDial => "old-dial",
            Code::ExternalMethod => "external-method",
            Code::ToplevelLets => "toplevel-lets",
            Code::HostParameter => "host-parameter",
            Code::HvccUndefined => "hvcc-undefined",
            Code::Soundfiler => "soundfiler",
            Code::BadConnection => "bad-connection",
            Code::ListFunction => "list-function",
            Code::NoTableName => "no-table-name",
            Code::TableAccess => "table-access",
            Code::DelayLine => "delay-line",
            Code::SignalBus => "signal-bus",
            Code::MixedInlet => "mixed-inlet",
            Code::HvccPort => "hvcc-port",
            Code::MessageIntoSignal => "message-into-signal",
            Code::SignalIntoControl => "signal-into-control",
            Code::IoChannel => "io-channel",
            Code::NoOutput => "no-output",
            Code::RuntimeValue => "runtime-value",
            Code::HvccGraph => "hvcc-graph",
            Code::SymbolValue => "symbol-value",
            Code::RuntimeSymbol => "runtime-symbol",
            Code::NoMethod => "no-method",
            Code::SendReceive => "send-receive",
            Code::TimeUnit => "time-unit",
            Code::StaticSchedule => "static-schedule",
            Code::BadArgument => "bad-argument",
            Code::Reblock => "reblock",
            Code::OutsideScope => "outside-scope",
            Code::HvccUnknownClass => "hvcc-unknown-class",
            Code::ControlSource => "control-source",
            Code::ControlTarget => "control-target",
            Code::QueueClass => "queue-class",
            Code::ClassNotLowered => "class-not-lowered",
            Code::Refused => "refused",
        }
    }
}

/// A connection's two ends: the source box and outlet, the destination box and inlet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub src: usize,
    pub outlet: usize,
    pub dst: usize,
    pub inlet: usize,
}

/// A refusal (or warning) with its text and the fields that say what the text says.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub severity: Severity,
    /// Its docs/DIAGNOSTICS.md code.
    pub code: Option<Code>,
    /// The name of the text constant it is made from (`TIMED_QUEUE_REFUSAL`), for the layers' own tests.
    pub id: Option<&'static str>,
    /// The box the text is about: the `(node N)` it starts with.
    pub node: Option<usize>,
    /// The class the text names that node with (`` `X` (node N) ``).
    pub class: Option<Box<str>>,
    /// A connection the text is about. It and `class` are boxed to keep a `Result<_, Diag>` small.
    pub edge: Option<Box<Edge>>,
    /// The `expr` token the text points at (its `[expr-at A:O]` marker).
    pub expr_at: Option<Loc>,
    /// The run-time queue's own refusal of a static refusal, joined to the text.
    pub cause: Option<Box<Diag>>,
    text: String,
}

impl Diag {
    /// An error of text `text`, no field set.
    pub fn error(text: impl Into<String>) -> Diag {
        Diag {
            severity: Severity::Error,
            code: None,
            id: None,
            node: None,
            class: None,
            edge: None,
            expr_at: None,
            cause: None,
            text: text.into(),
        }
    }

    /// The text, exactly as it is printed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text, the fields dropped.
    pub fn into_text(self) -> String {
        self.text
    }

    /// The diagnostic with its code set.
    pub fn code(mut self, code: Code) -> Diag {
        self.code = Some(code);
        self
    }

    /// The diagnostic with the name of the text constant it is made from set.
    pub fn id(mut self, id: &'static str) -> Diag {
        self.id = Some(id);
        self
    }

    /// The diagnostic with its text rewritten by `f` (a wrap of the text in a longer one), its fields kept.
    pub fn map_text(mut self, f: impl FnOnce(String) -> String) -> Diag {
        self.text = f(std::mem::take(&mut self.text));
        self
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Diag {}

impl From<String> for Diag {
    fn from(text: String) -> Diag {
        Diag::error(text)
    }
}

impl From<&str> for Diag {
    fn from(text: &str) -> Diag {
        Diag::error(text)
    }
}

impl From<Diag> for String {
    fn from(d: Diag) -> String {
        d.text
    }
}

/// `Diag::from(format!(...))`: an error of a formatted text, no field set.
#[macro_export]
macro_rules! diag {
    ($($arg:tt)*) => {
        $crate::diag::Diag::from(format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{split_expr_at, ExprError};

    const TEXTS: &[&str] = &[
        "control: `metro` (node 3): a text",
        "control: `r` (node 2): outside the static loadbang schedule; the run-time control queue refuses it: \
         control: `s` (node 4): it has a word",
        "first line\nsecond line\n",
        "  leading and trailing blanks  ",
        "",
        "unicode \u{2014} and a tab\tkept",
    ];

    #[test]
    fn display_writes_the_text_byte_for_byte() {
        for t in TEXTS {
            let d = Diag::from(*t);
            assert_eq!(d.to_string(), *t);
            assert_eq!(format!("{}", d).as_bytes(), t.as_bytes());
            assert_eq!(
                format!("GRAPH LOWERING FAILED: {}", d),
                format!("GRAPH LOWERING FAILED: {}", t)
            );
            let set = Diag::from(*t).code(Code::StaticSchedule).id("A_TEXT");
            assert_eq!(set.to_string(), *t, "a set field never reaches the text");
        }
    }

    #[test]
    fn a_string_converts_both_ways_with_no_field_set() {
        for t in TEXTS {
            let d = Diag::from(t.to_string());
            assert_eq!(d, Diag::error(*t));
            assert_eq!(d.severity, Severity::Error);
            assert!(d.code.is_none() && d.id.is_none() && d.node.is_none() && d.class.is_none());
            assert!(d.edge.is_none() && d.expr_at.is_none() && d.cause.is_none());
            assert_eq!(d.text(), *t);
            let back: String = d.code(Code::Refused).into();
            assert_eq!(back, *t);
            assert_eq!(Diag::from(*t).into_text(), *t);
        }
    }

    fn as_diag(r: Result<(), String>) -> Result<(), Diag> {
        r?;
        Ok(())
    }

    fn as_string(r: Result<(), Diag>) -> Result<(), String> {
        r?;
        Ok(())
    }

    #[test]
    fn question_mark_converts_across_the_seam() {
        assert_eq!(as_diag(Err("a".into())), Err(Diag::error("a")));
        let d = Diag::error("b").code(Code::NoMethod);
        assert_eq!(as_string(Err(d)), Err("b".to_string()));
        assert_eq!(as_diag(Ok(())), Ok(()));
    }

    #[test]
    fn the_diag_macro_formats_the_text() {
        let n = 7;
        let d = diag!("`{}` (node {}): {}", "osc~", n, "why");
        assert_eq!(d, Diag::error("`osc~` (node 7): why"));
        assert_eq!(diag!("plain").text(), "plain");
    }

    #[test]
    fn map_text_rewrites_the_text_and_keeps_every_field() {
        let mut d = Diag::error("inner").code(Code::DelayLine).id("INNER");
        d.node = Some(4);
        d.class = Some("delwrite~".into());
        d.edge = Some(Box::new(Edge {
            src: 1,
            outlet: 0,
            dst: 4,
            inlet: 1,
        }));
        d.expr_at = Some(Loc { atom: 2, off: 3 });
        d.cause = Some(Box::new(Diag::error("cause").code(Code::QueueClass)));
        d.severity = Severity::Warning;
        let w = d.clone().map_text(|t| format!("outer: {} (wrapped)", t));
        assert_eq!(w.text(), "outer: inner (wrapped)");
        assert_eq!(w.to_string(), "outer: inner (wrapped)");
        assert_eq!(w.map_text(|_| "inner".to_string()), d);
    }

    #[test]
    fn builders_set_their_field() {
        let d = Diag::error("x").code(Code::HvccPort).id("HV_PORT");
        assert_eq!(d.code, Some(Code::HvccPort));
        assert_eq!(d.id, Some("HV_PORT"));
        assert_eq!(d.text(), "x");
    }

    #[test]
    fn every_code_has_one_distinct_name() {
        let names: Vec<&str> = Code::ALL.iter().map(|c| c.name()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "{:?}", names);
        assert_eq!(Code::ALL.last(), Some(&Code::Refused));
        assert!(names
            .iter()
            .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-')));
    }

    #[test]
    fn an_expr_error_keeps_its_marker_and_sets_expr_at() {
        let at = ExprError::at(Loc { atom: 1, off: 5 }, "a syntax error");
        let d = Diag::from(at.clone());
        assert_eq!(d.text(), at.render());
        assert_eq!(d.expr_at, Some(Loc { atom: 1, off: 5 }));
        assert_eq!(split_expr_at(d.text()).1, d.expr_at);
        let nowhere = ExprError::nowhere("no place");
        let d = Diag::from(nowhere.clone());
        assert_eq!(d.text(), "no place");
        assert_eq!(d.expr_at, None);
        assert_eq!(split_expr_at(d.text()).1, None);
    }

    /// Every function of the layers comes to return `Result<_, Diag>`: it stays under clippy's `result_large_err`
    /// bound (128 bytes).
    #[test]
    fn a_diag_is_small_enough_to_return() {
        assert!(
            std::mem::size_of::<Diag>() < 128,
            "{}",
            std::mem::size_of::<Diag>()
        );
    }

    #[test]
    fn the_lexers_severity_is_this_one() {
        let s: crate::pdlex::Severity = Severity::Warning;
        assert_eq!(s, Severity::Warning);
    }
}
