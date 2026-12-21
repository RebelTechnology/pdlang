//! A refusal or warning of the compiler's layers as a value: its text, exactly as it is printed, and beside it the
//! fields the driver otherwise reads back from that text (its code, the box it is about, an `expr` token, the
//! run-time queue's own cause). A field left `None` is not set yet: the driver reads the text for it.
//!
//! The text is never re-derived from the fields, so carrying a `Diag` in place of a `String` cannot reword a message.
//! `From<String>` and `From<Diag> for String` let functions returning either meet with `?`.
//!
//! The lexer's, the tree's and the loader's diagnostics are `Diag`s with a source position ([`At`]): their text is
//! the message, and they print in clang's form, `file:line:col: error: message`, from the position.
//!
//! [`Warning`], a warning of any layer with its `-W` name, lives here with the names ([`NAMES`]) so that the loader
//! returns its warnings named; the control layer's `warn` keeps the sink that collects or prints them.

use crate::pdparse::{InletIdx, NodeId, OutletIdx};
use std::fmt;

use crate::expr::Loc;
use crate::pdlex::Pos;

/// Diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// The code a refusal is named by (docs/DIAGNOSTICS.md, one row per code), set where it is raised;
/// [`Code::UnsupportedClass`] the driver also reads from an `is driven by `X`` text, and [`Code::Refused`] is the
/// code of a refusal raised with none.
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
    UnsupportedClass,
    Refused,
}

impl Code {
    /// Every code, [`Code::UnsupportedClass`] and [`Code::Refused`] last.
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
        Code::UnsupportedClass,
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
            Code::UnsupportedClass => "unsupported-class",
            Code::Refused => "refused",
        }
    }
}

/// A connection's two ends: the source box and outlet, the destination box and inlet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub src: NodeId,
    pub outlet: OutletIdx,
    pub dst: NodeId,
    pub inlet: InletIdx,
}

/// The placement fields a refusal sets more rarely than its box, boxed together in [`Diag::links`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Links {
    /// A connection the text is about.
    pub edge: Option<Edge>,
    /// With the refusal's `node` a node of a library expansion, the user's box the expansion replaced: its node and
    /// class, the `(inside `X`, node M)` note the text ends with.
    pub inside: Option<(NodeId, Box<str>)>,
}

/// Where in a source file a diagnostic is.
#[derive(Debug, Clone, PartialEq)]
pub struct At {
    /// The file. `None` for the lexer's and the tree's own diagnostics, which their caller prints with the path of
    /// the file it read ([`Diag::render`]); the loader sets it, an abstraction's file being another than the root's.
    pub file: Option<Box<str>>,
    pub pos: Pos,
}

/// The fields a diagnostic sets most rarely, boxed together in [`Diag::rare`] (as [`Links`], to keep a
/// `Result<_, Diag>` small): a lexer, tree or loader diagnostic's source position, the sends a lowering refusal
/// names that were made of a message box's `;` part, the other boxes a refusal of a `block~` / `switch~` names, and
/// the table a refusal names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rare {
    /// The source position of a lexer, tree or loader diagnostic.
    pub at: Option<At>,
    /// The boxes the text names that the lowering made of a message box's `;` part (libpd / pdlang mode: its
    /// `[s NAME]`, `Patch::pd_send_parts`), each with that message box: (the made node, the message box's node).
    pub send_parts: Vec<(NodeId, NodeId)>,
    /// The boxes the text names besides its `node`, in the text's order: of a refusal placed at a `block~` /
    /// `switch~`, the boxes of its canvas the refusal is about (the driver's every-error listing neutralises the
    /// first of them, not the `block~`).
    pub names: Vec<NodeId>,
    /// The table the text names: of a refusal of a `delwrite~` no box reads, the name its readers are matched by,
    /// which may differ from the box's first argument (a `delwrite~ 0` writes the line `delwrite~` in the pd modes).
    pub table: Option<Box<str>>,
}

/// The `id` of a refusal of a box argument that must be a number and is not ([`Diag::arg_not_a_number`]), the texts
/// that end `arg is not a number`.
pub const ARG_NOT_A_NUMBER: &str = "ARG_NOT_A_NUMBER";

/// A refusal (or warning) with its text and the fields that say what the text says.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub severity: Severity,
    /// Its docs/DIAGNOSTICS.md code.
    pub code: Option<Code>,
    /// The name of the text constant it is made from (`TIMED_QUEUE_REFUSAL`), for the layers' own tests; for a
    /// positioned diagnostic of the lexer, the tree or the loader, the name of its kind (`unknown-record`).
    pub id: Option<&'static str>,
    /// The box the text is about: the `(node N)` it starts with.
    pub node: Option<NodeId>,
    /// The class the text names that node with (`` `X` (node N) ``). With no `node`, the class the text is about
    /// as a whole, no box of it: the class an `is driven by `X`` text says drives a signal inlet.
    pub class: Option<Box<str>>,
    /// The connection the text is about and the user's box a library expansion replaced ([`Links`]). It and
    /// `class` are boxed to keep a `Result<_, Diag>` small.
    pub links: Option<Box<Links>>,
    /// The `expr` token the text points at (its `[expr-at A:O]` marker).
    pub expr_at: Option<Loc>,
    /// The run-time queue's own refusal of a static refusal, joined to the text.
    pub cause: Option<Box<Diag>>,
    /// A static-route refusal of a box outside the static loadbang schedule (a run-time input, a timed object, a
    /// table, a control output, control that reads a signal), which the patch may have reached from the run-time
    /// queue: with no `cause` joined, the driver asks the queue for its own cause of it.
    pub asks_queue: bool,
    /// The source position of a lexer, tree or loader diagnostic, the `;` part sends the text names, the other
    /// boxes and the table it names ([`Rare`]).
    pub rare: Option<Box<Rare>>,
    /// A `Box<str>`, not a `String`, so that the position fits under the bound of `Result<_, Diag>`.
    text: Box<str>,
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
            links: None,
            expr_at: None,
            cause: None,
            asks_queue: false,
            rare: None,
            text: text.into().into_boxed_str(),
        }
    }

    /// A diagnostic of the lexer or the tree at `pos` of the file being read: `id` the name of its kind, `message`
    /// its text.
    pub fn positioned(
        severity: Severity,
        pos: Pos,
        id: &'static str,
        message: impl Into<String>,
    ) -> Diag {
        let mut d = Diag::error(message).id(id);
        d.severity = severity;
        d.rare.get_or_insert_with(Default::default).at = Some(At { file: None, pos });
        d
    }

    /// The diagnostic placed in `file` (a positioned one; one with no position is returned as it is).
    pub fn in_file(mut self, file: &str) -> Diag {
        if let Some(a) = self.rare.as_mut().and_then(|r| r.at.as_mut()) {
            a.file = Some(file.into());
        }
        self
    }

    /// Its source position and file, if it has a position ([`Rare::at`]).
    pub fn at(&self) -> Option<&At> {
        self.rare.as_ref()?.at.as_ref()
    }

    /// Its source position, if it has one.
    pub fn pos(&self) -> Option<Pos> {
        self.at().map(|a| a.pos)
    }

    /// The file its position is in, when the loader set it.
    pub fn file(&self) -> Option<&str> {
        self.at().and_then(|a| a.file.as_deref())
    }

    /// The text: of a positioned diagnostic its message, of any other exactly what is printed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text, the fields dropped.
    pub fn into_text(self) -> String {
        self.text.into_string()
    }

    /// clang's form, `file:line:col: error: message` (`warning:` for a warning), of a positioned diagnostic in
    /// `file`; the text of one with no position.
    pub fn render(&self, file: &str) -> String {
        let Some(pos) = self.pos() else {
            return self.text.to_string();
        };
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        format!("{}:{}:{}: {}: {}", file, pos.line, pos.col, sev, self.text)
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

    /// The diagnostic with `other`'s `id` (a wrap of `other` in a longer text keeps the message it is made from).
    pub fn id_of(mut self, other: &Diag) -> Diag {
        self.id = other.id;
        self
    }

    /// The diagnostic with its `id` [`ARG_NOT_A_NUMBER`]: a refusal of a box whose argument must be a number and
    /// is not, the box its `node`, for which the driver names the first argument that is not a number.
    pub fn arg_not_a_number(self) -> Diag {
        self.id(ARG_NOT_A_NUMBER)
    }

    /// Is it made from the text constant named `id`?
    pub fn is(&self, id: &str) -> bool {
        self.id == Some(id)
    }

    /// Is it made from one of the text constants named in `ids`?
    pub fn is_any(&self, ids: &[&str]) -> bool {
        self.id.is_some_and(|i| ids.contains(&i))
    }

    /// Is it, or a cause it joins (at any depth), made from one of the text constants named in `ids`?
    pub fn holds_any(&self, ids: &[&str]) -> bool {
        self.is_any(ids) || self.cause.as_ref().is_some_and(|c| c.holds_any(ids))
    }

    /// The diagnostic with `asks_queue` set: a refusal of a box outside the static loadbang schedule.
    pub fn asks_queue(mut self) -> Diag {
        self.asks_queue = true;
        self
    }

    /// The diagnostic about box `node`, which its text starts with as `` `class` (node <node>) ``.
    pub fn at_node(mut self, node: NodeId, class: &str) -> Diag {
        self.node = Some(node);
        self.class = Some(class.into());
        self
    }

    /// The diagnostic about the connection `edge`.
    pub fn at_edge(mut self, edge: Edge) -> Diag {
        self.links.get_or_insert_with(Default::default).edge = Some(edge);
        self
    }

    /// The diagnostic with ` (inside `class`, node <node>)` appended to its text: its box is a node of the library
    /// expansion that replaced the user's box `node` of class `class`.
    pub fn inside_of(self, node: NodeId, class: &str) -> Diag {
        let mut d = self.map_text(|t| format!("{} (inside `{}`, node {})", t, class, node));
        d.links.get_or_insert_with(Default::default).inside = Some((node, class.into()));
        d
    }

    /// The diagnostic with node `made` (a box its text names) listed as made of the `;` part of message box `msg`
    /// ([`Rare::send_parts`]); a node already listed is kept as it is.
    pub fn send_part_of(mut self, made: NodeId, msg: NodeId) -> Diag {
        let v = &mut self.rare.get_or_insert_with(Default::default).send_parts;
        if !v.iter().any(|&(n, _)| n == made) {
            v.push((made, msg));
        }
        self
    }

    /// The sends its own text names that were made of a message box's `;` part, each with that message box
    /// ([`Rare::send_parts`]).
    pub fn send_parts(&self) -> &[(NodeId, NodeId)] {
        self.rare.as_ref().map_or(&[], |r| &r.send_parts)
    }

    /// The message box whose `;` part the lowering made node `made` of, when the diagnostic or a cause it joins lists
    /// it ([`Rare::send_parts`]).
    pub fn send_part_box(&self, made: NodeId) -> Option<NodeId> {
        self.send_parts()
            .iter()
            .find(|&&(n, _)| n == made)
            .map(|&(_, m)| m)
            .or_else(|| self.cause.as_deref().and_then(|c| c.send_part_box(made)))
    }

    /// The diagnostic with node `other`, a box its text names besides its `node`, listed after those already listed
    /// ([`Rare::names`]); a node already listed is kept where it is.
    pub fn naming(mut self, other: NodeId) -> Diag {
        let v = &mut self.rare.get_or_insert_with(Default::default).names;
        if !v.contains(&other) {
            v.push(other);
        }
        self
    }

    /// The boxes its text names besides its `node`, in the text's order ([`Rare::names`]).
    pub fn names(&self) -> &[NodeId] {
        self.rare.as_ref().map_or(&[], |r| &r.names)
    }

    /// The diagnostic with the table its text names set ([`Rare::table`]).
    pub fn of_table(mut self, name: &str) -> Diag {
        self.rare.get_or_insert_with(Default::default).table = Some(name.into());
        self
    }

    /// The table its text names ([`Rare::table`]).
    pub fn table(&self) -> Option<&str> {
        self.rare.as_ref()?.table.as_deref()
    }

    /// The connection the text is about ([`Links::edge`]).
    pub fn edge(&self) -> Option<&Edge> {
        self.links.as_ref()?.edge.as_ref()
    }

    /// The user's box a library expansion replaced, its node and class ([`Links::inside`]).
    pub fn inside(&self) -> Option<(NodeId, &str)> {
        self.links
            .as_ref()?
            .inside
            .as_ref()
            .map(|(n, c)| (*n, &**c))
    }

    /// The innermost [`Diag::inside`] set on the refusal or a cause it joins (the last `(inside ...)` note of its
    /// text): whether a frame already named the user's box of a library expansion the refusal is in.
    pub fn inside_any(&self) -> Option<(NodeId, &str)> {
        self.cause
            .as_deref()
            .and_then(Diag::inside_any)
            .or_else(|| self.inside())
    }

    /// The diagnostic about class `class` as a whole, no box of it (`node` unset): an `is driven by `class``
    /// refusal, which the driver places at the class's first box.
    pub fn about_class(mut self, class: &str) -> Diag {
        self.node = None;
        self.class = Some(class.into());
        self
    }

    /// The refusal and `cause`, another path's own refusal of what it refuses, joined into one text,
    /// `<self><sep><cause>`: `cause` set and the refusal's box (`node`, `class`), connection and expansion box
    /// (`links`), the message boxes of the sends it names (`send_parts`), the other boxes it names (`names`), the table it
    /// names (`table`) and `id` kept, the box, connection and message the joined text starts with. No other field is
    /// kept: the joined text's code is read from its cause first, and its other fields would be of a part of it.
    pub fn joined(self, sep: &str, cause: Diag) -> Diag {
        let mut d = Diag::error(format!("{}{}{}", self, sep, cause));
        d.node = self.node;
        d.class = self.class;
        d.links = self.links;
        if let Some(r) = self
            .rare
            .filter(|r| !r.send_parts.is_empty() || !r.names.is_empty() || r.table.is_some())
        {
            d.rare = Some(Box::new(Rare {
                at: None,
                send_parts: r.send_parts,
                names: r.names,
                table: r.table,
            }));
        }
        d.id = self.id;
        d.cause = Some(Box::new(cause));
        d
    }

    /// The diagnostic with its text rewritten by `f` (a wrap of the text in a longer one), its fields kept.
    pub fn map_text(mut self, f: impl FnOnce(String) -> String) -> Diag {
        self.text = f(std::mem::take(&mut self.text).into_string()).into_boxed_str();
        self
    }
}

/// The text; a positioned diagnostic in clang's form ([`Diag::render`]) in its file, `<input>` when none is set.
impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.at() {
            None => f.write_str(&self.text),
            Some(a) => f.write_str(&self.render(a.file.as_deref().unwrap_or("<input>"))),
        }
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

/// What it prints: the text, or a positioned diagnostic's clang line.
impl From<Diag> for String {
    fn from(d: Diag) -> String {
        match d.at() {
            None => d.text.into_string(),
            Some(_) => d.to_string(),
        }
    }
}

/// `Diag::from(format!(...))`: an error of a formatted text, no field set.
#[macro_export]
macro_rules! diag {
    ($($arg:tt)*) => {
        $crate::diag::Diag::from(format!($($arg)*))
    };
}

/// The prefix of a warning's standard-error line outside the control layer's `warn::collect`.
pub const LINE_PREFIX: &str = "pdlang: warning: ";

/// A `#X connect` naming a box, outlet or inlet that does not exist, dropped (pd modes).
pub const DROPPED_CONNECTION: &str = "dropped-connection";
/// A `#X connect` repeating an earlier one of its canvas, dropped (pd modes).
pub const REPEATED_CONNECTION: &str = "repeated-connection";
/// A receive nothing in the patch sends to, lowered as never firing.
pub const UNSENT_RECEIVE: &str = "unsent-receive";
/// A receive with an in-patch sender that the compiled module gives the host no way to send to.
pub const HOST_UNREACHABLE_RECEIVE: &str = "host-unreachable-receive";
/// A signal binop's first argument that is not a number (it defaults to zero).
pub const BINOP_ARGUMENT: &str = "binop-argument";
/// A control message into a signal inlet that ignores it.
pub const IGNORED_SIGNAL_MESSAGE: &str = "ignored-signal-message";
/// A delay box whose pending messages no rule bounds: the queue keeps a fixed number.
pub const DELAY_POOL_CAP: &str = "delay-pool-cap";
/// A patch the static loadbang schedule refuses for a box's class (one of the control layer's
/// `STATIC_CLASS_REFUSALS`), built on the run-time control queue instead (pd modes).
pub const QUEUE_FALLBACK: &str = "queue-fallback";
/// An `--ext-path` descriptor replacing a built-in one.
pub const EXT_DESCRIPTOR_OVERRIDE: &str = "ext-descriptor-override";
/// A command-line argument that has no effect on the compile (clang's name).
pub const UNUSED_COMMAND_LINE_ARGUMENT: &str = "unused-command-line-argument";
/// A `-W` option naming no warning (clang's name).
pub const UNKNOWN_WARNING_OPTION: &str = "unknown-warning-option";
/// Words after a send / receive name that mean nothing to it, and an `array` / `text` box's arguments its Pd
/// constructor ignores, dropped (pd modes).
pub const EXTRA_ARGUMENTS: &str = "extra-arguments";
/// A box with no connection, no name and no effect without input, of a class pdlang does not lower, dropped.
pub const DROPPED_BOX: &str = "dropped-box";
/// A box with no connection of a class neither hvcc nor vanilla Pd knows (a typo, a missing abstraction), dropped.
pub const DROPPED_UNKNOWN_CLASS: &str = "dropped-unknown-class";
/// A `symbolatom` / `listbox` receive name nothing in the patch sends to: the host sends floats only, so it never fires.
pub const HOST_SYMBOL_RECEIVE: &str = "host-symbol-receive";
/// A chain of boxes that never sends on a headless device (a GUI or message box nothing feeds, `openpanel`, `key`)
/// and holds a box pdlang does not lower, dropped (pd modes).
pub const NEVER_FIRES: &str = "never-fires";
/// A box pdlang does not lower whose output reaches only display boxes, dropped with them (pd modes).
pub const DISPLAY_CHAIN: &str = "display-chain";
/// A sound file embedded for a `soundfiler read` (`--embed-file`, `-fembed-files`).
pub const SOUNDFILE_EMBEDDED: &str = "soundfile-embedded";
/// A load-time `soundfiler read` whose file `-fembed-files` did not find (or could not read): it fails as Pd's does.
pub const SOUNDFILE_NOT_FOUND: &str = "soundfile-not-found";
/// A `soundfiler read` whose file name is not a compile-time constant: `-fembed-files` does not embed it.
pub const SOUNDFILE_NOT_EMBEDDED: &str = "soundfile-not-embedded";
/// An `--embed-file` that no load-time read uses.
pub const UNUSED_EMBED_FILE: &str = "unused-embed-file";
/// A table that host-loaded `soundfiler read -resize`s write more than once at load: each read makes the host allocate
/// again, and the earlier buffer stays allocated until the host releases the ctx.
pub const SOUNDFILE_REREAD: &str = "soundfile-reread";
/// hvcc mode: signal objects inside a sub-patch whose order in hvcc's schedule pdlang cannot prove, compiled in the
/// order pdlang assumes (a wrong guess shifts a value by one block against hvcc).
pub const UNPROVEN_SIGNAL_ORDER: &str = "unproven-signal-order";
/// A connected receive that nothing in the patch sends to and that is not exposed to the host (`--host-receive`): it
/// never fires.
pub const UNEXPOSED_RECEIVE: &str = "unexposed-receive";
/// A `--host-receive` name that no receive of the patch uses.
pub const UNUSED_HOST_RECEIVE: &str = "unused-host-receive";
/// A `--host-send` name that no send of the patch uses.
pub const UNUSED_HOST_SEND: &str = "unused-host-send";
/// A box that uses a `$0` number as a value, not only inside a name (pd modes): pdlang counts `$0` as Pd does
/// but from 1001, vanilla Pd from the canvases made before the patch.
pub const DOLLAR_ZERO_VALUE: &str = "dollar-zero-value";
/// `-fhost-gui`: a listed box (docs/DESIGN-host-gui.md section 2) whose user action or displayed value the build does
/// not lower: `pdlang_gui_input` on it answers 0, or `pdlang_host_gui` never reports it.
pub const HOST_GUI_BOX: &str = "host-gui-box";
/// A canvas GUI method (`vis`, `dirty`, `goprect`, `donecanvasdialog`) sent to a canvas name `pd-<name>`, dropped:
/// it changes only the canvas's window or saved state (pd modes).
pub const CANVAS_GUI_METHOD: &str = "canvas-gui-method";

/// An `#X` record of a selector Pd's canvas has no method for: Pd posts "canvas: no method for" and loads the file
/// without it (pd modes).
pub const UNKNOWN_RECORD: &str = "unknown-record";

/// A `pd @hv_obj <type>` box whose canvas holds a box, compiled as the sub-patch Pd makes of it, not as the hvcc IR
/// object it names (pd modes; once per file).
pub const HV_OBJ_SUBPATCH: &str = "hv-obj-subpatch";

/// An `fexpr~` history index computed at every sample (pd modes): it reads the samples Pd reads, but Pd's one
/// console post when the index leaves the history it keeps is not made.
pub const FEXPR_RUN_TIME_INDEX: &str = "fexpr-run-time-index";

/// A C external box of a class that can allocate when a message arrives (a descriptor `msgheap` rule or a `heap_msg`
/// above 0): `pdlang_heap_size()` counts its constructor, its constant messages and its cap, and a message past what
/// the host's heap holds is dropped and undone (pd modes).
pub const EXT_MESSAGE_HEAP: &str = "ext-message-heap";

/// A delay reader (`delread~`, `vd~`, `delread4~`) of a named line no `delwrite~` writes: it outputs zeros, as in Pd,
/// whose console post `no such delwrite~` is not made (pd modes).
pub const MISSING_DELWRITE: &str = "missing-delwrite";

/// A `clone` fed by a box that is not a message box (an `[r]`, a `[t a]`), whose messages are known only at run time:
/// the expansion drops some of the clone's methods from it and reads a bare `set` unlike Pd (pd modes;
/// docs/DESIGN-clone.md 5).
pub const CLONE_RUN_TIME_SOURCE: &str = "clone-run-time-source";

/// Every warning name, with what it means to a patch author (docs/CLI.md "Warnings" lists the same).
pub const NAMES: &[(&str, &str)] = &[
    (
        DROPPED_CONNECTION,
        "a connection to a missing box, outlet or inlet is dropped, as Pd drops it",
    ),
    (
        REPEATED_CONNECTION,
        "a connection that repeats an earlier one is dropped, as Pd drops it",
    ),
    (
        UNSENT_RECEIVE,
        "a receive nothing in the patch sends to never fires",
    ),
    (
        HOST_UNREACHABLE_RECEIVE,
        "a receive with a sender in the patch cannot be sent to by the host",
    ),
    (
        BINOP_ARGUMENT,
        "a signal operator's argument is not a number and defaults to zero",
    ),
    (
        IGNORED_SIGNAL_MESSAGE,
        "a control message into a signal inlet is ignored",
    ),
    (
        DELAY_POOL_CAP,
        "a delay keeps a fixed number of pending messages",
    ),
    (
        QUEUE_FALLBACK,
        "control the static loadbang schedule does not model is built on the run-time control queue",
    ),
    (
        EXT_DESCRIPTOR_OVERRIDE,
        "an --ext-path descriptor replaces a built-in one",
    ),
    (
        UNUSED_COMMAND_LINE_ARGUMENT,
        "a command-line argument has no effect",
    ),
    (UNKNOWN_WARNING_OPTION, "a -W option names no warning"),
    (
        EXTRA_ARGUMENTS,
        "words after a send / receive name, or an array / text box's arguments Pd never reads, are ignored",
    ),
    (
        DROPPED_BOX,
        "an unconnected, unnamed box that has no effect without input is dropped",
    ),
    (
        DROPPED_UNKNOWN_CLASS,
        "an unconnected box of an unknown class is dropped",
    ),
    (
        HOST_SYMBOL_RECEIVE,
        "a symbol or list box's receive name nothing in the patch sends to never fires",
    ),
    (
        NEVER_FIRES,
        "a chain of boxes that never sends on a headless device is dropped",
    ),
    (
        DISPLAY_CHAIN,
        "a box pdlang does not lower (an atom box among them) whose output only reaches display boxes is dropped",
    ),
    (
        SOUNDFILE_EMBEDDED,
        "a sound file a soundfiler reads at load is embedded in the object",
    ),
    (
        SOUNDFILE_NOT_FOUND,
        "a sound file a soundfiler reads at load is not found: the read fails as Pd's does",
    ),
    (
        SOUNDFILE_NOT_EMBEDDED,
        "a soundfiler read whose file name is not a compile-time constant is not embedded",
    ),
    (
        UNUSED_EMBED_FILE,
        "an --embed-file names a file no load-time read uses",
    ),
    (
        SOUNDFILE_REREAD,
        "a table host-loaded soundfiler -resize reads write twice at load: the host allocates for each read",
    ),
    (
        UNPROVEN_SIGNAL_ORDER,
        "hvcc mode: signal objects in a sub-patch run in an order pdlang assumes; output may differ from hvcc's by a block",
    ),
    (
        UNEXPOSED_RECEIVE,
        "a receive nothing in the patch sends to and the host is not given (--host-receive) never fires",
    ),
    (
        UNUSED_HOST_RECEIVE,
        "a --host-receive names no receive of the patch",
    ),
    (
        UNUSED_HOST_SEND,
        "a --host-send names no send of the patch",
    ),
    (
        DOLLAR_ZERO_VALUE,
        "a box uses a $0 number as a value: pdlang's $0 numbers differ from vanilla Pd's",
    ),
    (
        HOST_GUI_BOX,
        "-fhost-gui: a listed box takes no user action from the host, or never reports its value, in this build",
    ),
    (
        CANVAS_GUI_METHOD,
        "a canvas GUI method sent to a canvas name pd-<name> is dropped: a headless device has no window",
    ),
    (
        UNKNOWN_RECORD,
        "a record Pd's canvas has no method for is ignored, as Pd ignores it",
    ),
    (
        HV_OBJ_SUBPATCH,
        "a pd @hv_obj box whose canvas holds a box is compiled as Pd's sub-patch, not as the hvcc IR object it names",
    ),
    (
        FEXPR_RUN_TIME_INDEX,
        "an fexpr~ history index computed at every sample: Pd's console post when it leaves the history is not made",
    ),
    (
        EXT_MESSAGE_HEAP,
        "a C external box allocates when a message arrives: a message past the heap the host gives is dropped and undone",
    ),
    (
        MISSING_DELWRITE,
        "a delay reader of a line no delwrite~ writes outputs zeros, as in Pd, without Pd's console post",
    ),
    (
        CLONE_RUN_TIME_SOURCE,
        "a clone fed by a box other than a message box drops fwd, resize and a bang after all / next / this from it",
    ),
];

/// Is `name` a warning name?
pub fn is_name(name: &str) -> bool {
    NAMES.iter().any(|(n, _)| *n == name)
}

/// One compile-time warning.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    /// Its stable name ([`NAMES`]).
    pub name: &'static str,
    /// The lowering's node of the box it is about, if one.
    pub node: Option<NodeId>,
    /// The class the text names `node` with where it starts (`` `X` (node N) ``, after a `control: ` stage
    /// prefix), when its site sets it: the box the driver makes the user's and places the warning at.
    pub class: Option<Box<str>>,
    /// With `node` a node of a library expansion, the user's box the expansion replaced (node and class: the
    /// text's `(inside `X`, node M)` note).
    pub inside: Option<(NodeId, Box<str>)>,
    /// The refusal of another path the text quotes at its end (the run-time queue's refusal a
    /// `host-unreachable-receive` warning names), with its fields: its text ends the warning's.
    pub cause: Option<Box<Diag>>,
    /// The receive name the text quotes as `receive '<name>'` (an `unexposed-receive` warning), when its site sets
    /// it.
    pub receive: Option<Box<str>>,
    /// The file, line and column of the record a load warning is about, which its text's `<file>:<line>:<col>: `
    /// head names ([`Warning::in_file`]); `None` for any other warning.
    pub at: Option<Box<FilePos>>,
    /// The text after `warning: `, as it always read (a lowering text keeps its `control: ` stage prefix, a load
    /// warning its `<file>:<line>:<col>: `).
    pub text: String,
}

/// A place in a patch file: its path as the loader read it, a line and a column (both from 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePos {
    pub file: Box<str>,
    pub line: u32,
    pub col: u32,
}

impl FilePos {
    /// The head a text at this place starts with: `<file>:<line>:<col>: `.
    fn head(&self) -> String {
        format!("{}:{}:{}: ", self.file, self.line, self.col)
    }
}

impl Warning {
    /// A warning of text `text` about node `node`, its box's class and place unset (one the driver places at no
    /// box, unless a builder sets them).
    pub fn new(name: &'static str, node: Option<NodeId>, text: impl Into<String>) -> Warning {
        debug_assert!(is_name(name), "unnamed warning {}", name);
        Warning {
            name,
            node,
            class: None,
            inside: None,
            cause: None,
            receive: None,
            at: None,
            text: text.into(),
        }
    }

    /// A load warning about the record at line `line`, column `col` of file `file`: its text is `message` after
    /// the head `<file>:<line>:<col>: `, its place set ([`Warning::at`]).
    pub fn in_file(
        name: &'static str,
        file: &str,
        line: u32,
        col: u32,
        message: impl std::fmt::Display,
    ) -> Warning {
        let at = FilePos {
            file: file.into(),
            line,
            col,
        };
        Warning {
            text: format!("{}{}", at.head(), message),
            at: Some(Box::new(at)),
            ..Warning::new(name, None, String::new())
        }
    }

    /// The text without the head its place names (a load warning's message), else the whole text.
    pub fn message(&self) -> &str {
        self.at
            .as_ref()
            .and_then(|a| self.text.strip_prefix(a.head().as_str()))
            .unwrap_or(&self.text)
    }

    /// A warning of `d`'s text, about `d`'s box (`node`, `class`) and the user's box the library expansion it is a
    /// node of replaced ([`Diag::inside`]).
    pub fn of(name: &'static str, d: Diag) -> Warning {
        let inside = d.inside().map(|(m, x)| (m, x.into()));
        let class = d.class.clone();
        Warning {
            class,
            inside,
            ..Warning::new(name, d.node, String::from(d))
        }
    }

    /// The warning with the class its text names its node with set: a text that starts with
    /// `` `class` (node <node>) ``.
    pub fn about(mut self, class: &str) -> Warning {
        self.class = Some(class.into());
        self
    }

    /// The warning with the refusal its text ends with set ([`Warning::cause`]).
    pub fn quoting(mut self, cause: Diag) -> Warning {
        debug_assert!(
            self.text.ends_with(cause.text()),
            "a quoted refusal ends the text"
        );
        self.cause = Some(Box::new(cause));
        self
    }

    /// The warning with the receive name its text quotes set ([`Warning::receive`]).
    pub fn naming_receive(mut self, name: &str) -> Warning {
        debug_assert!(
            self.text.contains(&format!("receive '{}'", name)),
            "the text quotes the receive"
        );
        self.receive = Some(name.into());
        self
    }

    /// Is it `other` again (name, node and text: what a repeat is told by)?
    pub fn repeats(&self, other: &Warning) -> bool {
        self.name == other.name && self.node == other.node && self.text == other.text
    }

    /// The warning as the `render-emit-*` / `dev` commands print it: `pdlang: warning: <text>`.
    pub fn line(&self) -> String {
        format!("{}{}", LINE_PREFIX, self.text)
    }
}

/// A warning reads as its text (`w.contains(..)`, `w.starts_with(..)`).
impl std::ops::Deref for Warning {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.line())
    }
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
            assert!(
                d.links.is_none() && d.expr_at.is_none() && d.cause.is_none() && d.rare.is_none()
            );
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
    fn the_not_a_number_builder_sets_its_id_and_nothing_else() {
        let t = "lop~ (node 1) cutoff arg is not a number";
        let d = diag!("{}", t)
            .at_node(NodeId::new(1), "lop~")
            .code(Code::BadArgument)
            .arg_not_a_number();
        assert_eq!(d.id, Some(ARG_NOT_A_NUMBER));
        assert!(d.is(ARG_NOT_A_NUMBER));
        assert_eq!(d.text(), t, "the builder never touches the text");
        assert_eq!(
            (d.node, d.class.as_deref()),
            (Some(NodeId::new(1)), Some("lop~"))
        );
        assert_eq!(d.code, Some(Code::BadArgument));
        assert!(
            !Diag::from(t).is(ARG_NOT_A_NUMBER),
            "a text alone sets no id"
        );
    }

    #[test]
    fn the_box_builders_set_node_class_and_edge() {
        let e = Edge {
            src: NodeId::new(0),
            outlet: OutletIdx::new(0),
            dst: NodeId::new(1),
            inlet: InletIdx::new(5),
        };
        let d = diag!("`dac~` (node {}): why", 1)
            .code(Code::BadConnection)
            .at_node(NodeId::new(1), "dac~")
            .at_edge(e);
        assert_eq!(
            d.text(),
            "`dac~` (node 1): why",
            "the builders write no text"
        );
        assert_eq!(
            (d.node, d.class.as_deref()),
            (Some(NodeId::new(1)), Some("dac~"))
        );
        assert_eq!(d.edge(), Some(&e));
        assert_eq!(d.code, Some(Code::BadConnection));
        // A wrap whose text starts with another box sets that box, the other fields kept.
        let w = d
            .map_text(|t| format!("*~ (node 6) has no scalar arg: {}", t))
            .at_node(NodeId::new(6), "*~");
        assert_eq!(
            (w.node, w.class.as_deref()),
            (Some(NodeId::new(6)), Some("*~"))
        );
        assert_eq!(w.edge(), Some(&e));
        assert_eq!(w.code, Some(Code::BadConnection));
        // The expansion's user box: its note appended, the field set, the other fields kept.
        let x = w.inside_of(NodeId::new(3), "f");
        assert_eq!(
            x.text(),
            "*~ (node 6) has no scalar arg: `dac~` (node 1): why (inside `f`, node 3)"
        );
        assert_eq!(x.inside(), Some((NodeId::new(3), "f")));
        assert_eq!((x.node, x.edge()), (Some(NodeId::new(6)), Some(&e)));
        assert_eq!(Diag::from("y").inside(), None);
        // `inside_any`: the refusal's own, else (and before it) the innermost set in a cause it joins.
        assert_eq!(x.inside_any(), Some((NodeId::new(3), "f")));
        assert_eq!(Diag::from("y").inside_any(), None);
        let sep = "; the run-time control queue refuses it: ";
        let j = Diag::from("a").joined(sep, Diag::from("b").inside_of(NodeId::new(7), "list"));
        assert_eq!(
            (j.inside(), j.inside_any()),
            (None, Some((NodeId::new(7), "list")))
        );
        let k = Diag::from("a")
            .inside_of(NodeId::new(2), "f")
            .joined(sep, Diag::from("b").inside_of(NodeId::new(7), "list"));
        assert_eq!(
            (k.inside(), k.inside_any()),
            (Some((NodeId::new(2), "f")), Some((NodeId::new(7), "list")))
        );
        let own = Diag::from("a")
            .inside_of(NodeId::new(2), "f")
            .joined(sep, Diag::from("b"));
        assert_eq!(own.inside_any(), Some((NodeId::new(2), "f")));
    }

    #[test]
    fn joined_writes_both_texts_and_sets_the_cause() {
        let sep = "; the run-time control queue refuses it: ";
        let mut stat = diag!("control: `r` (node 2): outside the static loadbang schedule")
            .code(Code::StaticSchedule)
            .id("STATIC")
            .at_node(NodeId::new(2), "r");
        stat.expr_at = Some(Loc { atom: 1, off: 0 });
        let cause = diag!("control: `s` (node 4): why")
            .code(Code::QueueClass)
            .at_node(NodeId::new(4), "s");
        let j = stat.clone().joined(sep, cause.clone());
        assert_eq!(j.text(), format!("{}{}{}", stat, sep, cause));
        assert_eq!(j.cause.as_deref(), Some(&cause));
        assert_eq!(
            (j.node, j.class.as_deref(), j.id),
            (Some(NodeId::new(2)), Some("r"), Some("STATIC"))
        );
        assert!(j.code.is_none() && j.expr_at.is_none() && j.links.is_none());
        assert_eq!(j.severity, Severity::Error);
        // A cause that is itself a join keeps its own cause: the innermost is reached through the chain.
        let outer = Diag::from("control: `metro` (node 1): timed").joined(sep, j.clone());
        assert_eq!(
            outer.text(),
            format!("control: `metro` (node 1): timed{}{}", sep, j)
        );
        assert_eq!(
            outer.cause.as_deref().and_then(|c| c.cause.as_deref()),
            Some(&cause)
        );
        assert_eq!((outer.node, outer.class.as_deref()), (None, None));
        // A refusal of a connection keeps it.
        let e = Edge {
            src: NodeId::new(3),
            outlet: OutletIdx::new(0),
            dst: NodeId::new(5),
            inlet: InletIdx::new(2),
        };
        let edge =
            diag!("control: message edge from `msg` (node 3) into `vcf~` (node 5) inlet 2: q")
                .at_edge(e)
                .joined(sep, cause.clone());
        assert_eq!(edge.edge(), Some(&e));
        // `holds_any` reads the refusal's id and every cause's; `is_any` the refusal's alone.
        assert!(outer.holds_any(&["STATIC"]) && !outer.is_any(&["STATIC"]));
        let deep = Diag::from("x").joined(sep, stat.joined(sep, cause.id("CAUSE")));
        assert!(deep.holds_any(&["CAUSE"]) && !deep.holds_any(&["OTHER"]));
    }

    #[test]
    fn map_text_rewrites_the_text_and_keeps_every_field() {
        let mut d = Diag::error("inner").code(Code::DelayLine).id("INNER");
        d.node = Some(NodeId::new(4));
        d.class = Some("delwrite~".into());
        d.links = Some(Box::new(Links {
            edge: Some(Edge {
                src: NodeId::new(1),
                outlet: OutletIdx::new(0),
                dst: NodeId::new(4),
                inlet: InletIdx::new(1),
            }),
            inside: Some((NodeId::new(9), "f".into())),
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
        // A positioned one prints in clang's form, in its file once the loader sets it.
        let pos = Pos {
            offset: 40,
            line: 3,
            col: 1,
        };
        let lex = Diag::positioned(Severity::Warning, pos, "empty-record", "a message");
        assert_eq!(
            (lex.pos(), lex.file(), lex.id),
            (Some(pos), None, Some("empty-record"))
        );
        assert_eq!(lex.text(), "a message");
        assert_eq!(lex.render("t.pd"), "t.pd:3:1: warning: a message");
        assert_eq!(lex.to_string(), "<input>:3:1: warning: a message");
        let mut e =
            Diag::positioned(Severity::Error, pos, "connect-missing", "m").in_file("a/b.pd");
        assert_eq!(e.file(), Some("a/b.pd"));
        assert_eq!(e.to_string(), "a/b.pd:3:1: error: m");
        assert_eq!(String::from(e.clone()), "a/b.pd:3:1: error: m");
        assert_eq!(e.clone().into_text(), "m");
        e = e.map_text(|t| format!("{}!", t));
        assert_eq!(
            (e.to_string().as_str(), e.pos()),
            ("a/b.pd:3:1: error: m!", Some(pos))
        );
        assert_eq!(Diag::error("y").in_file("a.pd"), Diag::error("y"));
        assert_eq!(Diag::error("y").render("a.pd"), "y");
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
        let d: crate::pdlex::Diag = Diag::error("one type");
        assert_eq!(d.severity, Severity::Error);
    }

    #[test]
    fn a_warning_of_a_diag_keeps_its_text_and_its_boxes() {
        let d = diag!("control: `@hv x` (node 40): a word")
            .at_node(NodeId::new(40), "@hv x")
            .inside_of(NodeId::new(4), "osc~");
        let w = Warning::of(DROPPED_BOX, d.clone());
        assert_eq!(w.text, d.text());
        assert_eq!(
            (w.name, w.node, w.class.as_deref()),
            (DROPPED_BOX, Some(NodeId::new(40)), Some("@hv x"))
        );
        assert_eq!(w.inside, Some((NodeId::new(4), "osc~".into())));
        let plain = Warning::new(DROPPED_BOX, Some(NodeId::new(40)), d.text());
        assert!(plain.class.is_none() && plain.inside.is_none());
        assert!(plain.repeats(&w) && w.repeats(&plain));
        let text = "`f` (node 3): a word";
        let about = Warning::new(DROPPED_BOX, Some(NodeId::new(3)), text).about("f");
        assert_eq!(about.class.as_deref(), Some("f"));
        assert!(about.inside.is_none());
        assert!(!about.repeats(&Warning::new(DROPPED_BOX, Some(NodeId::new(4)), text)));
    }

    #[test]
    fn a_warning_naming_its_receive_keeps_the_name_and_still_repeats_by_its_text() {
        let text = "control: `r` (node 2): receive 'freq' has no sender";
        let plain = Warning::new(UNEXPOSED_RECEIVE, Some(NodeId::new(2)), text).about("r");
        assert!(plain.receive.is_none());
        let named = plain.clone().naming_receive("freq");
        assert_eq!(named.receive.as_deref(), Some("freq"));
        assert_eq!(named.text, text);
        assert!(named.repeats(&plain) && plain.repeats(&named));
    }

    #[test]
    fn the_other_boxes_a_refusal_names_are_listed_in_order_once_and_kept_by_a_join() {
        let plain =
            Diag::error("control: `block~` (node 2): a word").at_node(NodeId::new(2), "block~");
        assert!(plain.names().is_empty() && plain.rare.is_none());
        let d = plain
            .naming(NodeId::new(5))
            .naming(NodeId::new(1))
            .naming(NodeId::new(5));
        assert_eq!(d.names(), &[NodeId::new(5), NodeId::new(1)]);
        assert_eq!(d.text(), "control: `block~` (node 2): a word");
        assert_eq!(d.node, Some(NodeId::new(2)));
        assert!(d.send_parts().is_empty() && d.at().is_none());
        let j = d.joined("; ", Diag::error("a cause").naming(NodeId::new(9)));
        assert_eq!(j.names(), &[NodeId::new(5), NodeId::new(1)]);
        assert_eq!(
            j.cause.as_deref().map(Diag::names),
            Some(&[NodeId::new(9)][..])
        );
        let kept = Diag::error("t")
            .naming(NodeId::new(3))
            .map_text(|t| format!("{t}!"));
        assert_eq!((kept.text(), kept.names()), ("t!", &[NodeId::new(3)][..]));
    }

    #[test]
    fn a_load_warning_keeps_its_place_and_its_headed_text_and_still_repeats_by_its_text() {
        let text = "a/b.pd:4:1: a word: more";
        let placed = Warning::in_file(DROPPED_CONNECTION, "a/b.pd", 4, 1, "a word: more");
        assert_eq!(
            placed.at.as_deref(),
            Some(&FilePos {
                file: "a/b.pd".into(),
                line: 4,
                col: 1
            })
        );
        assert_eq!(placed.text, text);
        assert_eq!(placed.line(), format!("pdlang: warning: {}", text));
        assert_eq!(placed.message(), "a word: more");
        assert!(placed.node.is_none() && placed.class.is_none() && placed.receive.is_none());
        let plain = Warning::new(DROPPED_CONNECTION, None, text);
        assert!(plain.at.is_none());
        assert_eq!(plain.message(), text, "a head with no place set is text");
        assert!(placed.repeats(&plain) && plain.repeats(&placed));
        let other = Warning::in_file(DROPPED_CONNECTION, "a/b.pd", 5, 1, "a word: more");
        assert!(!placed.repeats(&other));
    }
}
