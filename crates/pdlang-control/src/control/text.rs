//! `text` on the libpd / pdlang mode run-time queue (docs/DESIGN-symbols.md section 2 "text", steps S2 and S3;
//! docs/DESIGN-control-runtime.md sections 65, 66 and 69). hvcc has no `text` (the class stays refused there).
//!
//! A `text define` whose contents no message writes ([`text_written`]) is a constant: its `#A set ...` record (the
//! `-k` contents, read into the node's body by the front end; `text_define_set` / `binbuf_restore`, src/x_text.c and
//! src/m_binbuf.c at pure-data f009fd8d) or nothing. The contents are atoms (floats, symbols) with `;` / `,` ending lines; a line is
//! what `text_nthline` (x_text.c:229-248) finds: the atoms up to a terminator, the last unterminated run of atoms
//! one more line, two terminators in a row an empty line. A box naming the text reads it:
//!
//! * `text get` (`text_get_float`, x_text.c:813-857): a float `f` reads line `(int) f`. With a negative field
//!   number (`x_f1 < 0`, the default -1) the right outlet first sends 1 for a line ended by `,` and 0 otherwise,
//!   then the left outlet the whole line; a line past the end (or a negative one) sends 2 and an empty list. With a
//!   field number `x_f1 >= 0` it sends `x_f2` atoms (default 1) from field `x_f1`, nothing for a line past the end,
//!   and nothing (Pd posts) for a request past the line's end or a negative count. The field number and count are
//!   the creation arguments or Pd's float inlets 1 and 2 (`floatinlet_new`), held in two cells.
//! * `text size` (`text_size_bang` / `text_size_float`, x_text.c:1129-1160): a bang sends the number of lines, a
//!   float the number of atoms of line `(int) f`, -1 past the end.
//! * `text define` (x_text.c:2205-2229): `click` / `close` open and close the editor window, which libpd has not:
//!   nothing. A bang sends a pointer to the text: lowered only into `print`, which prints `(pointer)`
//!   (`print_pointer`, src/x_interface.c).
//! * `text tolist` (`text_tolist_bang`, x_text.c:1183-1192): a bang sends the whole binbuf as one constant list, its
//!   terminators the symbols `;` / `,` (`binbuf_addbinbuf`, m_binbuf.c:301-346), which Pd's `print` writes as `\;`
//!   / `\,` (`atom_string`; the queue's pd-mode `print` escapes a constant symbol argument alike).
//! * `text search` (`text_search_list` / `text_search_range`, x_text.c:1253-1487): a list (a float, `symbol x`)
//!   is compared, atom `j` against key `j`'s field (past the last key, the next fields with the last relation),
//!   with every line Pd walks ([`search_lines`]: the last atom of an unterminated text is left out); a symbol must
//!   be equal, a float pass `=`, `>`, `>=`, `<`, `<=` or `near`. Of the matching lines the first wins unless a later
//!   one is better by the first key whose relation decides ([`search_verdict`]); the outlet sends its number or
//!   -1. Constant atoms are searched at compile time ([`search_const`]); run-time ones (floats, ids) unroll the
//!   lines: a line whose fields have the wrong types or cannot pass is dropped at compile time, the rest compare at
//!   run time, the best line in a cell. `range onset n` (two numbers) sets two cells that every search of a patch
//!   holding a `range` message reads.
//! * `text sequence` (x_text.c:1517-1830): the state (`x_onset`, `x_lastto`, `x_eaten`) is one of a finite set the
//!   compiler walks ([`seq_states`]: from the end, where the box starts, and each line start `line` sets), held as
//!   an index in a cell; each state's `text_sequence_doit` step ([`seq_doit`]) is a constant message out of the
//!   main outlet (a `,` line making the next one led by its first symbol), out of the wait outlet (`-w sym`, `-w n`,
//!   leading numbers under `-g`; a wait stops a `bang`), to every `receive` of the line's first symbol (`-g`, Pd's
//!   bus order) or the end outlet's bang. Every step moves to a later state, so `bang` / a list (`x_loop` until a
//!   wait or the end) is one pass over the states in order, with a second cell holding the state the loop is at;
//!   `step` is one dispatch on the state, `line` a store (a lookup at a run-time line), `stop` ends a loop, `args`
//!   does nothing (no `$` contents). Refused by name: `auto`, `tempo` and `-t` (the clock), a box whose line output
//!   can reach it again in the same message (not through a `delay` / `pipe`: Pd's loop would read the onset that
//!   sets), a `-g` name with no `receive` or bound by another object, a constant `line` past the end.
//!
//! The lines' shapes (the atom types of each) are fixed at compile time. A line read at a run-time number is a
//! lookup in rodata tables ([`super::super::QueuePlan::tables`]): every atom's value in one table (a float, or a
//! symbol's id, docs/DESIGN-symbols.md section 1), each line's first atom, length and terminator, and each line's
//! shape index; the reader dispatches on the shape index to one fixed-shape message per shape, its symbol atoms
//! [`QAtom::Id`]s. At most [`TEXT_SHAPE_CAP`] shapes per text and per reader. A line read at a constant number is
//! the constant message. The message Pd's `outlet_list` sends is pdlang's message of the same atoms: an empty
//! line a bang (`pd_defaultlist`), one float the float, one symbol `symbol x`, a list starting with a symbol
//! `list ...`.
//!
//! # Written texts
//!
//! A text a `text set` / `insert` / `delete` names, or whose `text define` can receive `clear` / `set` / `addline`,
//! is run-time state ([`TxCells`]): its line count, a shape index per line for [`TEXT_LINE_CAP`] lines and each
//! line's atoms (a float, or a symbol's id), initialised to the `-k` contents. Pd's binbuf with its terminators is
//! held as lines, every one terminated: a `-k` text whose last line is not is refused, as is every write that would
//! leave one. A line's shape is its atom types and its terminator ([`TxShape`]); the shapes of a text are the
//! fixpoint the probe generations find ([`TxSim`]), at most [`TEXT_SHAPE_CAP`]. The writers (x_text.c:869-1102):
//!
//! * `text set` (`text_set_list`): a list (a float, `symbol x`, a bang as no atoms) at line `x_f1` (its creation
//!   argument or float inlet; `(int)`, 0x7fffffff above it): with a field number `x_f2 < 0` (the default) it
//!   replaces the line's atoms, keeping its terminator, or past the end appends a `;` line; with `x_f2 >= 0` it
//!   writes the atoms from that field of an existing line, those past the line's end dropped.
//! * `text insert` (`text_insert_list`): a new `;` line before line `x_f1`, or after the last one past the end.
//! * `text delete` (`text_delete_float`): line `(int) f` removed; below 0 every line.
//! * `text define`'s `clear` (`binbuf_clear`), `set` (cleared, then `binbuf_restore` of the atoms: the symbols `;` /
//!   `,` end lines) and `addline` (the restored atoms appended).
//! * `text fromlist` (`text_fromlist_list`, x_text.c:1214-1222: `binbuf_clear`, then `binbuf_restore` of the list):
//!   `text define`'s `set` with the list's atoms, under its rules; a bang is an empty list (the text cleared). Its
//!   other messages, a float or a symbol, are a list of that one atom, which leaves an unterminated line.
//!
//! `text get` and `text size` read the cells: the line's shape index chooses the message (a shape dispatch, as over
//! rodata); `text get`'s field number and count may come from its inlets (a chain on the count, a window table per
//! count). `text search` unrolls the line slots below [`TEXT_LINE_CAP`], each slot below the count a shape dispatch
//! comparing its cells with the input atoms, the best line in a cell as over a read-only text. A write that would make line [`TEXT_LINE_CAP`] + 1 does nothing, and the first such write of the text
//! posts once (docs/DESIGN-compat.md "Static capacities"). Without Pd's post, otherwise as Pd: a run-time line
//! number below 0 into `text set` / `insert`, a `text set` field write past an existing line's end or at a line
//! past the end, a `text delete` past the end, all do nothing.
//!
//! `text sequence` over a written text keeps Pd's onset as an atom index into the binbuf (terminators counted) in a
//! cell, with `x_eaten` and `x_lastto` ([`QSim::tx_seq_q`]): each message computes the line layout from the cells
//! (every line's length by shape, its first atom's index as a running sum), then one pass over the line slots runs
//! the step of the line the onset falls in, a dispatch on its shape and the field the onset is at. A constant `line`
//! is refused only at or past [`TEXT_LINE_CAP`]; a `line` past the last line moves the sequence to the end. `-g`
//! compares the target's id with every `receive` name; a line of two symbols in a row or ending in `,` is refused.
//!
//! Every other use is refused by name: `text define`'s `sort`, `read`, `write`, a `set` / `addline` that would
//! leave an unterminated line or whose atoms are not compile-time symbols and floats, the same `text fromlist`
//! list, a `text fromlist` without a name or with `-s`, a send to the text's name, `text tolist` over a written text, `text set`'s field inlet, a constant line
//! number below 0 into `text set` / `insert`, the pointer outlet into anything but `print` and `-s` pointer clients,
//! the name inlets, a client of no text or of a name two texts define, contents with `$` atoms, and every other
//! message Pd posts an error for (a float into `text tolist`; fewer atoms than `text search` has keys; a relation
//! other than `=` on a symbol). A bang into `text get` or `text delete`, which have only a float method, is Pd's
//! post (`pd_defaultbang` -> `pd_defaultanything`'s "text get: no method for 'bang'", src/m_class.c:298-308) as
//! the queue's `error` print, and nothing is sent. The differences from Pd that remain over a
//! read-only or written text, both without Pd's error post but otherwise as Pd: a field request past a line's end
//! or a negative field count from a run-time field inlet outputs nothing; a run-time `line` number past the end
//! moves `text sequence` to the end (a constant request or line that can be past the end is refused).

use super::super::{
    cerr, x86_cvtt, Arg, BinOp, HashSet, Node, NodeKind, Patch, QAtom, QCond, QSim, QStmt, QE, QV,
};
use crate::control::CellId;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::OutletIdx;

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;

#[cfg(test)]
#[path = "text2_tests.rs"]
mod text2_tests;

#[cfg(test)]
#[path = "text3_tests.rs"]
mod text3_tests;

#[cfg(test)]
#[path = "text4_tests.rs"]
mod text4_tests;

#[cfg(test)]
#[path = "text5_tests.rs"]
mod text5_tests;

#[cfg(test)]
#[path = "textname_tests.rs"]
mod textname_tests;

/// The most line shapes a text may have, and the most fixed-shape messages one reader dispatches over: above it the
/// text (or the reader) is refused (docs/DESIGN-symbols.md Q3).
pub(crate) const TEXT_SHAPE_CAP: usize = 64;

/// The default for the most lines a text written at run time holds (docs/DESIGN-symbols.md Q1; `--text-line-cap`
/// sets it per build, [`text_line_cap`]): a write that would make more is
/// dropped, and the first such write posts once (docs/DESIGN-compat.md). 117 of the census's 132 ELSE `text` boxes
/// are stacks, deques and stores whose size the user sets; 64 lines cover a sequencer or arpeggiator pattern of
/// that length at `2 + 64 * (W + 1)` words of ctx per text, `W` its widest line shape.
pub const TEXT_LINE_CAP: usize = 64;

/// The largest `--text-line-cap` the driver accepts.
pub const TEXT_LINE_CAP_MAX: usize = 1024;

thread_local! {
    /// The line capacity of the build running on this thread ([`with_text_line_cap`]).
    static LINE_CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(TEXT_LINE_CAP) };
}

/// The most lines a text written at run time holds in the build running on this thread: what
/// `--text-line-cap` set through [`with_text_line_cap`], [`TEXT_LINE_CAP`] outside one.
pub(crate) fn text_line_cap() -> usize {
    LINE_CAP.with(|c| c.get())
}

/// Run `f` with [`text_line_cap`] = `n`, then restore the previous value (on a panic too).
pub fn with_text_line_cap<R>(n: usize, f: impl FnOnce() -> R) -> R {
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            LINE_CAP.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LINE_CAP.with(|c| c.replace(n)));
    f()
}

/// A `text fromlist` that is not a `text define` `set` the queue lowers: no text name, or a list that holds a
/// run-time symbol or a `$` atom or leaves an unterminated last line (a run-time symbol may be `;` or `,`, which
/// makes the text's line count a run-time value, Q4).
pub(crate) const PD_TEXT_FROMLIST_REFUSAL: &str =
    "a `text fromlist` without a text name, or a list into it that holds a run-time symbol or a `$` atom or does \
     not end in `;` or `,` (it writes the whole text from the list), is not lowered in libpd / pdlang mode";

/// A reader of a written text that is not lowered over run-time contents: `text tolist` (a list of run-time length).
pub(crate) const PD_TEXT_WRITTEN_READER_REFUSAL: &str =
    "a `text tolist` of a text written at run time is not lowered in libpd / pdlang mode";

/// A `text sequence -g` over a written text with a line shape whose message would take a run-time selector (two
/// symbols in a row) or whose `,` continues the target onto the next line (the target is a run-time symbol).
pub(crate) const PD_TEXT_SEQ_WRITTEN_G_REFUSAL: &str =
    "a `text sequence -g` over a text written at run time, with a line of two symbols in a row or ending in `,`, is \
     not lowered in libpd / pdlang mode";

/// A written text whose `-k` contents end in an unterminated line, or hold more lines than the cap: the text names
/// the cap of the build running on this thread ([`text_line_cap`]).
pub(crate) fn pd_text_written_contents_refusal() -> String {
    format!(
        "the `-k` contents of a text written at run time whose last line has no `;` or `,`, or that hold more lines \
         than the text's line capacity ({}, `--text-line-cap`), are not lowered in libpd / pdlang mode",
        text_line_cap()
    )
}

/// `text set`'s field-number inlet (it switches the box between a whole-line and a field write at run time).
pub(crate) const PD_TEXT_SET_FIELD_REFUSAL: &str =
    "a message into `text set`'s field-number inlet (its third) is not lowered in libpd / pdlang mode";

/// A constant line number below 0 into `text set` / `text insert` (Pd posts "line number (%d) < 0").
pub(crate) const PD_TEXT_WRITE_LINE_REFUSAL: &str =
    "a constant line number below 0 into `text set` or `text insert` (vanilla Pd posts \"line number < 0\") is not \
     lowered in libpd / pdlang mode";

/// `text sequence`'s `auto` (it plays the text on a clock, which the queue does not lower here).
pub(crate) const PD_TEXT_SEQ_AUTO_REFUSAL: &str =
    "`auto` into `text sequence` (it plays the text on the object's own clock) is not lowered in libpd / pdlang mode";

/// `text sequence`'s `tempo` message and `-t` flag (they set the clock `auto` plays on).
pub(crate) const PD_TEXT_SEQ_TEMPO_REFUSAL: &str =
    "`tempo` into `text sequence`, or its `-t` flag (the units of the clock `auto` plays on), is not lowered in \
     libpd / pdlang mode";

/// A `text sequence` whose output can reach the box again while it plays (Pd's loop then reads the new onset).
pub(crate) const PD_TEXT_SEQ_REENTRY_REFUSAL: &str =
    "a `text sequence` whose line output (its left outlet, or the receivers of a `-g` line's name) can reach the \
     box again in the same message (not through a `delay` or `pipe`) is not lowered in libpd / pdlang mode";

/// A `-g` line naming no receiver, or a name something else binds (Pd posts "no such object", or sends it there).
pub(crate) const PD_TEXT_SEQ_TARGET_REFUSAL: &str =
    "a `text sequence -g` line whose first symbol names no `receive` of the patch (vanilla Pd posts \"no such \
     object\"), or a name a table, text, `value` or signal object also binds, is not lowered in libpd / pdlang mode";

/// A constant `line` number past the text's lines (Pd posts "line number out of range").
pub(crate) const PD_TEXT_SEQ_LINE_REFUSAL: &str =
    "a constant `line` number into `text sequence` past the text's last line, or a message `line` with an \
     argument that is not one number (vanilla Pd posts), is not lowered in libpd / pdlang mode";

/// `text search` given fewer keys than it has (Pd posts "need %d keys").
pub(crate) const PD_TEXT_SEARCH_KEYS_REFUSAL: &str =
    "a list into `text search` with fewer atoms than its keys (vanilla Pd posts \"need N keys\"), or a `range` \
     message that is not two numbers, is not lowered in libpd / pdlang mode";

/// A symbol key compared with `>`, `<` or `near` (Pd posts "only exact matches allowed for symbols").
pub(crate) const PD_TEXT_SEARCH_SYMOP_REFUSAL: &str =
    "a symbol into a `text search` key compared by `>`, `>=`, `<`, `<=` or `near` against a symbol field (vanilla \
     Pd posts \"only exact matches allowed for symbols\") is not lowered in libpd / pdlang mode";

/// A `text tolist` / `search` / `sequence` with no text name.
pub(crate) const PD_TEXT_CLIENT_NO_NAME_REFUSAL: &str =
    "a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd's box then reads nothing \
     until its name inlet names one) is not lowered in libpd / pdlang mode";

/// A first argument of `text` that is no subcommand (Pd posts "unknown function" and makes no object).
pub(crate) const PD_TEXT_SUB_REFUSAL: &str =
    "a `text` subcommand vanilla Pd does not know (it posts \"unknown function\" and makes no object), or one \
     that is not lowered, is not lowered in libpd / pdlang mode";

/// A `text define` method that is not lowered: `sort`, the files, a `set` / `addline` that leaves an unterminated
/// line or whose atoms are not compile-time (a run-time symbol may be `;`, `,` or a `$` atom to `binbuf_restore`).
pub(crate) const PD_TEXT_WRITER_REFUSAL: &str =
    "a `sort`, `read` or `write` into `text define`, a `clear`, `set` or `addline` into a `text define` without a \
     name, or a `set` / `addline` whose atoms do not end in `;` or `,` or hold a run-time symbol or a `$` atom, is \
     not lowered in libpd / pdlang mode";

/// The pointer `text define` outputs, or a pointer client.
pub(crate) const PD_TEXT_POINTER_REFUSAL: &str =
    "a pointer to a text (`text define`'s left outlet into anything but `print`, its `send`, a `-s` struct client) \
     is not lowered in libpd / pdlang mode";

/// A connection into a client's name inlet (its rightmost: `symbolinlet_new` re-targets it at run time).
pub(crate) const PD_TEXT_NAME_INLET_REFUSAL: &str =
    "a message into a `text` client's name inlet (its rightmost; it names another text at run time) is not \
     lowered in libpd / pdlang mode";

/// A `symbol <id>` into a client's name inlet whose id the queue's interval analysis does not bound.
pub(crate) const PD_TEXT_NAME_OPEN_REFUSAL: &str =
    "a `text` client's name inlet fed a run-time symbol (an id of the queue's symbol table) that the queue's \
     interval analysis does not bound to a finite set of at most 4096 ids (an id from an open set) is not lowered \
     in libpd / pdlang mode";

/// A client with no text name (`text_client_getbuf` finds no buffer: nothing happens until a name inlet sets one).
pub(crate) const PD_TEXT_NO_NAME_REFUSAL: &str =
    "a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing \
     until its name inlet names one) is not lowered in libpd / pdlang mode";

/// A client naming no `text define` of the patch (Pd posts "text: couldn't find text buffer").
pub(crate) const PD_TEXT_NOT_FOUND_REFUSAL: &str =
    "a `text` client naming no `text define` of the patch (vanilla Pd posts \"couldn't find text buffer\") is not \
     lowered in libpd / pdlang mode";

/// Two `text define`s of one name (Pd posts "multiply defined" and reads the one `pd_findbyclass` finds).
pub(crate) const PD_TEXT_DUP_REFUSAL: &str =
    "two `text define`s of one name (vanilla Pd posts \"warning: multiply defined\") is not lowered in libpd / \
     pdlang mode";

/// A send to a `text define`'s name (it reaches the text, a writer or a message Pd posts for).
pub(crate) const PD_TEXT_SEND_REFUSAL: &str =
    "a `send` or a `;` message to a `text define`'s name (the message reaches the text) is not lowered in libpd / \
     pdlang mode";

/// Contents the read-only text does not hold: a `$` atom (`A_DOLLAR` / `A_DOLLSYM`), a non-finite number, an escape,
/// an `#A` record other than `set`.
pub(crate) const PD_TEXT_CONTENTS_REFUSAL: &str =
    "`text define` contents with a `$` atom, an `inf` / `nan`, a backslash escape or an unescaped `,`, or an `#A` \
     record other than `set`, are not lowered in libpd / pdlang mode";

/// More than [`TEXT_SHAPE_CAP`] shapes.
pub(crate) const PD_TEXT_SHAPE_CAP_REFUSAL: &str =
    "a text with more distinct line shapes (atom type sequences) than the cap (64), or a `text get` whose reads take \
     more shapes than it, is not lowered in libpd / pdlang mode";

/// A message Pd has no method for, or posts about, into a `text` box.
pub(crate) const PD_TEXT_MSG_REFUSAL: &str =
    "a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a \
     float, its field inlets a float, `text size` a bang or a float, `text define` only `click` / `close` here) is \
     not lowered in libpd / pdlang mode";

/// Creation arguments Pd posts about (an unknown flag, a field argument that is no number, an extra argument).
pub(crate) const PD_TEXT_ARGS_REFUSAL: &str =
    "`text` creation arguments vanilla Pd posts about (an unknown flag, a field number or count that is not a \
     number, an extra argument) are not lowered in libpd / pdlang mode";

/// A constant field request that some line read can be too short for, or a negative constant count (Pd posts).
pub(crate) const PD_TEXT_FIELD_REFUSAL: &str =
    "a constant `text get` field request past the end of a line it can read, or a negative field count (vanilla \
     Pd posts \"field request out of range\" / \"bad field count\"), is not lowered in libpd / pdlang mode";

/// A box of class `text`.
pub(crate) fn is_pd_text_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "text"
}

/// One atom of a read-only text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TxAtom {
    F(f32),
    S(String),
}

/// One line of a text: its atoms and whether a `,` ended it (`text get`'s right outlet: 1, else 0).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TxLine {
    pub(crate) atoms: Vec<TxAtom>,
    pub(crate) comma: bool,
}

impl TxLine {
    /// The atom types (true = a symbol).
    fn shape(&self) -> Vec<bool> {
        self.atoms
            .iter()
            .map(|a| matches!(a, TxAtom::S(_)))
            .collect()
    }
}

/// What a `text` box is (`text_new`, x_text.c:1836-1870).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextBox {
    /// `text define` / `text d` / `text` with no subcommand: its name (none: unbound).
    Define(Option<String>),
    /// `text get NAME [f1 [f2]]`.
    Get { name: String, f1: f32, f2: f32 },
    /// `text size NAME`.
    Size(String),
    /// `text tolist NAME`.
    Tolist(String),
    /// `text search NAME [keys]`: each key's field and relation (`text_search_new`).
    Search { name: String, keys: Vec<SearchKey> },
    /// `text sequence NAME [-g] [-w sym | -w n]`.
    Sequence { name: String, cfg: SeqCfg },
    /// `text set NAME [line [field]]` (`x_f1` 0 and `x_f2` -1 by default).
    Set { name: String, f1: f32, f2: f32 },
    /// `text insert NAME [line]` (`x_f1` 0 by default).
    Insert { name: String, f1: f32 },
    /// `text delete NAME`.
    Delete(String),
    /// `text fromlist NAME`.
    Fromlist(String),
}

impl TextBox {
    /// The text a client names (`None` for `text define`).
    pub(crate) fn client_name(&self) -> Option<&str> {
        match self {
            TextBox::Define(_) => None,
            TextBox::Get { name, .. }
            | TextBox::Size(name)
            | TextBox::Tolist(name)
            | TextBox::Search { name, .. }
            | TextBox::Sequence { name, .. }
            | TextBox::Set { name, .. }
            | TextBox::Insert { name, .. }
            | TextBox::Delete(name)
            | TextBox::Fromlist(name) => Some(name),
        }
    }

    /// The client `self` re-pointed at the text `name` (`text define` is returned as it is).
    fn with_name(&self, name: &str) -> TextBox {
        let mut b = self.clone();
        match &mut b {
            TextBox::Define(_) => {}
            TextBox::Get { name: m, .. }
            | TextBox::Size(m)
            | TextBox::Tolist(m)
            | TextBox::Search { name: m, .. }
            | TextBox::Sequence { name: m, .. }
            | TextBox::Set { name: m, .. }
            | TextBox::Insert { name: m, .. }
            | TextBox::Delete(m)
            | TextBox::Fromlist(m) => *m = name.to_string(),
        }
        b
    }

    /// Pd's class name of a box with only a float method into its left inlet (`text get`, `text delete`), whose
    /// bang is Pd's "no method for 'bang'" post.
    fn no_bang_class(&self) -> Option<&'static str> {
        match self {
            TextBox::Get { .. } => Some("text get"),
            TextBox::Delete(_) => Some("text delete"),
            _ => None,
        }
    }

    /// A client's name inlet (its rightmost, `symbolinlet_new`).
    fn name_inlet(&self) -> InletIdx {
        match self {
            TextBox::Get { .. } | TextBox::Set { .. } => InletIdx::new(3),
            TextBox::Insert { .. } => InletIdx::new(2),
            _ => InletIdx::new(1),
        }
    }
}

/// A `text search` relation (`KB_EQ` .. `KB_NEAR`, x_text.c:1230-1235).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyOp {
    Eq,
    Gt,
    Ge,
    Lt,
    Le,
    Near,
}

/// One `text search` key: the field it compares and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SearchKey {
    pub(crate) field: usize,
    pub(crate) op: KeyOp,
}

/// A `text sequence`'s flags (`text_sequence_new`, x_text.c:1517-1584): `-g` (lines sent to the name their first
/// symbol names), the wait symbol of `-w sym` and the leading-number count of `-w n` (`-g`: 0x40000000).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SeqCfg {
    pub(crate) global: bool,
    pub(crate) wait_sym: Option<String>,
    pub(crate) wait_n: usize,
}

impl SeqCfg {
    /// The outlets: the main outlet (not `-g`), the wait outlet (`-g` or a wait form), the end outlet.
    fn outlets(&self) -> (Option<OutletIdx>, Option<OutletIdx>, OutletIdx) {
        let main = (!self.global).then_some(OutletIdx::new(0));
        let k = usize::from(!self.global);
        let wait = (self.global || self.wait_sym.is_some() || self.wait_n > 0)
            .then_some(OutletIdx::new(k));
        (main, wait, OutletIdx::new(k + usize::from(wait.is_some())))
    }
}

/// The `text` box `n` (its subcommand and arguments), or why it is refused (the text alone, the box not named).
pub(crate) fn text_box(n: &Node) -> Result<TextBox, Diag> {
    let a = &n.args;
    let (sub, rest): (&str, &[Arg]) = match a.first() {
        None | Some(Arg::Num(_)) => ("define", &a[..]),
        Some(Arg::Sym(s)) => (s.as_str(), &a[1..]),
    };
    match sub {
        "define" | "d" => {
            // `text_define_new`: `-k` (others post), then the name, then nothing (extra arguments post).
            let mut i = 0;
            while let Some(Arg::Sym(s)) = rest.get(i) {
                if !s.starts_with('-') {
                    break;
                }
                if s != "-k" {
                    return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument));
                }
                i += 1;
            }
            let name = match rest.get(i) {
                Some(Arg::Sym(s)) => {
                    i += 1;
                    Some(s.clone())
                }
                _ => None,
            };
            if rest.len() > i {
                return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument));
            }
            Ok(TextBox::Define(name))
        }
        "get" | "size" => {
            // `text_client_argparse`: `-s struct field` (a pointer client) or a name.
            let (name, rest) = match rest.first() {
                Some(Arg::Sym(s)) if s == "-s" => return Err(PD_TEXT_POINTER_REFUSAL.into()),
                Some(Arg::Sym(s)) => (Some(s.clone()), &rest[1..]),
                _ => (None, rest),
            };
            let mut f = [-1.0f32, 1.0f32];
            let nf = if sub == "get" { 2 } else { 0 };
            if rest.len() > nf {
                return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument));
            }
            for (k, x) in rest.iter().enumerate() {
                match x {
                    Arg::Num(v) => f[k] = *v as f32,
                    Arg::Sym(_) => {
                        return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument))
                    }
                }
            }
            let name =
                name.ok_or_else(|| Diag::from(PD_TEXT_NO_NAME_REFUSAL).code(Code::NoTableName))?;
            Ok(if sub == "get" {
                TextBox::Get {
                    name,
                    f1: f[0],
                    f2: f[1],
                }
            } else {
                TextBox::Size(name)
            })
        }
        "set" | "insert" | "delete" => {
            // `text_set_new` / `text_insert_new` / `text_delete_new`: `text_client_argparse`, then the line and
            // field numbers (a symbol or an extra argument posts).
            let (name, rest) = match rest.first() {
                Some(Arg::Sym(s)) if s == "-s" => return Err(PD_TEXT_POINTER_REFUSAL.into()),
                Some(Arg::Sym(s)) => (Some(s.clone()), &rest[1..]),
                _ => (None, rest),
            };
            let nf = match sub {
                "set" => 2,
                "insert" => 1,
                _ => 0,
            };
            if rest.len() > nf {
                return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument));
            }
            let mut f = [0.0f32, -1.0f32];
            for (k, x) in rest.iter().enumerate() {
                match x {
                    Arg::Num(v) => f[k] = *v as f32,
                    Arg::Sym(_) => {
                        return Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument))
                    }
                }
            }
            let name =
                name.ok_or_else(|| Diag::from(PD_TEXT_NO_NAME_REFUSAL).code(Code::NoTableName))?;
            Ok(match sub {
                "set" => TextBox::Set {
                    name,
                    f1: f[0],
                    f2: f[1],
                },
                "insert" => TextBox::Insert { name, f1: f[0] },
                _ => TextBox::Delete(name),
            })
        }
        "fromlist" => {
            // `text_fromlist_new`: `text_client_argparse`, then nothing (an extra argument posts a warning).
            match rest {
                [Arg::Sym(s), ..] if s == "-s" => Err(PD_TEXT_POINTER_REFUSAL.into()),
                [Arg::Sym(s)] => Ok(TextBox::Fromlist(s.clone())),
                [Arg::Sym(_), ..] => Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument)),
                _ => Err(Diag::from(PD_TEXT_FROMLIST_REFUSAL).code(Code::NoTableName)),
            }
        }
        "tolist" | "search" | "sequence" => {
            let (name, rest) = match rest.first() {
                Some(Arg::Sym(s)) if s == "-s" => return Err(PD_TEXT_POINTER_REFUSAL.into()),
                Some(Arg::Sym(s)) => (s.clone(), &rest[1..]),
                _ => return Err(Diag::from(PD_TEXT_CLIENT_NO_NAME_REFUSAL).code(Code::NoTableName)),
            };
            match sub {
                // `text_tolist_new`: extra arguments post.
                "tolist" if rest.is_empty() => Ok(TextBox::Tolist(name)),
                "tolist" => Err(Diag::from(PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument)),
                "search" => Ok(TextBox::Search {
                    name,
                    keys: search_keys(rest).map_err(text_args_refusal)?,
                }),
                _ => Ok(TextBox::Sequence {
                    name,
                    cfg: seq_cfg(rest).map_err(text_args_refusal)?,
                }),
            }
        }
        _ => Err(PD_TEXT_SUB_REFUSAL.into()),
    }
}

/// The box's refusal for a reason [`search_keys`] / [`seq_cfg`] gives: [`PD_TEXT_ARGS_REFUSAL`] coded
/// `bad-argument`, another as it is.
fn text_args_refusal(why: &'static str) -> Diag {
    let d = Diag::from(why);
    if why == PD_TEXT_ARGS_REFUSAL {
        d.code(Code::BadArgument)
    } else {
        d
    }
}

/// `text_search_new`'s keys (x_text.c:1259-1299): each number a key on field `(int) f` (0 below 0), its relation
/// the `>` / `>=` / `<` / `<=` / `near` before it (`=` by default); no number is one key on field 0. An unknown or a
/// second relation posts (refused); a trailing relation is ignored, as in Pd.
fn search_keys(rest: &[Arg]) -> Result<Vec<SearchKey>, &'static str> {
    let mut keys = Vec::new();
    let mut next: Option<KeyOp> = None;
    for a in rest {
        match a {
            Arg::Num(v) => {
                let v = *v as f32;
                let field = if v > 0.0 { x86_cvtt(v) } else { 0 };
                if field < 0 {
                    return Err(PD_TEXT_ARGS_REFUSAL);
                }
                keys.push(SearchKey {
                    field: field as usize,
                    op: next.take().unwrap_or(KeyOp::Eq),
                });
            }
            Arg::Sym(s) => {
                if next.is_some() {
                    return Err(PD_TEXT_ARGS_REFUSAL);
                }
                next = Some(match s.as_str() {
                    ">" => KeyOp::Gt,
                    ">=" => KeyOp::Ge,
                    "<" => KeyOp::Lt,
                    "<=" => KeyOp::Le,
                    "near" => KeyOp::Near,
                    _ => return Err(PD_TEXT_ARGS_REFUSAL),
                });
            }
        }
    }
    if keys.is_empty() {
        keys.push(SearchKey {
            field: 0,
            op: KeyOp::Eq,
        });
    }
    Ok(keys)
}

/// `text_sequence_new`'s flags after the name (x_text.c:1528-1582): `-w sym` / `-w n` (a negative count is 0), `-g`;
/// `-t` (the clock's tempo), an unknown flag, an extra argument and `-g` with a numeric `-w` post or are refused.
fn seq_cfg(rest: &[Arg]) -> Result<SeqCfg, &'static str> {
    let mut cfg = SeqCfg {
        global: false,
        wait_sym: None,
        wait_n: 0,
    };
    let mut i = 0;
    while let Some(Arg::Sym(s)) = rest.get(i) {
        if !s.starts_with('-') {
            break;
        }
        let left = rest.len() - i;
        match s.as_str() {
            "-w" if left >= 2 => {
                match &rest[i + 1] {
                    Arg::Sym(w) => {
                        cfg.wait_sym = Some(w.clone());
                        cfg.wait_n = 0;
                    }
                    Arg::Num(v) => {
                        cfg.wait_sym = None;
                        cfg.wait_n = x86_cvtt(*v as f32).max(0) as usize;
                    }
                }
                i += 2;
            }
            "-g" => {
                cfg.global = true;
                i += 1;
            }
            "-t" if left >= 3 => return Err(PD_TEXT_SEQ_TEMPO_REFUSAL),
            _ => return Err(PD_TEXT_ARGS_REFUSAL),
        }
    }
    if i < rest.len() || (cfg.global && cfg.wait_n > 0) {
        return Err(PD_TEXT_ARGS_REFUSAL);
    }
    if cfg.global {
        cfg.wait_n = 0x4000_0000;
    }
    Ok(cfg)
}

/// The lines of a `text define`'s contents: its `#A set ...` record's atoms (the node's body, `set` first), split
/// as `text_nthline` finds lines. `\;` / `\,` are the terminators (`binbuf_restore` turns the symbols `;` / `,`
/// into them).
pub(crate) fn text_lines(body: &[String]) -> Result<Vec<TxLine>, &'static str> {
    let mut lines = Vec::new();
    let mut cur: Vec<TxAtom> = Vec::new();
    for a in text_raw(body)? {
        match a {
            Raw::A(x) => cur.push(x),
            Raw::Semi | Raw::Comma => lines.push(TxLine {
                atoms: std::mem::take(&mut cur),
                comma: a == Raw::Comma,
            }),
        }
    }
    if !cur.is_empty() {
        lines.push(TxLine {
            atoms: cur,
            comma: false,
        });
    }
    Ok(lines)
}

/// One atom of a text's binbuf as Pd holds it: a float or symbol, or a `;` / `,` terminator (`A_SEMI` / `A_COMMA`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Raw {
    A(TxAtom),
    Semi,
    Comma,
}

/// The binbuf of a `text define`'s contents (its `#A set ...` record, `set` first): `\;` / `\,` are the terminators
/// (`binbuf_restore` turns the symbols `;` / `,` into them); `$` atoms, non-finite numbers and escapes are refused.
pub(crate) fn text_raw(body: &[String]) -> Result<Vec<Raw>, &'static str> {
    let atoms = match body.split_first() {
        None => return Ok(Vec::new()),
        Some((s, rest)) if s == "set" => rest,
        Some(_) => return Err(PD_TEXT_CONTENTS_REFUSAL),
    };
    let mut v = Vec::with_capacity(atoms.len());
    for t in atoms {
        v.push(match t.as_str() {
            "\\;" => Raw::Semi,
            "\\," => Raw::Comma,
            _ if t.contains('$') || t.contains('\\') || t == "," || t == ";" => {
                return Err(PD_TEXT_CONTENTS_REFUSAL)
            }
            _ => match t.parse::<f64>() {
                Ok(v) if v.is_finite() => Raw::A(TxAtom::F(v as f32)),
                Ok(_) => return Err(PD_TEXT_CONTENTS_REFUSAL),
                Err(_) => Raw::A(TxAtom::S(t.clone())),
            },
        });
    }
    Ok(v)
}

/// The distinct shapes of `lines`, in order of first use, and each line's shape index.
fn line_shapes(lines: &[TxLine]) -> (Vec<Vec<bool>>, Vec<usize>) {
    let mut shapes: Vec<Vec<bool>> = Vec::new();
    let mut idx = Vec::with_capacity(lines.len());
    for l in lines {
        let s = l.shape();
        let k = match shapes.iter().position(|x| *x == s) {
            Some(k) => k,
            None => {
                shapes.push(s);
                shapes.len() - 1
            }
        };
        idx.push(k);
    }
    (shapes, idx)
}

/// A named `text define`: its name, box and lines.
type TextDef<'p> = (String, &'p Node, Vec<TxLine>);

/// The patch's `text define`s by name: each one's lines, or why it is refused.
fn text_defs(patch: &Patch) -> Result<Vec<TextDef<'_>>, (&Node, &'static str)> {
    let mut v: Vec<TextDef<'_>> = Vec::new();
    for n in patch.nodes.iter().filter(|n| is_pd_text_box(n)) {
        if let Ok(TextBox::Define(name)) = text_box(n) {
            let lines = text_lines(&n.body).map_err(|w| (n, w))?;
            if let Some(name) = name {
                if v.iter().any(|(m, _, _)| *m == name) {
                    return Err((n, PD_TEXT_DUP_REFUSAL));
                }
                v.push((name, n, lines));
            }
        }
    }
    Ok(v)
}

/// The lines of the text `name` defines in `patch`, or why a client of it is refused.
pub(crate) fn text_named(patch: &Patch, name: &str) -> Result<Vec<TxLine>, &'static str> {
    let defs = text_defs(patch).map_err(|(_, w)| w)?;
    defs.into_iter()
        .find(|(m, _, _)| m == name)
        .map(|(_, _, l)| l)
        .ok_or(PD_TEXT_NOT_FOUND_REFUSAL)
}

/// The binbuf of the text `name` defines in `patch` ([`text_raw`]), or why a client of it is refused.
pub(crate) fn text_named_raw(patch: &Patch, name: &str) -> Result<Vec<Raw>, &'static str> {
    let defs = text_defs(patch).map_err(|(_, w)| w)?;
    let n = defs
        .into_iter()
        .find(|(m, _, _)| m == name)
        .map(|(_, n, _)| n)
        .ok_or(PD_TEXT_NOT_FOUND_REFUSAL)?;
    text_raw(&n.body)
}

/// Does a message box send only `symbol NAME` messages (the one message a name inlet takes, `symbolinlet_symbol`)?
fn msg_is_symbols(n: &Node) -> bool {
    let local = n.body.split(|t| t == "\\;").next().unwrap_or(&[]);
    local
        .split(|t| t == "\\,")
        .all(|part| matches!(part, [s, _] if s == "symbol"))
}

/// Does a message box send to `name` (a `;` target)?
fn msg_sends_to(n: &Node, name: &str) -> bool {
    n.kind == NodeKind::Placeholder
        && n.name == "msg"
        && n.body.windows(2).any(|w| w[0] == "\\;" && w[1] == name)
}

/// The name inlet of `text` client `n` when a connection feeds it: the text it names can then change at run time.
pub(crate) fn text_rt_name_inlet(patch: &Patch, n: &Node) -> Option<InletIdx> {
    if !is_pd_text_box(n) {
        return None;
    }
    let b = text_box(n).ok()?;
    b.client_name()?;
    let k = b.name_inlet();
    patch
        .edges
        .iter()
        .any(|e| e.dst_node == n.index && e.dst_inlet == k)
        .then_some(k)
}

/// Is the text `name` written at run time? A `text set` / `insert` / `delete` / `fromlist` names it (a writer whose name inlet
/// is fed can name any text: every text is then written), or a message into its `text
/// define`'s left inlet can be `clear`, `set` or `addline`: an edge from anything but a message box, or a message
/// box whose local part has a message led by one of them or by a `$` atom.
pub(crate) fn text_written(patch: &Patch, name: &str) -> bool {
    let writer = patch.nodes.iter().filter(|n| is_pd_text_box(n)).any(|n| {
        matches!(
            text_box(n),
            Ok(b @ (TextBox::Set { .. }
                | TextBox::Insert { .. }
                | TextBox::Delete(_)
                | TextBox::Fromlist(_)))
                if b.client_name() == Some(name) || text_rt_name_inlet(patch, n).is_some()
        )
    });
    if writer {
        return true;
    }
    let defines: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            is_pd_text_box(n) && matches!(text_box(n), Ok(TextBox::Define(Some(m))) if m == name)
        })
        .map(|n| n.index)
        .collect();
    patch.edges.iter().any(|e| {
        if !defines.contains(&e.dst_node) || e.dst_inlet != InletIdx::new(0) {
            return false;
        }
        let Some(s) = patch.node(e.src_node) else {
            return true;
        };
        if !(s.kind == NodeKind::Placeholder && s.name == "msg") {
            return !bang_or_float_only(s, e.src_outlet);
        }
        let local = s.body.split(|t| t == "\\;").next().unwrap_or(&[]);
        local.split(|t| t == "\\,").any(|part| {
            part.first().is_some_and(|t| {
                matches!(t.as_str(), "clear" | "set" | "addline") || t.starts_with('$')
            })
        })
    })
}

/// The names the `text sequence -g` boxes of `patch` may send a line to (`text_sequence_doit`: the line's first
/// symbol after its leading numbers, a wait; a `,` keeps the target to the next `;`): the first symbol of each `;`
/// line of each such box's text. `None` (any name) when a sequenced text is written or named at run time, or its
/// text is not found or does not read.
pub(crate) fn seq_g_targets(patch: &Patch) -> Option<HashSet<String>> {
    let mut out = HashSet::new();
    for n in patch.nodes.iter().filter(|n| is_pd_text_box(n)) {
        let Ok(TextBox::Sequence { name, cfg }) = text_box(n) else {
            continue;
        };
        if !cfg.global {
            continue;
        }
        if text_rt_name_inlet(patch, n).is_some() || text_written(patch, &name) {
            return None;
        }
        let mut first = true;
        for a in text_named_raw(patch, &name).ok()? {
            match a {
                Raw::Semi => first = true,
                Raw::A(TxAtom::S(s)) if first => {
                    out.insert(s);
                    first = false;
                }
                _ => {}
            }
        }
    }
    Some(out)
}

/// Does outlet `so` of `s` send only bangs and floats (never a `clear`, `set` or `addline`)? A `trigger` outlet
/// cast `b` / `f`, and the classes whose outlets are a bang or a float.
fn bang_or_float_only(s: &Node, so: OutletIdx) -> bool {
    match s.kind {
        NodeKind::Placeholder => s.name == "floatatom",
        NodeKind::Object => match s.name.as_str() {
            "t" | "trigger" => super::super::trigger_casts(s)
                .ok()
                .and_then(|c| c.get(so.index()).copied())
                .is_some_and(|c| matches!(c, super::super::Cast::B | super::super::Cast::F)),
            nm => {
                nm == super::super::HV_CAST_B
                    || matches!(
                        nm,
                        "b" | "bang"
                            | "bng"
                            | "loadbang"
                            | "metro"
                            | "del"
                            | "delay"
                            | "f"
                            | "float"
                            | "i"
                            | "int"
                            | "tgl"
                            | "toggle"
                            | "nbx"
                            | "hsl"
                            | "vsl"
                            | "hslider"
                            | "vslider"
                    )
            }
        },
    }
}

/// A line shape of a written text: the atom types (true = a symbol) and whether a `,` ends the line.
pub(crate) type TxShape = (Vec<bool>, bool);

/// The cells of one written text (docs/DESIGN-symbols.md section 3): the line count, the post-once flag of a
/// dropped write, a shape index per line ([`TEXT_LINE_CAP`]) and the lines' atoms, `w` cells per line (a float, or
/// a symbol's id).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TxCells {
    pub(crate) cnt: u32,
    pub(crate) posted: u32,
    pub(crate) sh: u32,
    pub(crate) at: u32,
    pub(crate) w: u32,
}

/// The generation's written-text state ([`QSim::txt`]): each written text's line shapes (its `-k` lines' first,
/// then those the writers make, in the order a probe generation first made them) and its cells once allocated. A
/// probe generation appends every shape a writer makes that is not in the set yet and sets `grew`; the plan's
/// generation finds every shape in it (the shape fixpoint, build_queue.rs `bq_text_shapes`).
#[derive(Clone, Debug, Default)]
pub(crate) struct TxSim {
    pub(crate) probe: bool,
    pub(crate) shapes: std::collections::BTreeMap<String, Vec<TxShape>>,
    pub(crate) grew: bool,
    pub(crate) cells: std::collections::BTreeMap<String, TxCells>,
}

/// The shape fixpoint's start: each written text of `patch` with the shapes of its `-k` lines (empty when the patch
/// writes no text).
pub(crate) fn text_shape_seed(patch: &Patch) -> TxSim {
    let mut t = TxSim::default();
    if let Ok(defs) = text_defs(patch) {
        for (name, _, lines) in defs {
            if text_written(patch, &name) {
                let mut v: Vec<TxShape> = Vec::new();
                for l in &lines {
                    let s = (l.shape(), l.comma);
                    if !v.contains(&s) {
                        v.push(s);
                    }
                }
                t.shapes.insert(name, v);
            }
        }
    }
    t
}

/// The `-k` contents of a written text as cells hold them: every line terminated, at most [`TEXT_LINE_CAP`].
fn written_contents_ok(raw: &[Raw], lines: usize) -> bool {
    lines <= text_line_cap() && raw.last().is_none_or(|a| !matches!(a, Raw::A(_)))
}

/// The first `text` box of a libpd / pdlang-mode patch that the run-time queue does not lower, and why (module doc;
/// the text alone, the box not named).
pub(crate) fn pd_text_shape_refusal(patch: &Patch) -> Option<(&Node, Diag)> {
    let defs = match text_defs(patch) {
        Ok(d) => d,
        Err((n, w)) => return Some((n, w.into())),
    };
    for (name, n, lines) in &defs {
        if line_shapes(lines).0.len() > TEXT_SHAPE_CAP {
            return Some((n, PD_TEXT_SHAPE_CAP_REFUSAL.into()));
        }
        if text_written(patch, name) {
            let ok = text_raw(&n.body).is_ok_and(|r| written_contents_ok(&r, lines.len()));
            if !ok {
                return Some((n, pd_text_written_contents_refusal().into()));
            }
        }
        if let Some(s) = patch.nodes.iter().find(|s| {
            (s.kind == NodeKind::Object
                && matches!(s.name.as_str(), "s" | "send")
                && matches!(s.args.first(), Some(Arg::Sym(x)) if x == name))
                || msg_sends_to(s, name)
        }) {
            return Some((s, PD_TEXT_SEND_REFUSAL.into()));
        }
    }
    for n in patch.nodes.iter().filter(|n| is_pd_text_box(n)) {
        let b = match text_box(n) {
            Ok(b) => b,
            Err(w) => return Some((n, w)),
        };
        let name_inlet = match &b {
            TextBox::Define(_) => {
                // The pointer outlet: only into `print`.
                let bad = patch.edges.iter().any(|e| {
                    e.src_node == n.index
                        && e.src_outlet == OutletIdx::new(0)
                        && patch
                            .node(e.dst_node)
                            .is_some_and(|d| !(d.kind == NodeKind::Object && d.name == "print"))
                });
                if bad {
                    return Some((n, PD_TEXT_POINTER_REFUSAL.into()));
                }
                continue;
            }
            _ => b.name_inlet(),
        };
        let name = b.client_name().expect("a client");
        if !defs.iter().any(|(m, _, _)| m == name) {
            return Some((n, PD_TEXT_NOT_FOUND_REFUSAL.into()));
        }
        let fed = |k: InletIdx| {
            patch
                .edges
                .iter()
                .any(|e| e.dst_node == n.index && e.dst_inlet == k)
        };
        // A name reaches a client's name inlet at run time (`QSim::pd_text_rt_q`), except for `sequence` (its state
        // belongs to one text) and a connection from an object with no outlets (Pd cannot make it).
        let dead = patch.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == name_inlet
                && patch.node(e.src_node).is_some_and(|s| {
                    (s.kind == NodeKind::Object && s.name == "print")
                        || (s.kind == NodeKind::Placeholder
                            && s.name == "msg"
                            && !msg_is_symbols(s))
                })
        });
        if fed(name_inlet) && (dead || matches!(b, TextBox::Sequence { .. })) {
            return Some((n, PD_TEXT_NAME_INLET_REFUSAL.into()));
        }
        if let Some(w) = written_client_refusal(&b, fed, text_written(patch, name)) {
            return Some((n, w.into()));
        }
    }
    None
}

/// Why client `b` of a text (`written` at run time or not) is refused for what its inlets are fed (`fed`), if so.
fn written_client_refusal(
    b: &TextBox,
    fed: impl Fn(InletIdx) -> bool,
    written: bool,
) -> Option<&'static str> {
    match b {
        TextBox::Set { .. } if fed(InletIdx::new(2)) => Some(PD_TEXT_SET_FIELD_REFUSAL),
        TextBox::Tolist(_) if written => Some(PD_TEXT_WRITTEN_READER_REFUSAL),
        _ => None,
    }
}

/// The float of a float message (a float, `float x`, a one-float list), as Pd's float method / float inlet takes it.
fn text_float(msg: &[QAtom]) -> Option<QV> {
    match msg {
        [QAtom::F(v)] => Some(v.clone()),
        [QAtom::Sym(s), QAtom::F(v)] if s == "float" || s == "list" => Some(v.clone()),
        _ => None,
    }
}

/// The message Pd's `outlet_list` of `atoms` is (module doc).
fn list_msg(atoms: Vec<QAtom>) -> Vec<QAtom> {
    match atoms.first() {
        None => vec![QAtom::Bang],
        Some(QAtom::F(_)) => atoms,
        Some(_) if atoms.len() == 1 => {
            let mut m = vec![QAtom::Sym("symbol".into())];
            m.extend(atoms);
            m
        }
        Some(_) => {
            let mut m = vec![QAtom::Sym("list".into())];
            m.extend(atoms);
            m
        }
    }
}

/// A bang, `bang` or an empty `list` (`pd_defaultlist` calls the bang method).
fn is_bang_msg(msg: &[QAtom]) -> bool {
    matches!(msg, [QAtom::Bang]) || matches!(msg, [QAtom::Sym(s)] if s == "bang" || s == "list")
}

/// `text_tolist_bang` (x_text.c:1183-1192): the whole binbuf as one list, its terminators the symbols `;` / `,`
/// (`binbuf_addbinbuf`, src/m_binbuf.c:301-346).
pub(crate) fn tolist_msg(raw: &[Raw]) -> Vec<QAtom> {
    list_msg(
        raw.iter()
            .map(|a| match a {
                Raw::A(TxAtom::F(v)) => QAtom::F(QV::K(*v)),
                Raw::A(TxAtom::S(s)) => QAtom::Sym(s.clone()),
                Raw::Semi => QAtom::Sym(";".into()),
                Raw::Comma => QAtom::Sym(",".into()),
            })
            .collect(),
    )
}

/// The atoms of a message into `text search`'s list method: a list as it is, a float or `symbol x` as one atom
/// (`pd_defaultfloat` / `pd_defaultsymbol`), a bang as none; `None` for any other selector (Pd posts "no method").
fn search_args(msg: &[QAtom]) -> Option<Vec<QAtom>> {
    match msg {
        [QAtom::Bang] => Some(Vec::new()),
        [QAtom::F(_), ..] => Some(msg.to_vec()),
        [QAtom::Sym(s), rest @ ..] if s == "list" => Some(rest.to_vec()),
        [QAtom::Sym(s), QAtom::F(v)] if s == "float" => Some(vec![QAtom::F(v.clone())]),
        [QAtom::Sym(s), a @ (QAtom::Sym(_) | QAtom::Id(_))] if s == "symbol" => {
            Some(vec![a.clone()])
        }
        [QAtom::Sym(s)] if s == "bang" => Some(Vec::new()),
        _ => None,
    }
}

/// Does any message box of `patch` hold the word `range` (one that can reach a `text search` as its `range`
/// method)? Then every search reads its onset and range from cells; otherwise they are 0 and all lines.
fn search_range_dyn(patch: &Patch) -> bool {
    patch
        .nodes
        .iter()
        .any(|n| n.kind == NodeKind::Placeholder && n.body.iter().any(|t| t == "range"))
}

/// `text_search_range`'s int (x_text.c:1482-1487) of a constant: 0x7ffffff at or above 2^31, 0 below 0, else
/// `(int) f` (x86's INT_MIN for NaN).
fn search_range_int(f: f32) -> f32 {
    if f >= 2147483648.0 {
        134217727.0
    } else if f < 0.0 {
        0.0
    } else {
        x86_cvtt(f) as f32
    }
}

/// The constant message of `atoms`.
fn const_msg(atoms: &[TxAtom]) -> Vec<QAtom> {
    list_msg(
        atoms
            .iter()
            .map(|a| match a {
                TxAtom::F(v) => QAtom::F(QV::K(*v)),
                TxAtom::S(s) => QAtom::Sym(s.clone()),
            })
            .collect(),
    )
}

/// The line `(int) f` of `nl` lines reads (`text_nthline`'s int `line`: x86's truncation), if in range.
fn line_of(f: f32, nl: usize) -> Option<usize> {
    let k = x86_cvtt(f);
    (k >= 0 && (k as usize) < nl).then_some(k as usize)
}

/// The lines `text_search_list` walks (x_text.c:1324-1333): each terminator ends one, and so does the binbuf's last
/// atom, which is then not part of its line (`thisn = i - thisstart`): an unterminated last line is one atom shorter
/// for `text search` than for `text get`.
pub(crate) fn search_lines(raw: &[Raw]) -> Vec<Vec<TxAtom>> {
    let n = raw.len();
    let mut v = Vec::new();
    let mut start = 0;
    for (i, a) in raw.iter().enumerate() {
        if !matches!(a, Raw::A(_)) || i + 1 == n {
            v.push(
                raw[start..i]
                    .iter()
                    .filter_map(|a| match a {
                        Raw::A(x) => Some(x.clone()),
                        _ => None,
                    })
                    .collect(),
            );
            start = i + 1;
        }
    }
    v
}

/// The field and relation `text_search_list` compares input atom `j` with: key `j`'s, past the last key the field
/// after the previous one with the last key's relation (x_text.c:1391-1394).
pub(crate) fn search_key_at(keys: &[SearchKey], j: usize) -> SearchKey {
    match keys.get(j) {
        Some(k) => *k,
        None => {
            let l = keys[keys.len() - 1];
            SearchKey {
                field: l.field + (j + 1 - keys.len()),
                op: l.op,
            }
        }
    }
}

/// The verdict of one key when a matching line meets the best line so far (x_text.c:1407-1461): 1 replace, -1 keep
/// the best, 0 the next key decides. `a` is the input atom's value.
pub(crate) fn search_verdict(op: KeyOp, thisv: f32, bestv: f32, a: f32) -> i32 {
    let order = |x: f32, y: f32| -> i32 {
        if x < y {
            1
        } else if x > y {
            -1
        } else {
            0
        }
    };
    match op {
        KeyOp::Eq => 0,
        KeyOp::Gt | KeyOp::Ge => order(thisv, bestv),
        KeyOp::Lt | KeyOp::Le => order(bestv, thisv),
        KeyOp::Near => {
            if thisv >= a && bestv >= a {
                order(thisv, bestv)
            } else if thisv <= a && bestv <= a {
                order(bestv, thisv)
            } else {
                let (mut d1, mut d2) = (thisv - a, bestv - a);
                if d1 < 0.0 {
                    d1 = -d1;
                }
                if d2 < 0.0 {
                    d2 = -d2;
                }
                order(d1, d2)
            }
        }
    }
}

/// Does float field value `v` pass relation `op` against the input value `a` (x_text.c:1342-1373; `near` always)?
/// Pd fails a line on the negated relation (`<=` for `>`), so a NaN input passes every relation but `=`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(crate) fn search_passes(op: KeyOp, v: f32, a: f32) -> bool {
    match op {
        KeyOp::Eq => v == a,
        KeyOp::Gt => !(v <= a),
        KeyOp::Ge => !(v < a),
        KeyOp::Lt => !(v >= a),
        KeyOp::Le => !(v > a),
        KeyOp::Near => true,
    }
}

/// `text_search_list` over constant input atoms `args` (x_text.c:1306-1480): the best matching line of `lines`
/// ([`search_lines`]) from line `onset`, at most `range` lines, or -1. A symbol compared by a relation other than
/// `=` is refused (Pd posts).
pub(crate) fn search_const(
    lines: &[Vec<TxAtom>],
    keys: &[SearchKey],
    args: &[TxAtom],
    onset: i64,
    range: i64,
) -> Result<i32, &'static str> {
    let mut best: Option<usize> = None;
    for (k, line) in lines.iter().enumerate() {
        let k64 = k as i64;
        if k64 < onset {
            continue;
        }
        if k64 >= onset + range {
            break;
        }
        let mut ok = true;
        for (j, a) in args.iter().enumerate() {
            let key = search_key_at(keys, j);
            match (line.get(key.field), a) {
                (Some(TxAtom::F(v)), TxAtom::F(x)) => {
                    if !search_passes(key.op, *v, *x) {
                        ok = false;
                        break;
                    }
                }
                (Some(TxAtom::S(v)), TxAtom::S(x)) => {
                    if key.op != KeyOp::Eq {
                        return Err(PD_TEXT_SEARCH_SYMOP_REFUSAL);
                    }
                    if v != x {
                        ok = false;
                        break;
                    }
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        match best {
            None => best = Some(k),
            Some(b) => {
                for (j, a) in args.iter().enumerate() {
                    let key = search_key_at(keys, j);
                    if let (Some(TxAtom::F(t)), Some(TxAtom::F(bv)), TxAtom::F(x)) =
                        (line.get(key.field), lines[b].get(key.field), a)
                    {
                        match search_verdict(key.op, *t, *bv, *x) {
                            1 => {
                                best = Some(k);
                                break;
                            }
                            -1 => break,
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    Ok(best.map_or(-1, |b| b as i32))
}

/// Where `text sequence` stands (`x_onset`, `x_lastto`, `x_eaten`); `onset` is `None` past the end (0x7fffffff),
/// where the other two no longer matter (only `line` leaves it, and it clears both).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct SeqState {
    pub(crate) onset: Option<usize>,
    pub(crate) lastto: Option<String>,
    pub(crate) eaten: bool,
}

impl SeqState {
    pub(crate) const END: SeqState = SeqState {
        onset: None,
        lastto: None,
        eaten: false,
    };
}

/// What one `text_sequence_doit` sends: nothing, a message out of an outlet, or a message to every receiver of a
/// name (`-g`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SeqOut {
    Nothing,
    Out(OutletIdx, Vec<QAtom>),
    Send(String, Vec<QAtom>),
}

/// One `text_sequence_doit` (x_text.c:1586-1735) from `st` over the binbuf `raw`: what it sends, the state after it,
/// and whether it ends a `bang`'s loop (a wait or the end: `x_loop = 0`).
pub(crate) fn seq_doit(
    raw: &[Raw],
    cfg: &SeqCfg,
    st: &SeqState,
) -> Result<(SeqOut, SeqState, bool), &'static str> {
    let (main, wait_out, end_out) = cfg.outlets();
    let n = raw.len();
    let onset = match st.onset {
        Some(o) if o < n => o,
        _ => return Ok((SeqOut::Out(end_out, vec![QAtom::Bang]), SeqState::END, true)),
    };
    let term = |a: &Raw| !matches!(a, Raw::A(_));
    let is_f = |a: &Raw| matches!(a, Raw::A(TxAtom::F(_)));
    let wait = st.lastto.is_none()
        && match &raw[onset] {
            Raw::A(TxAtom::F(_)) => cfg.wait_n > 0 && !st.eaten,
            Raw::A(TxAtom::S(s)) => cfg.wait_sym.as_deref() == Some(s.as_str()),
            _ => false,
        };
    let (mut i, mut first, mut eatsemi, mut gotcomma) = (onset, onset, 1, false);
    let eaten;
    if wait {
        if is_f(&raw[onset]) {
            while i < n && i < onset + cfg.wait_n && is_f(&raw[i]) {
                i += 1;
            }
            eatsemi = 0;
        } else {
            while i < n && !term(&raw[i]) {
                i += 1;
            }
            first = onset + 1;
        }
        eaten = true;
    } else {
        while i < n && !term(&raw[i]) {
            i += 1;
        }
        eaten = false;
        gotcomma = i < n && raw[i] == Raw::Comma;
    }
    let outvec: Vec<TxAtom> = raw[first..i]
        .iter()
        .filter_map(|a| match a {
            Raw::A(x) => Some(x.clone()),
            _ => None,
        })
        .collect();
    let next_onset = i + eatsemi;
    let mut next = SeqState {
        onset: (next_onset < n).then_some(next_onset),
        lastto: st.lastto.clone(),
        eaten,
    };
    let q = |v: &[TxAtom]| -> Vec<QAtom> {
        v.iter()
            .map(|a| match a {
                TxAtom::F(x) => QAtom::F(QV::K(*x)),
                TxAtom::S(s) => QAtom::Sym(s.clone()),
            })
            .collect()
    };
    let out = if wait {
        next.lastto = None;
        let w = wait_out.ok_or(PD_TEXT_MSG_REFUSAL)?;
        SeqOut::Out(w, list_msg(q(&outvec)))
    } else if let Some(m) = main {
        let mut atoms = q(&outvec);
        if let Some(t) = &st.lastto {
            atoms.insert(0, QAtom::Sym(t.clone()));
        }
        if !gotcomma {
            next.lastto = None;
        } else if st.lastto.is_none() {
            if let Some(TxAtom::S(s)) = outvec.first() {
                next.lastto = Some(s.clone());
            }
        }
        SeqOut::Out(m, list_msg(atoms))
    } else if !outvec.is_empty() {
        let (to, left) = match &st.lastto {
            Some(t) => (t.clone(), &outvec[..]),
            None => match &outvec[0] {
                TxAtom::S(s) => (s.clone(), &outvec[1..]),
                // `bug("text sequence 2")`: a leading number is always a wait under `-g`.
                TxAtom::F(_) => return Err(PD_TEXT_MSG_REFUSAL),
            },
        };
        next.lastto = gotcomma.then(|| to.clone());
        let msg = match left.split_first() {
            Some((TxAtom::S(sel), rest)) => typed_msg(sel, q(rest)).ok_or(PD_TEXT_MSG_REFUSAL)?,
            _ => list_msg(q(left)),
        };
        SeqOut::Send(to, msg)
    } else {
        SeqOut::Nothing
    };
    if next.onset.is_none() {
        next = SeqState::END;
    }
    Ok((out, next, wait))
}

/// The message `typedmess(to, sel, rest)` delivers to a receiver (`pd_typedmess`, src/m_class.c): `bang` drops its
/// arguments, `float` takes its first number (0 for none), `symbol` one symbol, `list` the list; any other selector
/// is the message as it is. A `float` / `symbol` Pd would post for is `None`.
fn typed_msg(sel: &str, rest: Vec<QAtom>) -> Option<Vec<QAtom>> {
    match sel {
        "bang" => Some(vec![QAtom::Bang]),
        "float" => match rest.first() {
            None => Some(vec![QAtom::F(QV::K(0.0))]),
            Some(QAtom::F(v)) => Some(vec![QAtom::F(v.clone())]),
            _ => None,
        },
        "symbol" => match rest.as_slice() {
            [QAtom::Sym(_)] => {
                let mut m = vec![QAtom::Sym("symbol".into())];
                m.extend(rest);
                Some(m)
            }
            _ => None,
        },
        "list" => Some(list_msg(rest)),
        _ => {
            let mut m = vec![QAtom::Sym(sel.to_string())];
            m.extend(rest);
            Some(m)
        }
    }
}

/// One state of a sequence with its step: what it sends, the index of the state after it, whether it stops a loop.
pub(crate) type SeqStep = (SeqState, SeqOut, usize, bool);

/// The states a `text sequence` over `raw` can reach (from the end, where it starts, and from every line start
/// `line` sets), ordered by onset with the end last, each with its [`seq_doit`] step, and the state of each of the
/// `lines` line starts: every step moves to a later state, so a `bang`'s loop is one pass over them in this order.
pub(crate) fn seq_states(
    raw: &[Raw],
    lines: usize,
    cfg: &SeqCfg,
) -> Result<(Vec<SeqStep>, Vec<usize>), &'static str> {
    let starts = line_starts(raw, lines);
    let mut todo: Vec<SeqState> = starts
        .iter()
        .map(|&o| SeqState {
            onset: Some(o),
            lastto: None,
            eaten: false,
        })
        .collect();
    todo.push(SeqState::END);
    let mut seen: std::collections::BTreeMap<SeqState, (SeqOut, SeqState, bool)> =
        std::collections::BTreeMap::new();
    while let Some(s) = todo.pop() {
        if seen.contains_key(&s) {
            continue;
        }
        let (o, nx, wait) = seq_doit(raw, cfg, &s)?;
        let stop = wait || s == SeqState::END;
        todo.push(nx.clone());
        seen.insert(s, (o, nx, stop));
    }
    // Onset order (the end, `None`, sorts first in `Option`'s order: move it last).
    let mut order: Vec<SeqState> = seen.keys().cloned().collect();
    order.sort_by_key(|s| (s.onset.is_none(), s.onset, s.lastto.clone(), s.eaten));
    let ix = |s: &SeqState| order.iter().position(|x| x == s).expect("state");
    let steps: Vec<SeqStep> = order
        .iter()
        .map(|s| {
            let (o, nx, stop) = seen[s].clone();
            (s.clone(), o, ix(&nx), stop)
        })
        .collect();
    let line_ix = starts
        .iter()
        .map(|&o| {
            ix(&SeqState {
                onset: Some(o),
                lastto: None,
                eaten: false,
            })
        })
        .collect();
    Ok((steps, line_ix))
}

/// Each line's first atom in the binbuf (`text_nthline`'s `start`, x_text.c:229-248), for `lines` lines.
fn line_starts(raw: &[Raw], lines: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(lines);
    let mut cnt = 0;
    for (i, a) in raw.iter().enumerate() {
        if cnt == v.len() && v.len() < lines {
            v.push(i);
        }
        if !matches!(a, Raw::A(_)) {
            cnt += 1;
        }
    }
    v
}

/// The flat rodata layout of a text: every line atom's value in line order, and each line's first atom.
struct Flat {
    vals: Vec<f32>,
    off: Vec<usize>,
}

impl<'a> QSim<'a> {
    /// A message into pd-mode `text` box `n` (module doc).
    pub(in crate::control) fn pd_text_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let b = text_box(n).map_err(|w| super::super::coded_as(cerr(n, w.text()), &w))?;
        // A bang into `text get` / `text delete` (a float method only): `pd_defaultbang` falls to
        // `pd_defaultanything` (src/m_class.c), which posts "<class>: no method for 'bang'"; nothing is sent, and the
        // text it names (or would name) is not read.
        if inlet == InletIdx::new(0)
            && (matches!(msg, [QAtom::Bang]) || matches!(msg, [QAtom::Sym(s)] if s == "bang"))
        {
            if let Some(class) = b.no_bang_class() {
                return self.push(out, super::pd_bang_qpost(class));
            }
        }
        if text_rt_name_inlet(self.p, n).is_some() {
            return self.pd_text_rt_q(node, n, &b, inlet, msg, out, depth);
        }
        self.pd_text_named_q(node, n, b, inlet, msg, out, depth)
    }

    /// A message into `text` box `n`, `b`, naming the text `b` holds (module doc).
    #[allow(clippy::too_many_arguments)]
    fn pd_text_named_q(
        &mut self,
        node: usize,
        n: &'a Node,
        b: TextBox,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let Some(name) = b.client_name() {
            if inlet == b.name_inlet() {
                return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
            }
            let written = text_written(self.p, name);
            let fed = |k: InletIdx| {
                self.p
                    .edges
                    .iter()
                    .any(|e| e.dst_node == node && e.dst_inlet == k)
            };
            if let Some(w) = written_client_refusal(&b, fed, written) {
                return Err(cerr(n, w));
            }
            if written {
                return self.pd_text_written_q(node, n, &b, name, inlet, msg, out, depth);
            }
        }
        match b {
            TextBox::Define(_) => self.pd_text_define_q(node, n, inlet, msg, out, depth),
            TextBox::Set { .. }
            | TextBox::Insert { .. }
            | TextBox::Delete(_)
            | TextBox::Fromlist(_) => {
                unreachable!("a writer's text is written")
            }
            TextBox::Size(name) => {
                let lines = text_named(self.p, &name).map_err(|w| cerr::<Diag>(n, w))?;
                self.pd_text_size_q(node, n, &name, &lines, inlet, msg, out, depth)
            }
            TextBox::Get { name, f1, f2 } => {
                let lines = text_named(self.p, &name).map_err(|w| cerr::<Diag>(n, w))?;
                self.pd_text_get_q(node, n, &name, &lines, (f1, f2), inlet, msg, out, depth)
            }
            TextBox::Tolist(name) => {
                if inlet != InletIdx::new(0) {
                    return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
                }
                if !is_bang_msg(msg) {
                    return Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod));
                }
                let raw = text_named_raw(self.p, &name).map_err(|w| cerr::<Diag>(n, w))?;
                self.emit(node, OutletIdx::new(0), &tolist_msg(&raw), out, depth)
            }
            TextBox::Search { name, keys } => {
                if inlet != InletIdx::new(0) {
                    return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
                }
                self.pd_text_search_q(node, n, &name, &keys, msg, out, depth)
            }
            TextBox::Sequence { name, cfg } => {
                if inlet != InletIdx::new(0) {
                    return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
                }
                self.pd_text_seq_q(node, n, &name, &cfg, msg, out, depth)
            }
        }
    }

    /// `text define`'s methods (module doc).
    fn pd_text_define_q(
        &mut self,
        node: usize,
        n: &'a Node,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if inlet != InletIdx::new(0) {
            return Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod));
        }
        let sel = match msg {
            [QAtom::Bang] => "bang",
            [QAtom::Sym(s), ..] => s.as_str(),
            _ => return Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod)),
        };
        match (sel, msg.len()) {
            ("click" | "close", 1) => Ok(()),
            ("bang", 1) => {
                // `text_define_bang`: a pointer, which `print` prints as `(pointer)` (the static check admits no
                // other destination).
                let dsts = self
                    .out
                    .get(&(node, OutletIdx::new(0)))
                    .cloned()
                    .unwrap_or_default();
                for (d, _) in &dsts {
                    if self.node(*d)?.name != "print" {
                        return Err(cerr(n, PD_TEXT_POINTER_REFUSAL));
                    }
                }
                self.emit(
                    node,
                    OutletIdx::new(0),
                    &[QAtom::Sym("(pointer)".into())],
                    out,
                    depth,
                )
            }
            ("send" | "frompointer" | "topointer", _) => Err(cerr(n, PD_TEXT_POINTER_REFUSAL)),
            ("clear" | "set" | "addline", _) => match text_box(n) {
                Ok(TextBox::Define(Some(name))) if text_written(self.p, &name) => {
                    let why = cerr(n, PD_TEXT_WRITER_REFUSAL);
                    self.tx_define_write(n, &name, sel, &msg[1..], why, out)
                }
                _ => Err(cerr(n, PD_TEXT_WRITER_REFUSAL)),
            },
            ("sort" | "read" | "write", _) => Err(cerr(n, PD_TEXT_WRITER_REFUSAL)),
            _ => Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod)),
        }
    }

    /// A text's rodata table `what` (registered once per text name).
    fn text_table(&mut self, name: &str, what: &str, data: Vec<f32>) -> u32 {
        self.pd_array_table(format!("\0text\0{}\0{}", name, what), data)
    }

    /// The flat layout of `lines` (symbols interned).
    fn text_flat(&mut self, lines: &[TxLine]) -> Flat {
        let mut vals = Vec::new();
        let mut off = Vec::with_capacity(lines.len());
        for l in lines {
            off.push(vals.len());
            for a in &l.atoms {
                vals.push(match a {
                    TxAtom::F(v) => *v,
                    TxAtom::S(s) => self.syms.intern(s) as f32,
                });
            }
        }
        Flat { vals, off }
    }

    /// `if c { a } else { b }`, folded when `c` is a constant.
    fn text_if(
        &mut self,
        c: QV,
        out: &mut Vec<QStmt>,
        a: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
        b: impl FnOnce(&mut Self, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        if let QV::K(x) = c {
            return if x != 0.0 { a(self, out) } else { b(self, out) };
        }
        let (mut ta, mut tb) = (Vec::new(), Vec::new());
        a(self, &mut ta)?;
        b(self, &mut tb)?;
        self.push(out, QStmt::If(QCond::NonZero(c), ta, tb))
    }

    /// 1 when `f` reads a line of `nl` (`(int) f` in `0 .. nl`: `f > -1 && f < nl`, false for NaN), else 0.
    fn text_in_range(
        &mut self,
        n: &Node,
        f: &QV,
        nl: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        if let QV::K(x) = f {
            return Ok(QV::K(if line_of(*x, nl).is_some() { 1.0 } else { 0.0 }));
        }
        if nl == 0 {
            return Ok(QV::K(0.0));
        }
        let g = self.bin(n, out, BinOp::Gt, f.clone(), QV::K(-1.0))?;
        let h = self.bin(n, out, BinOp::Lt, f.clone(), QV::K(nl as f32))?;
        self.bin(n, out, BinOp::Mul, g, h)
    }

    /// The line number `(int) f` of a float [`Self::text_in_range`] admitted.
    fn text_line_ix(&mut self, f: &QV, nl: usize, out: &mut Vec<QStmt>) -> Result<QV, Diag> {
        match f {
            QV::K(x) => Ok(QV::K(line_of(*x, nl).unwrap_or(0) as f32)),
            _ => self.let_(out, QE::PdIdx(nl as u32, f.clone())),
        }
    }

    /// `text size` (module doc).
    #[allow(clippy::too_many_arguments)]
    fn pd_text_size_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        lines: &[TxLine],
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let nl = lines.len();
        let bang = matches!(msg, [QAtom::Bang])
            || matches!(msg, [QAtom::Sym(s)] if s == "bang" || s == "list");
        if inlet != InletIdx::new(0) {
            return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
        }
        if bang {
            return self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(nl as f32))],
                out,
                depth,
            );
        }
        let f = text_float(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        if let QV::K(x) = f {
            let v = line_of(x, nl).map_or(-1.0, |k| lines[k].atoms.len() as f32);
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(v))], out, depth);
        }
        if nl == 0 {
            return self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(-1.0))],
                out,
                depth,
            );
        }
        let ok = self.text_in_range(n, &f, nl, out)?;
        let lens: Vec<f32> = lines.iter().map(|l| l.atoms.len() as f32).collect();
        self.text_if(
            ok,
            out,
            |s, o| {
                let l = s.text_line_ix(&f, nl, o)?;
                let t = s.text_table(name, "len", lens);
                let v = s.let_(o, QE::TabRead(t, l))?;
                s.emit(node, OutletIdx::new(0), &[QAtom::F(v)], o, depth)
            },
            |s, o| s.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(-1.0))], o, depth),
        )
    }

    /// `text get`'s field number / count cells (Pd's `x_f1`, `x_f2`; the creation values at start), when a field
    /// inlet is connected.
    fn text_get_cells(&mut self, node: usize, f1: f32, f2: f32) -> u32 {
        if let Some(c) = self.text_cells.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.extend_from_slice(&[f1, f2]);
        self.text_cells.insert(node, c);
        c
    }

    /// `text get` (module doc).
    #[allow(clippy::too_many_arguments)]
    fn pd_text_get_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        lines: &[TxLine],
        (f1, f2): (f32, f32),
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let fed = |k: InletIdx| {
            self.p
                .edges
                .iter()
                .any(|e| e.dst_node == node && e.dst_inlet == k)
        };
        let dynf = fed(InletIdx::new(1)) || fed(InletIdx::new(2));
        let f = text_float(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        match inlet.index() {
            0 => {}
            1 | 2 => {
                let c = self.text_get_cells(node, f1, f2);
                return self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c + inlet.index() as u32 - 1), f),
                );
            }
            _ => return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL)),
        }
        let (v1, v2) = if dynf {
            let c = self.text_get_cells(node, f1, f2);
            let a = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
            let b = self.let_(out, QE::Load(CellId::from_untyped(c + 1)))?;
            (a, b)
        } else {
            (QV::K(f1), QV::K(f2))
        };
        if let (QV::K(a), QV::K(b)) = (&v1, &v2) {
            if *a >= 0.0 {
                self.text_field_check(n, lines, &f, x86_cvtt(*a), x86_cvtt(*b))?;
            }
        }
        let nl = lines.len();
        let ok = self.text_in_range(n, &f, nl, out)?;
        let whole = self.bin(n, out, BinOp::Lt, v1.clone(), QV::K(0.0))?;
        let w2 = whole.clone();
        self.text_if(
            ok,
            out,
            |s, o| {
                let l = s.text_line_ix(&f, nl, o)?;
                s.text_if(
                    w2,
                    o,
                    |s, o| s.text_whole_line(node, name, lines, &l, o, depth),
                    |s, o| s.text_fields(node, n, name, lines, &l, &v1, &v2, o, depth),
                )
            },
            |s, o| {
                // A line past the end: with a whole-line request, 2 and an empty list; else nothing.
                s.text_if(
                    whole,
                    o,
                    |s, o| {
                        s.emit(node, OutletIdx::new(1), &[QAtom::F(QV::K(2.0))], o, depth)?;
                        s.emit(node, OutletIdx::new(0), &[QAtom::Bang], o, depth)
                    },
                    |_, _| Ok(()),
                )
            },
        )
    }

    /// Refuse a constant field request (`sf`, `nf`, ints) Pd would post for on some line `f` can read.
    fn text_field_check(
        &self,
        n: &Node,
        lines: &[TxLine],
        f: &QV,
        sf: i32,
        nf: i32,
    ) -> Result<(), Diag> {
        let bad = |l: &TxLine| nf < 0 || sf as i64 + nf as i64 > l.atoms.len() as i64;
        let any = match f {
            QV::K(x) => line_of(*x, lines.len()).is_some_and(|k| bad(&lines[k])),
            _ => lines.iter().any(bad),
        };
        if any {
            return Err(cerr(n, PD_TEXT_FIELD_REFUSAL));
        }
        Ok(())
    }

    /// The whole line `l`: its terminator on the right outlet, then the line on the left.
    fn text_whole_line(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let QV::K(k) = l {
            let line = &lines[*k as usize];
            let c = if line.comma { 1.0 } else { 0.0 };
            self.emit(node, OutletIdx::new(1), &[QAtom::F(QV::K(c))], out, depth)?;
            return self.emit(node, OutletIdx::new(0), &const_msg(&line.atoms), out, depth);
        }
        let terms: Vec<f32> = lines
            .iter()
            .map(|x| if x.comma { 1.0 } else { 0.0 })
            .collect();
        let t = if terms.iter().all(|x| *x == terms[0]) {
            QV::K(terms[0])
        } else {
            let tt = self.text_table(name, "term", terms);
            self.let_(out, QE::TabRead(tt, l.clone()))?
        };
        self.emit(node, OutletIdx::new(1), &[QAtom::F(t)], out, depth)?;
        let (shapes, idx) = line_shapes(lines);
        let sel: Vec<f32> = idx.iter().map(|k| *k as f32).collect();
        self.text_dispatch(node, name, lines, "shape", &shapes, sel, l, l, out, depth)
    }

    /// `nf` fields of line `l` from field `sf` (`v1`, `v2`: Pd's `x_f1 >= 0`, `x_f2`).
    #[allow(clippy::too_many_arguments)]
    fn text_fields(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        v1: &QV,
        v2: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let maxlen = lines.iter().map(|x| x.atoms.len()).max().unwrap_or(0);
        // `startfield` / `nfield` as ints, clamped above to `maxlen + 1` (past every line, so a clamped request
        // stays out of range); a negative count reads nothing.
        let top = (maxlen + 2) as u32;
        let int_of = |s: &mut Self, v: &QV, o: &mut Vec<QStmt>| -> Result<QV, Diag> {
            match v {
                QV::K(x) => Ok(QV::K(x86_cvtt(*x).clamp(0, top as i32 - 1) as f32)),
                _ => s.let_(o, QE::PdIdx(top, v.clone())),
            }
        };
        let pos_n = self.bin(n, out, BinOp::Gt, v2.clone(), QV::K(-1.0))?;
        let (v1, v2) = (v1.clone(), v2.clone());
        self.text_if(
            pos_n,
            out,
            |s, o| {
                let sf = int_of(s, &v1, o)?;
                let nf = int_of(s, &v2, o)?;
                let len = match l {
                    QV::K(k) => QV::K(lines[*k as usize].atoms.len() as f32),
                    _ => {
                        let lens: Vec<f32> = lines.iter().map(|x| x.atoms.len() as f32).collect();
                        let t = s.text_table(name, "len", lens);
                        s.let_(o, QE::TabRead(t, l.clone()))?
                    }
                };
                let end = s.bin(n, o, BinOp::Add, sf.clone(), nf.clone())?;
                let fits = s.bin(n, o, BinOp::Lte, end, len)?;
                s.text_if(
                    fits,
                    o,
                    |s, o| s.text_window(node, n, name, lines, l, &sf, &nf, maxlen, o, depth),
                    |_, _| Ok(()),
                )
            },
            |_, _| Ok(()),
        )
    }

    /// The `nf` atoms of line `l` from field `sf` (the request fits the line).
    #[allow(clippy::too_many_arguments)]
    fn text_window(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        lines: &[TxLine],
        l: &QV,
        sf: &QV,
        nf: &QV,
        maxlen: usize,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let (QV::K(k), QV::K(a), QV::K(b)) = (l, sf, nf) {
            let (a, b) = (*a as usize, *b as usize);
            let m = const_msg(&lines[*k as usize].atoms[a..a + b]);
            return self.emit(node, OutletIdx::new(0), &m, out, depth);
        }
        let flat = self.text_flat(lines);
        let base = match l {
            QV::K(k) => QV::K(flat.off[*k as usize] as f32),
            _ => {
                let offs: Vec<f32> = flat.off.iter().map(|x| *x as f32).collect();
                let t = self.text_table(name, "off", offs);
                self.let_(out, QE::TabRead(t, l.clone()))?
            }
        };
        let pos = self.bin(n, out, BinOp::Add, base, sf.clone())?;
        let counts: Vec<usize> = match nf {
            QV::K(b) => vec![*b as usize],
            _ => (0..=maxlen).collect(),
        };
        // One window table per count: the shape index of the `k` atoms from each flat position (0 where they do
        // not fit in the position's line, which no fitting request reads).
        let mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)> = Vec::new();
        let mut total = 0;
        for &k in &counts {
            let mut shapes: Vec<Vec<bool>> = Vec::new();
            let mut sel = vec![0.0f32; flat.vals.len() + 1];
            for (li, line) in lines.iter().enumerate() {
                let sh = line.shape();
                for s0 in 0..=line.atoms.len() {
                    if s0 + k > line.atoms.len() {
                        break;
                    }
                    let w = sh[s0..s0 + k].to_vec();
                    let j = match shapes.iter().position(|x| *x == w) {
                        Some(j) => j,
                        None => {
                            shapes.push(w);
                            shapes.len() - 1
                        }
                    };
                    sel[flat.off[li] + s0] = j as f32;
                }
            }
            total += shapes.len();
            cases.push((k, shapes, sel));
        }
        if total > TEXT_SHAPE_CAP {
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        self.text_count_chain(node, name, lines, nf, &pos, cases, out, depth)
    }

    /// The window dispatch for each count of `cases` (a chain on the run-time count `nf`, the last case its else).
    #[allow(clippy::too_many_arguments)]
    fn text_count_chain(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        nf: &QV,
        pos: &QV,
        mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (k, shapes, sel) = cases.remove(0);
        let what = format!("win{}", k);
        if cases.is_empty() || matches!(nf, QV::K(_)) {
            return self
                .text_dispatch(node, name, lines, &what, &shapes, sel, pos, pos, out, depth);
        }
        let mut a = Vec::new();
        self.text_dispatch(
            node, name, lines, &what, &shapes, sel, pos, pos, &mut a, depth,
        )?;
        let mut b = Vec::new();
        self.text_count_chain(node, name, lines, nf, pos, cases, &mut b, depth)?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(nf.clone(), (k as f32).to_bits()), a, b),
        )
    }

    /// The message of the atoms from flat position `base` with one of `shapes`, chosen by the index table `sel`
    /// (registered as `what`) at `at`; one shape needs no table.
    #[allow(clippy::too_many_arguments)]
    fn text_dispatch(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        what: &str,
        shapes: &[Vec<bool>],
        sel: Vec<f32>,
        at: &QV,
        base: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if shapes.len() > TEXT_SHAPE_CAP {
            let n = self.node(node)?;
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        // A whole-line read indexes the line table (`at` = the line), a window the flat atoms (`at` = `base`).
        let base = if what == "shape" {
            let flat = self.text_flat(lines);
            if shapes.iter().all(|s| s.is_empty()) {
                QV::K(0.0)
            } else {
                let offs: Vec<f32> = flat.off.iter().map(|x| *x as f32).collect();
                let t = self.text_table(name, "off", offs);
                self.let_(out, QE::TabRead(t, base.clone()))?
            }
        } else {
            base.clone()
        };
        let s = if shapes.len() > 1 {
            let t = self.text_table(name, what, sel);
            Some(self.let_(out, QE::TabRead(t, at.clone()))?)
        } else {
            None
        };
        let mut chain: Vec<QStmt> = Vec::new();
        for (i, sh) in shapes.iter().enumerate().rev() {
            let mut a = Vec::new();
            self.text_shape_msg(node, name, lines, sh, &base, &mut a, depth)?;
            chain = match (&s, i + 1 == shapes.len()) {
                (_, true) => a,
                (Some(sv), false) => {
                    self.nstmt += 1;
                    vec![QStmt::If(
                        QCond::BitsEq(sv.clone(), (i as f32).to_bits()),
                        a,
                        chain,
                    )]
                }
                (None, false) => unreachable!("one shape has no dispatch"),
            };
        }
        for st in chain {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// The message of shape `sh` whose atoms are the flat values from `base`.
    #[allow(clippy::too_many_arguments)]
    fn text_shape_msg(
        &mut self,
        node: usize,
        name: &str,
        lines: &[TxLine],
        sh: &[bool],
        base: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let mut atoms = Vec::with_capacity(sh.len());
        if !sh.is_empty() {
            let flat = self.text_flat(lines);
            let t = self.text_table(name, "vals", flat.vals);
            let n = self.node(node)?;
            for (j, is_sym) in sh.iter().enumerate() {
                let ix = if j == 0 {
                    base.clone()
                } else {
                    self.bin(n, out, BinOp::Add, base.clone(), QV::K(j as f32))?
                };
                let v = self.let_(out, QE::TabRead(t, ix))?;
                atoms.push(if *is_sym { QAtom::Id(v) } else { QAtom::F(v) });
            }
        }
        self.emit(node, OutletIdx::new(0), &list_msg(atoms), out, depth)
    }

    /// A client's scratch cells (`init` their values at start), allocated once per box.
    fn text_box_cells(&mut self, node: usize, init: &[f32]) -> u32 {
        if let Some(c) = self.text_cells.get(&node) {
            return *c;
        }
        let c = self.cells.len() as u32;
        self.cells.extend_from_slice(init);
        self.text_cells.insert(node, c);
        c
    }

    /// `text search` (module doc): its `range` method, or a search for the best line matching the input atoms.
    #[allow(clippy::too_many_arguments)]
    fn pd_text_search_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        keys: &[SearchKey],
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let dynr = search_range_dyn(self.p);
        // Cells: the best line so far, `x_onset`, `x_range` (0 and 0x7fffffff at creation).
        let c = self.text_box_cells(node, &[-1.0, 0.0, 2147483648.0]);
        if let [QAtom::Sym(s), rest @ ..] = msg {
            if s == "range" {
                let [QAtom::F(a), QAtom::F(b)] = rest else {
                    return Err(cerr(n, PD_TEXT_SEARCH_KEYS_REFUSAL));
                };
                if !dynr {
                    return Err(cerr(n, "a `range` the patch scan did not see (internal)"));
                }
                for (k, v) in [(1, a), (2, b)] {
                    self.text_range_store(n, c + k, v, out)?;
                }
                return Ok(());
            }
        }
        let args = search_args(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        if args.len() < keys.len() {
            return Err(cerr(n, PD_TEXT_SEARCH_KEYS_REFUSAL));
        }
        if text_written(self.p, name) {
            return self.tx_search_q(node, n, name, keys, &args, c, dynr, out, depth);
        }
        let raw = text_named_raw(self.p, name).map_err(|w| cerr::<Diag>(n, w))?;
        let slines = search_lines(&raw);
        let consts: Option<Vec<TxAtom>> = args
            .iter()
            .map(|a| match a {
                QAtom::F(QV::K(v)) => Some(TxAtom::F(*v)),
                QAtom::Sym(s) => Some(TxAtom::S(s.clone())),
                _ => None,
            })
            .collect();
        if let (Some(k), false) = (&consts, dynr) {
            let r = search_const(&slines, keys, k, 0, 0x7fff_ffff)
                .map_err(|w| cerr::<Diag>(n, w).code(Code::SymbolValue))?;
            return self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(r as f32))],
                out,
                depth,
            );
        }
        let lines = text_named(self.p, name).map_err(|w| cerr::<Diag>(n, w))?;
        self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(-1.0)))?;
        let range = if dynr {
            let lo = self.let_(out, QE::Load(CellId::from_untyped(c + 1)))?;
            let r = self.let_(out, QE::Load(CellId::from_untyped(c + 2)))?;
            let hi = self.bin(n, out, BinOp::Add, lo.clone(), r)?;
            Some((lo, hi))
        } else {
            None
        };
        // The lines that can match at all (a field of each input atom's type), in order.
        let mut cands: Vec<usize> = Vec::new();
        for (k, line) in slines.iter().enumerate() {
            let mut conds: Vec<QCond> = Vec::new();
            let mut can = true;
            for (j, a) in args.iter().enumerate() {
                let key = search_key_at(keys, j);
                match (line.get(key.field), a) {
                    (Some(TxAtom::F(v)), QAtom::F(x)) => {
                        let v = *v;
                        match x {
                            QV::K(x) => can &= search_passes(key.op, v, *x),
                            QV::L(_) => {
                                // Pass when nonzero (`=`), or when the failing relation is zero.
                                let (op, fail) = match key.op {
                                    KeyOp::Eq => (BinOp::Eq, false),
                                    KeyOp::Gt => (BinOp::Lte, true),
                                    KeyOp::Ge => (BinOp::Lt, true),
                                    KeyOp::Lt => (BinOp::Gte, true),
                                    KeyOp::Le => (BinOp::Gt, true),
                                    KeyOp::Near => continue,
                                };
                                let t = self.bin(n, out, op, QV::K(v), x.clone())?;
                                conds.push(if fail {
                                    QCond::BitsEq(t, 0.0f32.to_bits())
                                } else {
                                    QCond::NonZero(t)
                                });
                            }
                        }
                    }
                    (Some(TxAtom::S(s)), QAtom::Sym(_) | QAtom::Id(_)) => {
                        if key.op != KeyOp::Eq {
                            return Err(cerr::<Diag>(n, PD_TEXT_SEARCH_SYMOP_REFUSAL)
                                .code(Code::SymbolValue));
                        }
                        match a {
                            QAtom::Sym(x) => can &= x == s,
                            QAtom::Id(v) => {
                                let id = self.syms.intern(s) as f32;
                                match v {
                                    QV::K(x) => can &= *x == id,
                                    QV::L(_) => conds.push(QCond::BitsEq(v.clone(), id.to_bits())),
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                    _ => can = false,
                }
                if !can {
                    break;
                }
            }
            if !can {
                continue;
            }
            if let Some((lo, hi)) = &range {
                let below = self.bin(n, out, BinOp::Lt, QV::K(k as f32), lo.clone())?;
                let past = self.bin(n, out, BinOp::Gte, QV::K(k as f32), hi.clone())?;
                conds.push(QCond::BitsEq(below, 0.0f32.to_bits()));
                conds.push(QCond::BitsEq(past, 0.0f32.to_bits()));
            }
            let mut body = Vec::new();
            if cands.is_empty() {
                self.push(
                    &mut body,
                    QStmt::Store(CellId::from_untyped(c), QV::K(k as f32)),
                )?;
            } else {
                let b = self.let_(&mut body, QE::Load(CellId::from_untyped(c)))?;
                let first = vec![QStmt::Store(CellId::from_untyped(c), QV::K(k as f32))];
                let mut other = Vec::new();
                self.text_search_better(
                    n, name, &lines, &slines, keys, &args, k, &cands, &b, c, &mut other,
                )?;
                self.push(
                    &mut body,
                    QStmt::If(QCond::BitsEq(b, (-1.0f32).to_bits()), first, other),
                )?;
            }
            for cd in conds.into_iter().rev() {
                body = vec![QStmt::If(cd, body, Vec::new())];
                self.nstmt += 1;
            }
            for st in body {
                self.push(out, st)?;
            }
            cands.push(k);
        }
        let v = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
    }

    /// Replace the best line `b` (one of `cands`) by line `k` when `k` is better: the first key whose verdict is not
    /// 0 decides ([`search_verdict`], as f32 arithmetic on 0 / 1 compares), a tie keeps `b`.
    #[allow(clippy::too_many_arguments)]
    fn text_search_better(
        &mut self,
        n: &Node,
        name: &str,
        lines: &[TxLine],
        slines: &[Vec<TxAtom>],
        keys: &[SearchKey],
        args: &[QAtom],
        k: usize,
        cands: &[usize],
        b: &QV,
        c: u32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let mut verdicts: Vec<QV> = Vec::new();
        for (j, a) in args.iter().enumerate() {
            let key = search_key_at(keys, j);
            let (Some(TxAtom::F(t)), QAtom::F(a)) = (slines[k].get(key.field), a) else {
                continue;
            };
            if key.op == KeyOp::Eq {
                continue;
            }
            let thisv = QV::K(*t);
            let bestv = if let [c0] = cands {
                match slines[*c0].get(key.field) {
                    Some(TxAtom::F(x)) => QV::K(*x),
                    _ => return Err(cerr(n, "a search candidate of another type (internal)")),
                }
            } else {
                let flat = self.text_flat(lines);
                let offs: Vec<f32> = flat.off.iter().map(|x| *x as f32).collect();
                let to = self.text_table(name, "off", offs);
                let tv = self.text_table(name, "vals", flat.vals);
                let o = self.let_(out, QE::TabRead(to, b.clone()))?;
                let ix = self.bin(n, out, BinOp::Add, o, QV::K(key.field as f32))?;
                self.let_(out, QE::TabRead(tv, ix))?
            };
            let v = self.text_verdict(n, key.op, thisv, bestv, a.clone(), out)?;
            verdicts.push(v);
        }
        // r = v_0 decides unless 0, then v_1 ...: r = v_j + (1 - v_j * v_j) * r from the last key back.
        let mut r = QV::K(0.0);
        for v in verdicts.into_iter().rev() {
            let sq = self.bin(n, out, BinOp::Mul, v.clone(), v.clone())?;
            let w = self.bin(n, out, BinOp::Sub, QV::K(1.0), sq)?;
            let wr = self.bin(n, out, BinOp::Mul, w, r)?;
            r = self.bin(n, out, BinOp::Add, v, wr)?;
        }
        let better = self.bin(n, out, BinOp::Gt, r, QV::K(0.0))?;
        self.text_if(
            better,
            out,
            |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c), QV::K(k as f32))),
            |_, _| Ok(()),
        )
    }

    /// [`search_verdict`] at run time: 1, -1 or 0.
    fn text_verdict(
        &mut self,
        n: &Node,
        op: KeyOp,
        thisv: QV,
        bestv: QV,
        a: QV,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let ord = |s: &mut Self, x: QV, y: QV, o: &mut Vec<QStmt>| -> Result<QV, Diag> {
            let lt = s.bin(n, o, BinOp::Lt, x.clone(), y.clone())?;
            let gt = s.bin(n, o, BinOp::Gt, x, y)?;
            s.bin(n, o, BinOp::Sub, lt, gt)
        };
        match op {
            KeyOp::Eq => Ok(QV::K(0.0)),
            KeyOp::Gt | KeyOp::Ge => ord(self, thisv, bestv, out),
            KeyOp::Lt | KeyOp::Le => ord(self, bestv, thisv, out),
            KeyOp::Near => {
                let both = |s: &mut Self, rel: BinOp, o: &mut Vec<QStmt>| -> Result<QV, Diag> {
                    let p = s.bin(n, o, rel, thisv.clone(), a.clone())?;
                    let q = s.bin(n, o, rel, bestv.clone(), a.clone())?;
                    s.bin(n, o, BinOp::Mul, p, q)
                };
                let c1 = both(self, BinOp::Gte, out)?;
                let c2 = both(self, BinOp::Lte, out)?;
                let x = ord(self, thisv.clone(), bestv.clone(), out)?;
                let y = ord(self, bestv.clone(), thisv.clone(), out)?;
                let d1 = self.bin(n, out, BinOp::Sub, thisv.clone(), a.clone())?;
                let d2 = self.bin(n, out, BinOp::Sub, bestv.clone(), a.clone())?;
                let d1 = self.text_abs(d1, out)?;
                let d2 = self.text_abs(d2, out)?;
                let z = ord(self, d1, d2, out)?;
                // c1 * x + (1 - c1) * (c2 * y + (1 - c2) * z)
                let c2y = self.bin(n, out, BinOp::Mul, c2.clone(), y)?;
                let nc2 = self.bin(n, out, BinOp::Sub, QV::K(1.0), c2)?;
                let nc2z = self.bin(n, out, BinOp::Mul, nc2, z)?;
                let inner = self.bin(n, out, BinOp::Add, c2y, nc2z)?;
                let c1x = self.bin(n, out, BinOp::Mul, c1.clone(), x)?;
                let nc1 = self.bin(n, out, BinOp::Sub, QV::K(1.0), c1)?;
                let rest = self.bin(n, out, BinOp::Mul, nc1, inner)?;
                self.bin(n, out, BinOp::Add, c1x, rest)
            }
        }
    }

    /// `|v|` (Pd's `if (d < 0) d = -d`: equal for every compare).
    fn text_abs(&mut self, v: QV, out: &mut Vec<QStmt>) -> Result<QV, Diag> {
        match v {
            QV::K(x) => Ok(QV::K(if x < 0.0 { -x } else { x })),
            _ => self.let_(out, QE::Un(super::super::UnOp::Abs, v)),
        }
    }

    /// `text_search_range`'s store of one float into cell `c` (x_text.c:1485-1486): see [`search_range_int`].
    fn text_range_store(
        &mut self,
        n: &Node,
        c: u32,
        f: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        if let QV::K(x) = f {
            return self.push(
                out,
                QStmt::Store(CellId::from_untyped(c), QV::K(search_range_int(*x))),
            );
        }
        let big = self.bin(n, out, BinOp::Gte, f.clone(), QV::K(2147483648.0))?;
        let nan = self.bin(n, out, BinOp::Neq, f.clone(), f.clone())?;
        let f = f.clone();
        self.text_if(
            big,
            out,
            |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c), QV::K(134217727.0))),
            |s, o| {
                s.text_if(
                    nan,
                    o,
                    |s, o| {
                        s.push(
                            o,
                            QStmt::Store(CellId::from_untyped(c), QV::K(-2147483648.0)),
                        )
                    },
                    |s, o| {
                        // `(int) f` clamped below at 0 (PdIdx's top, 0x7ffffff, gives every compare with a line
                        // number the int's answer).
                        let v = s.let_(o, QE::PdIdx(134217728, f.clone()))?;
                        s.push(o, QStmt::Store(CellId::from_untyped(c), v))
                    },
                )
            },
        )
    }

    /// `text sequence` (module doc): `line`, `step`, `stop`, `args` and the list method (`bang`), over the states
    /// [`seq_states`] finds, held as an index in a cell.
    #[allow(clippy::too_many_arguments)]
    fn pd_text_seq_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        cfg: &SeqCfg,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let raw = text_named_raw(self.p, name).map_err(|w| cerr::<Diag>(n, w))?;
        let nl = text_named(self.p, name)
            .map_err(|w| cerr::<Diag>(n, w))?
            .len();
        let (steps, line_ix) =
            seq_states(&raw, nl, cfg).map_err(|w| cerr::<Diag>(n, w).code(Code::NoMethod))?;
        let end = (steps.len() - 1) as f32;
        self.text_seq_check(node, n, cfg, &steps)?;
        // Cells: the state index (the end at creation), and the state a `bang`'s loop runs at (-1: stopped).
        let c = self.text_box_cells(node, &[end, -1.0]);
        let sel = match msg {
            [QAtom::Sym(s), ..] => s.as_str(),
            _ => "list",
        };
        match (sel, msg.len()) {
            ("step", 1) => {
                self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(-1.0)))?;
                let s = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                let mut chain: Vec<QStmt> = Vec::new();
                for (i, (_, o, nx, _)) in steps.iter().enumerate().rev() {
                    let mut a = Vec::new();
                    self.push(
                        &mut a,
                        QStmt::Store(CellId::from_untyped(c), QV::K(*nx as f32)),
                    )?;
                    self.text_seq_out(node, n, o, &mut a, depth)?;
                    self.nstmt += 1;
                    chain = vec![QStmt::If(
                        QCond::BitsEq(s.clone(), (i as f32).to_bits()),
                        a,
                        chain,
                    )];
                }
                for st in chain {
                    self.push(out, st)?;
                }
                Ok(())
            }
            ("line", 1 | 2) => {
                let f = match msg.get(1) {
                    None => QV::K(0.0),
                    Some(QAtom::F(v)) => v.clone(),
                    Some(_) => return Err(cerr(n, PD_TEXT_SEQ_LINE_REFUSAL)),
                };
                if let QV::K(x) = f {
                    let k =
                        line_of(x, nl).ok_or_else(|| cerr::<Diag>(n, PD_TEXT_SEQ_LINE_REFUSAL))?;
                    return self.push(
                        out,
                        QStmt::Store(CellId::from_untyped(c), QV::K(line_ix[k] as f32)),
                    );
                }
                // A run-time line past the end: the end, as in Pd, without its post (module doc).
                let ok = self.text_in_range(n, &f, nl, out)?;
                let tab: Vec<f32> = line_ix.iter().map(|x| *x as f32).collect();
                let what = format!("seq{}", node);
                self.text_if(
                    ok,
                    out,
                    |s, o| {
                        let l = s.text_line_ix(&f, nl, o)?;
                        let t = s.text_table(name, &what, tab);
                        let v = s.let_(o, QE::TabRead(t, l))?;
                        s.push(o, QStmt::Store(CellId::from_untyped(c), v))
                    },
                    |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c), QV::K(end))),
                )
            }
            ("stop", 1) => self.push(out, QStmt::Store(CellId::from_untyped(c + 1), QV::K(-1.0))),
            ("args", _) => Ok(()),
            ("auto", _) => Err(cerr(n, PD_TEXT_SEQ_AUTO_REFUSAL)),
            ("tempo", _) => Err(cerr(n, PD_TEXT_SEQ_TEMPO_REFUSAL)),
            ("list" | "bang" | "float" | "symbol", _) => {
                // `text_sequence_list`: `x_loop = 1`, then a step at a time until a wait or the end stops it; the
                // states are in onset order, so one pass over them in order is the loop.
                let s0 = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
                self.push(out, QStmt::Store(CellId::from_untyped(c + 1), s0))?;
                for (i, (_, o, nx, stop)) in steps.iter().enumerate() {
                    let l = self.let_(out, QE::Load(CellId::from_untyped(c + 1)))?;
                    let mut a = Vec::new();
                    self.push(
                        &mut a,
                        QStmt::Store(CellId::from_untyped(c), QV::K(*nx as f32)),
                    )?;
                    let live = if *stop { -1.0 } else { *nx as f32 };
                    self.push(
                        &mut a,
                        QStmt::Store(CellId::from_untyped(c + 1), QV::K(live)),
                    )?;
                    self.text_seq_out(node, n, o, &mut a, depth)?;
                    self.push(
                        out,
                        QStmt::If(QCond::BitsEq(l, (i as f32).to_bits()), a, Vec::new()),
                    )?;
                }
                Ok(())
            }
            _ => Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod)),
        }
    }

    /// The message one sequence step sends: out of an outlet, or to every receiver of a `-g` line's name.
    fn text_seq_out(
        &mut self,
        node: usize,
        n: &Node,
        o: &SeqOut,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match o {
            SeqOut::Nothing => Ok(()),
            SeqOut::Out(k, m) => self.emit(node, *k, m, out, depth),
            SeqOut::Send(to, m) => {
                for r in self.text_seq_receivers(n, to)? {
                    self.emit(r, OutletIdx::new(0), m, out, depth)?;
                }
                Ok(())
            }
        }
    }

    /// The receivers of a `-g` line's name, in Pd's bus order; refused when none, or when something other than a
    /// `receive` binds the name.
    fn text_seq_receivers(&self, n: &Node, to: &str) -> Result<Vec<usize>, Diag> {
        let rs = self.bus.get(to).cloned().unwrap_or_default();
        let other = self.tab_defs.contains_key(to)
            || text_defs(self.p).is_ok_and(|d| d.iter().any(|(m, _, _)| m == to))
            || self.p.nodes.iter().any(|m| {
                m.kind == NodeKind::Object
                    && matches!(
                        m.name.as_str(),
                        "value" | "v" | "s~" | "send~" | "catch~" | "delwrite~" | "table" | "array"
                    )
                    && m.args.iter().any(|a| matches!(a, Arg::Sym(x) if x == to))
            });
        if rs.is_empty() || other {
            return Err(cerr(n, PD_TEXT_SEQ_TARGET_REFUSAL));
        }
        Ok(rs)
    }

    /// Refuse a sequence whose line output can reach the box again in the same message (module doc): a walk from
    /// its left outlet (or the receivers of its `-g` names) along wires and sends, stopping at a `delay` / `pipe`.
    fn text_seq_check(
        &self,
        node: usize,
        n: &Node,
        cfg: &SeqCfg,
        steps: &[SeqStep],
    ) -> Result<(), Diag> {
        let names: Vec<String> = steps
            .iter()
            .filter_map(|(_, o, _, _)| match o {
                SeqOut::Send(to, _) => Some(to.clone()),
                _ => None,
            })
            .collect();
        self.text_seq_check_names(node, n, cfg, &names)
    }

    /// [`Self::text_seq_check`] for the `-g` target names `names`.
    fn text_seq_check_names(
        &self,
        node: usize,
        n: &Node,
        cfg: &SeqCfg,
        names: &[String],
    ) -> Result<(), Diag> {
        let mut todo: Vec<(usize, OutletIdx)> = Vec::new();
        if let (Some(m), _, _) = cfg.outlets() {
            todo.push((node, m));
        }
        for to in names {
            for r in self.text_seq_receivers(n, to)? {
                todo.push((r, OutletIdx::new(0)));
            }
        }
        let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
        while let Some(src) = todo.pop() {
            for (d, _) in self.out.get(&src).cloned().unwrap_or_default() {
                if d == node {
                    return Err(cerr(n, PD_TEXT_SEQ_REENTRY_REFUSAL));
                }
                if !seen.insert(d) || self.delay_of.contains_key(&d) {
                    continue;
                }
                if let Some(nm) = self.send_name.get(&d) {
                    for r in self.bus.get(nm).cloned().unwrap_or_default() {
                        todo.push((r, OutletIdx::new(0)));
                    }
                }
                todo.extend(self.out.keys().filter(|(s, _)| *s == d).copied());
            }
        }
        Ok(())
    }
}

/// One `binbuf_restore`d line of a `text define` `set` / `addline` message: its atoms and whether `,` ends it.
type TxNewLine = (Vec<QAtom>, bool);

/// The atoms `text_fromlist_list` (x_text.c:1214-1222, its one method) restores from a message into `text
/// fromlist`: a bang none (`pd_defaultbang` calls the list method with no atoms), a list its atoms, a float or a
/// symbol that one atom (`pd_defaultfloat` / `pd_defaultsymbol`). `None` for a message led by another selector (Pd
/// posts "no method").
fn fromlist_atoms(msg: &[QAtom]) -> Option<&[QAtom]> {
    match msg {
        [QAtom::Bang] => Some(&msg[..0]),
        [QAtom::Sym(s)] if s == "bang" => Some(&msg[..0]),
        [QAtom::Sym(s), ..] if s == "list" => Some(&msg[1..]),
        [QAtom::Sym(s), _] if s == "float" || s == "symbol" => Some(&msg[1..]),
        [QAtom::F(_), ..] => Some(msg),
        _ => None,
    }
}

/// The lines of the atoms of a `set` / `addline` message (`binbuf_restore`: the symbols `;` / `,` end a line), or
/// `None` when they end in an unterminated line or hold a run-time symbol or a `$` atom (module doc).
fn restored_lines(args: &[QAtom]) -> Option<Vec<TxNewLine>> {
    let mut lines = Vec::new();
    let mut cur = Vec::new();
    for a in args {
        match a {
            QAtom::Sym(s) if s == ";" || s == "," => {
                lines.push((std::mem::take(&mut cur), s == ","));
            }
            QAtom::Sym(s) if s.contains('$') => return None,
            QAtom::Sym(_) | QAtom::F(_) => cur.push(a.clone()),
            QAtom::Id(_) | QAtom::Bang => return None,
        }
    }
    cur.is_empty().then_some(lines)
}

/// The texts a `text` client whose name inlet is fed can name (`QSim::pd_text_rt_init`): the `text define`s the
/// client can be pointed at (its own first), the strings no `text define` names that a `symbol` can carry (Pd posts
/// "text: couldn't find text buffer" on each operation), the ids that select each (an index into `names`, or from
/// `names.len()` on into `unknown`) and the client's current-text cell (none with a single state).
#[derive(Clone, Debug, Default)]
pub(crate) struct TxRt {
    pub(crate) names: Vec<String>,
    pub(crate) unknown: Vec<String>,
    pub(crate) ids: Vec<(u32, usize)>,
    pub(crate) cell: Option<u32>,
}

impl<'a> QSim<'a> {
    /// The texts of `text` client `b` (box `n`), whose name inlet is fed, built once ([`TxRt`]). An id range from
    /// the symbol-value analysis keeps the `text define`s whose name is in it; a probe generation (every id
    /// possible) keeps them all. A `symbol NAME` message box wired to the inlet adds its name.
    fn pd_text_rt_init(&mut self, node: usize, n: &Node, b: &TextBox) -> Result<(), Diag> {
        if self.txt_rt.contains_key(&node) {
            return Ok(());
        }
        let own = b.client_name().expect("a client").to_string();
        let defined: Vec<String> = text_defs(self.p)
            .map_err(|(_, w)| cerr::<Diag>(n, w))?
            .into_iter()
            .map(|(m, _, _)| m)
            .collect();
        let ni = b.name_inlet();
        let mut consts: Vec<String> = Vec::new();
        for e in self
            .p
            .edges
            .iter()
            .filter(|e| e.dst_node == node && e.dst_inlet == ni)
        {
            if let Some(s) = self
                .p
                .node(e.src_node)
                .filter(|s| s.kind == NodeKind::Placeholder && s.name == "msg")
            {
                for w in s.body.windows(2) {
                    if w[0] == "symbol" && !w[1].starts_with('$') && !consts.contains(&w[1]) {
                        consts.push(w[1].clone());
                    }
                }
            }
        }
        let nsyms = self.syms.names().len() as i64;
        let dom = self
            .mkfn
            .doms
            .get(&(node, super::makefilename::MkKind::Name(0)))
            .cloned();
        // `None`: every `text define` is a candidate (a probe generation, or no site sends the box an id);
        // `Some(range)`: the analysis's id range, empty when it is open (the name store refuses).
        let span: Option<(u32, u32)> = if self.mkfn.probe {
            None
        } else {
            dom.map(|iv| {
                super::makefilename::int_span(&iv, 4_294_967_296.0)
                    .filter(|(a, b)| {
                        *a >= 0
                            && *b < nsyms
                            && ((*b - *a) as usize) < super::makefilename::MKFN_SET_CAP
                    })
                    .map_or((1, 0), |(a, b)| (a as u32, b as u32))
            })
        };
        let mut names = vec![own];
        for d in &defined {
            let take = consts.contains(d)
                || match span {
                    None => true,
                    Some((a, b)) => self.syms.get(d).is_some_and(|i| (a..=b).contains(&i)),
                };
            if take && !names.contains(d) {
                names.push(d.clone());
            }
        }
        let mut unknown: Vec<String> = consts
            .into_iter()
            .filter(|c| !defined.contains(c))
            .collect();
        let mut ids = Vec::new();
        match span {
            None => {
                for (pos, s) in names.iter().enumerate() {
                    ids.push((self.syms.intern(s), pos));
                }
            }
            Some((a, b)) => {
                for id in a..=b {
                    let s = self.syms.names()[id as usize].clone();
                    let pos = match names.iter().position(|t| *t == s) {
                        Some(p) => p,
                        None => {
                            let j = match unknown.iter().position(|u| *u == s) {
                                Some(j) => j,
                                None => {
                                    unknown.push(s);
                                    unknown.len() - 1
                                }
                            };
                            names.len() + j
                        }
                    };
                    ids.push((id, pos));
                }
            }
        }
        let cell = if names.len() + unknown.len() > 1 {
            let c = self.cells.len() as u32;
            self.cells.push(0.0);
            Some(c)
        } else {
            None
        };
        self.txt_rt.insert(
            node,
            TxRt {
                names,
                unknown,
                ids,
                cell,
            },
        );
        Ok(())
    }

    /// A message into `text` client `b` (box `n`) whose name inlet is fed: a `symbol` into the name inlet stores
    /// the text it names in the box's cell (`symbolinlet_symbol`); any other inlet's message dispatches on the cell
    /// to the client's code over each candidate text, and a name that is no `text define` posts Pd's error and
    /// does nothing more (`text_client_getbuf`, x_text.c:658-672, which every operation calls first). Only inlet 0
    /// reads the text: a field inlet stores its number whatever the name.
    #[allow(clippy::too_many_arguments)]
    fn pd_text_rt_q(
        &mut self,
        node: usize,
        n: &'a Node,
        b: &TextBox,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if matches!(b, TextBox::Sequence { .. }) {
            return Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL));
        }
        self.pd_text_rt_init(node, n, b)?;
        let rt = self.txt_rt.get(&node).cloned().expect("built");
        if inlet == b.name_inlet() {
            return self.pd_text_name_q(node, n, msg, &rt, out);
        }
        let Some(c) = rt.cell.filter(|_| inlet == InletIdx::new(0)) else {
            return self.pd_text_named_q(
                node,
                n,
                b.with_name(&rt.names[0]),
                inlet,
                msg,
                out,
                depth,
            );
        };
        let states = rt.names.len() + rt.unknown.len();
        let lv = self.let_(out, QE::Load(CellId::from_untyped(c)))?;
        let mut tail: Vec<QStmt> = Vec::new();
        for i in (0..states).rev() {
            let mut body = Vec::new();
            match rt.names.get(i) {
                Some(name) => {
                    self.pd_text_named_q(node, n, b.with_name(name), inlet, msg, &mut body, depth)?
                }
                None => {
                    let name = &rt.unknown[i - rt.names.len()];
                    let atoms = [
                        "text:",
                        "couldn't",
                        "find",
                        "text",
                        "buffer",
                        &format!("'{}'", name),
                    ]
                    .iter()
                    .map(|s| QAtom::Sym(s.to_string()))
                    .collect();
                    self.push(
                        &mut body,
                        QStmt::Print {
                            label: "error".to_string(),
                            atoms,
                        },
                    )?;
                }
            }
            if i + 1 == states {
                tail = body;
            } else {
                self.nstmt += 1;
                tail = vec![QStmt::If(
                    QCond::BitsEq(lv.clone(), (i as f32).to_bits()),
                    body,
                    tail,
                )];
            }
        }
        out.extend(tail);
        Ok(())
    }

    /// A message into the name inlet of `text` client `n`: `symbol <id>` selects by a chain on the id over the
    /// range's ids (the id's bound is recorded in a probe generation and refused when open), `symbol NAME` stores
    /// the constant's state; anything else is refused.
    fn pd_text_name_q(
        &mut self,
        node: usize,
        n: &Node,
        msg: &[QAtom],
        rt: &TxRt,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        match msg {
            [QAtom::Sym(s), QAtom::Id(v)] if s == "symbol" => {
                self.name_span(n, node, super::makefilename::MkKind::Name(0), v, out)
                    .map_err(|_| cerr::<Diag>(n, PD_TEXT_NAME_OPEN_REFUSAL))?;
                let Some(c) = rt.cell else {
                    return Ok(());
                };
                let mut ids = rt.ids.clone();
                ids.sort();
                let bodies = ids
                    .into_iter()
                    .map(|(id, pos)| {
                        (
                            id,
                            vec![QStmt::Store(CellId::from_untyped(c), QV::K(pos as f32))],
                        )
                    })
                    .collect();
                self.id_chain(&v.clone(), bodies, Vec::new(), out)
            }
            [QAtom::Sym(s), QAtom::Sym(x)] if s == "symbol" => {
                let pos = rt.names.iter().position(|m| m == x).or_else(|| {
                    rt.unknown
                        .iter()
                        .position(|m| m == x)
                        .map(|j| rt.names.len() + j)
                });
                match (pos, rt.cell) {
                    (Some(p), Some(c)) => {
                        self.push(out, QStmt::Store(CellId::from_untyped(c), QV::K(p as f32)))
                    }
                    (Some(_), None) => Ok(()),
                    (None, _) => Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL)),
                }
            }
            _ => Err(cerr(n, PD_TEXT_NAME_INLET_REFUSAL)),
        }
    }
}

impl<'a> QSim<'a> {
    /// A message into client `b` of the written text `name` (module doc, "Written texts").
    #[allow(clippy::too_many_arguments)]
    fn pd_text_written_q(
        &mut self,
        node: usize,
        n: &'a Node,
        b: &TextBox,
        name: &str,
        inlet: InletIdx,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        match (b, inlet.index()) {
            (TextBox::Size(_), 0) => self.tx_size_q(node, n, name, msg, out, depth),
            (TextBox::Get { f1, f2, .. }, 0) => {
                self.tx_get_q(node, n, name, (*f1, *f2), msg, out, depth)
            }
            (TextBox::Get { f1, f2, .. }, 1 | 2) => {
                let f = text_float(msg)
                    .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
                let c = self.text_get_cells(node, *f1, *f2);
                self.push(
                    out,
                    QStmt::Store(CellId::from_untyped(c + inlet.index() as u32 - 1), f),
                )
            }
            (TextBox::Set { f1, .. } | TextBox::Insert { f1, .. }, 1) => {
                let f = text_float(msg)
                    .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
                let c = self.text_box_cells(node, &[*f1]);
                self.push(out, QStmt::Store(CellId::from_untyped(c), f))
            }
            (TextBox::Set { f1, f2, .. }, 0) => {
                let lf = self.tx_line_arg(node, n, *f1, out)?;
                self.tx_set_q(n, name, lf, *f2, msg, out)
            }
            (TextBox::Insert { f1, .. }, 0) => {
                let lf = self.tx_line_arg(node, n, *f1, out)?;
                self.tx_insert_q(n, name, lf, msg, out)
            }
            (TextBox::Delete(_), 0) => self.tx_delete_q(n, name, msg, out),
            (TextBox::Fromlist(_), 0) => {
                let atoms = fromlist_atoms(msg)
                    .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
                let why = cerr::<Diag>(n, PD_TEXT_FROMLIST_REFUSAL).code(Code::NoTableName);
                self.tx_define_write(n, name, "set", atoms, why, out)
            }
            (TextBox::Sequence { cfg, .. }, 0) => {
                self.tx_seq_q(node, n, name, cfg, msg, out, depth)
            }
            (TextBox::Search { keys, .. }, 0) => {
                self.pd_text_search_q(node, n, name, keys, msg, out, depth)
            }
            (TextBox::Set { .. }, 2) => Err(cerr(n, PD_TEXT_SET_FIELD_REFUSAL)),
            _ => Err(cerr(n, PD_TEXT_WRITTEN_READER_REFUSAL)),
        }
    }

    /// The line shapes of the written text `name` so far.
    fn tx_shapes(&self, name: &str) -> Vec<TxShape> {
        self.txt.shapes.get(name).cloned().unwrap_or_default()
    }

    /// The index of line shape `sh` of the written text `name`: a probe generation adds a shape it has not seen.
    fn tx_shape_ix(&mut self, n: &Node, name: &str, sh: TxShape) -> Result<usize, Diag> {
        let probe = self.txt.probe;
        let v = self.txt.shapes.entry(name.to_string()).or_default();
        if let Some(k) = v.iter().position(|x| *x == sh) {
            return Ok(k);
        }
        if !probe {
            return Err(cerr(
                n,
                "a line shape of a written text that the shape fixpoint did not find (internal)",
            ));
        }
        v.push(sh);
        self.txt.grew = true;
        Ok(v.len() - 1)
    }

    /// The cells of the written text `name` ([`TxCells`]), allocated at first use and initialised to its `-k`
    /// contents (each symbol as its id).
    fn tx_cells(&mut self, n: &Node, name: &str) -> Result<TxCells, Diag> {
        if let Some(c) = self.txt.cells.get(name) {
            return Ok(*c);
        }
        let raw = text_named_raw(self.p, name).map_err(|w| cerr::<Diag>(n, w))?;
        let lines = text_named(self.p, name).map_err(|w| cerr::<Diag>(n, w))?;
        if !written_contents_ok(&raw, lines.len()) {
            return Err(cerr(n, &pd_text_written_contents_refusal()));
        }
        let mut ix = Vec::with_capacity(lines.len());
        for l in &lines {
            ix.push(self.tx_shape_ix(n, name, (l.shape(), l.comma))?);
        }
        let w = self
            .tx_shapes(name)
            .iter()
            .map(|s| s.0.len())
            .max()
            .unwrap_or(0);
        let cap = text_line_cap();
        let base = self.cells.len() as u32;
        let mut init = vec![0.0f32; 2 + cap + cap * w];
        init[0] = lines.len() as f32;
        for (i, l) in lines.iter().enumerate() {
            init[2 + i] = ix[i] as f32;
            for (j, a) in l.atoms.iter().enumerate() {
                init[2 + cap + i * w + j] = match a {
                    TxAtom::F(v) => *v,
                    TxAtom::S(s) => self.syms.intern(s) as f32,
                };
            }
        }
        self.cells.extend(init);
        let c = TxCells {
            cnt: base,
            posted: base + 1,
            sh: base + 2,
            at: base + 2 + cap as u32,
            w: w as u32,
        };
        self.txt.cells.insert(name.to_string(), c);
        Ok(c)
    }

    /// The flat atom index `i * w + j` of field `j` of line `i`.
    fn tx_at(
        &mut self,
        n: &Node,
        c: &TxCells,
        i: &QV,
        j: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        if let QV::K(x) = i {
            return Ok(QV::K(*x * c.w as f32 + j as f32));
        }
        let r = self.bin(n, out, BinOp::Mul, i.clone(), QV::K(c.w as f32))?;
        if j == 0 {
            return Ok(r);
        }
        self.bin(n, out, BinOp::Add, r, QV::K(j as f32))
    }

    /// 1 when `f` names an existing line of `cnt` (`(int) f` in `0 .. cnt`: `f > -1 && f < cnt`, false for NaN).
    fn tx_line_ok(&mut self, n: &Node, f: &QV, cnt: &QV, out: &mut Vec<QStmt>) -> Result<QV, Diag> {
        let g = self.bin(n, out, BinOp::Gt, f.clone(), QV::K(-1.0))?;
        if g == QV::K(0.0) {
            return Ok(g);
        }
        let h = self.bin(n, out, BinOp::Lt, f.clone(), cnt.clone())?;
        self.bin(n, out, BinOp::Mul, g, h)
    }

    /// The line `(int) f` of a float [`Self::tx_line_ok`] admitted (below [`TEXT_LINE_CAP`]).
    fn tx_line_ix(&mut self, f: &QV, out: &mut Vec<QStmt>) -> Result<QV, Diag> {
        self.text_line_ix(f, text_line_cap(), out)
    }

    /// The fields `from ..` of line `i` with the types `sh`, as the message `outlet_list` sends.
    fn tx_line_msg(
        &mut self,
        n: &Node,
        c: &TxCells,
        sh: &[bool],
        i: &QV,
        from: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<Vec<QAtom>, Diag> {
        let mut atoms = Vec::with_capacity(sh.len());
        for (j, is_sym) in sh.iter().enumerate() {
            let ix = self.tx_at(n, c, i, from + j, out)?;
            let v = self.let_(
                out,
                QE::CellAt(CellId::from_untyped(c.at), text_line_cap() as u32 * c.w, ix),
            )?;
            atoms.push(if *is_sym { QAtom::Id(v) } else { QAtom::F(v) });
        }
        Ok(list_msg(atoms))
    }

    /// A dispatch on the shape index `s` over `k` shapes: `body(q)` for shape `q` (the last one the chain's else).
    fn tx_dispatch(
        &mut self,
        n: &Node,
        s: &QV,
        k: usize,
        out: &mut Vec<QStmt>,
        mut body: impl FnMut(&mut Self, usize, &mut Vec<QStmt>) -> Result<(), Diag>,
    ) -> Result<(), Diag> {
        if k > TEXT_SHAPE_CAP {
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        let mut chain: Vec<QStmt> = Vec::new();
        for q in (0..k).rev() {
            let mut a = Vec::new();
            body(self, q, &mut a)?;
            chain = if q + 1 == k {
                a
            } else {
                self.nstmt += 1;
                vec![QStmt::If(
                    QCond::BitsEq(s.clone(), (q as f32).to_bits()),
                    a,
                    chain,
                )]
            };
        }
        for st in chain {
            self.push(out, st)?;
        }
        Ok(())
    }

    /// A per-shape value `vals[q]` at the shape index `s`: a constant when all are equal, else a lookup in the
    /// text's rodata table `what`.
    fn tx_per_shape(
        &mut self,
        name: &str,
        what: &str,
        vals: Vec<f32>,
        s: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        if vals.iter().all(|x| *x == vals[0]) {
            return Ok(QV::K(vals[0]));
        }
        let t = self.text_table(name, what, vals);
        self.let_(out, QE::TabRead(t, s.clone()))
    }

    /// `text size` of a written text: a bang the line count, a float line `(int) f`'s atoms or -1.
    fn tx_size_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = self.tx_cells(n, name)?;
        if is_bang_msg(msg) {
            let v = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
            return self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth);
        }
        let f = text_float(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let ok = self.tx_line_ok(n, &f, &cnt, out)?;
        let shapes = self.tx_shapes(name);
        self.text_if(
            ok,
            out,
            |s, o| {
                if shapes.is_empty() {
                    return Ok(());
                }
                let i = s.tx_line_ix(&f, o)?;
                let sv = s.let_(
                    o,
                    QE::CellAt(CellId::from_untyped(c.sh), text_line_cap() as u32, i),
                )?;
                let lens = shapes.iter().map(|x| x.0.len() as f32).collect();
                let v = s.tx_per_shape(name, "wlen", lens, &sv, o)?;
                s.emit(node, OutletIdx::new(0), &[QAtom::F(v)], o, depth)
            },
            |s, o| s.emit(node, OutletIdx::new(0), &[QAtom::F(QV::K(-1.0))], o, depth),
        )
    }

    /// `text get` of a written text, its field number and count the creation arguments (module doc).
    #[allow(clippy::too_many_arguments)]
    fn tx_get_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        (f1, f2): (f32, f32),
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let f = text_float(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let c = self.tx_cells(n, name)?;
        let shapes = self.tx_shapes(name);
        let fed = self
            .p
            .edges
            .iter()
            .any(|e| e.dst_node == node && matches!(e.dst_inlet.index(), 1 | 2));
        if fed {
            let cf = self.text_get_cells(node, f1, f2);
            let v1 = self.let_(out, QE::Load(CellId::from_untyped(cf)))?;
            let v2 = self.let_(out, QE::Load(CellId::from_untyped(cf + 1)))?;
            return self.tx_get_dyn(node, n, name, &c, &shapes, &f, (v1, v2), out, depth);
        }
        let whole = f1 < 0.0;
        let (sf, nf) = (x86_cvtt(f1), x86_cvtt(f2));
        if !whole
            && (nf < 0
                || shapes
                    .iter()
                    .any(|s| sf as i64 + nf as i64 > s.0.len() as i64))
        {
            return Err(cerr(n, PD_TEXT_FIELD_REFUSAL));
        }
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let ok = self.tx_line_ok(n, &f, &cnt, out)?;
        self.text_if(
            ok,
            out,
            |s, o| {
                if shapes.is_empty() {
                    return Ok(());
                }
                let i = s.tx_line_ix(&f, o)?;
                let sv = s.let_(
                    o,
                    QE::CellAt(
                        CellId::from_untyped(c.sh),
                        text_line_cap() as u32,
                        i.clone(),
                    ),
                )?;
                if whole {
                    let terms = shapes.iter().map(|x| if x.1 { 1.0 } else { 0.0 }).collect();
                    let t = s.tx_per_shape(name, "wterm", terms, &sv, o)?;
                    s.emit(node, OutletIdx::new(1), &[QAtom::F(t)], o, depth)?;
                }
                s.tx_dispatch(n, &sv, shapes.len(), o, |s, q, o| {
                    let sh = &shapes[q].0;
                    let (from, sh) = if whole {
                        (0, &sh[..])
                    } else {
                        (sf as usize, &sh[sf as usize..(sf + nf) as usize])
                    };
                    let m = s.tx_line_msg(n, &c, sh, &i, from, o)?;
                    s.emit(node, OutletIdx::new(0), &m, o, depth)
                })
            },
            |s, o| {
                if !whole {
                    return Ok(());
                }
                s.emit(node, OutletIdx::new(1), &[QAtom::F(QV::K(2.0))], o, depth)?;
                s.emit(node, OutletIdx::new(0), &[QAtom::Bang], o, depth)
            },
        )
    }

    /// `text get` of a written text whose field number `v1` and count `v2` are the cells its inlets 1 and 2 set
    /// (`text_get_float`, x_text.c:813-857): `v1 < 0` the whole line, as [`Self::tx_get_q`]; else, when the line
    /// exists, `v2` atoms from field `v1` if they fit the line and `v2` is not negative, else nothing (Pd posts).
    #[allow(clippy::too_many_arguments)]
    fn tx_get_dyn(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        c: &TxCells,
        shapes: &[TxShape],
        f: &QV,
        (v1, v2): (QV, QV),
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = *c;
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let ok = self.tx_line_ok(n, f, &cnt, out)?;
        let whole = self.bin(n, out, BinOp::Lt, v1.clone(), QV::K(0.0))?;
        let w2 = whole.clone();
        self.text_if(
            ok,
            out,
            |s, o| {
                if shapes.is_empty() {
                    return Ok(());
                }
                let i = s.tx_line_ix(f, o)?;
                let sv = s.let_(
                    o,
                    QE::CellAt(
                        CellId::from_untyped(c.sh),
                        text_line_cap() as u32,
                        i.clone(),
                    ),
                )?;
                s.text_if(
                    w2,
                    o,
                    |s, o| {
                        let terms = shapes.iter().map(|x| if x.1 { 1.0 } else { 0.0 }).collect();
                        let t = s.tx_per_shape(name, "wterm", terms, &sv, o)?;
                        s.emit(node, OutletIdx::new(1), &[QAtom::F(t)], o, depth)?;
                        s.tx_dispatch(n, &sv, shapes.len(), o, |s, q, o| {
                            let m = s.tx_line_msg(n, &c, &shapes[q].0, &i, 0, o)?;
                            s.emit(node, OutletIdx::new(0), &m, o, depth)
                        })
                    },
                    |s, o| s.tx_fields(node, n, name, &c, shapes, &i, &sv, (&v1, &v2), o, depth),
                )
            },
            |s, o| {
                s.text_if(
                    whole,
                    o,
                    |s, o| {
                        s.emit(node, OutletIdx::new(1), &[QAtom::F(QV::K(2.0))], o, depth)?;
                        s.emit(node, OutletIdx::new(0), &[QAtom::Bang], o, depth)
                    },
                    |_, _| Ok(()),
                )
            },
        )
    }

    /// `v2` atoms of line `i` (shape index `sv`) from field `v1` (`v1 >= 0`): nothing for a negative count or a
    /// request past the line's end. The count is a chain over `0 ..= W` (the widest shape); for each count a rodata
    /// table maps (shape, first field) to the window's atom types, and the window's atoms are the cells from the
    /// line's field `v1`.
    #[allow(clippy::too_many_arguments)]
    fn tx_fields(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        c: &TxCells,
        shapes: &[TxShape],
        i: &QV,
        sv: &QV,
        (v1, v2): (&QV, &QV),
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let maxw = shapes.iter().map(|s| s.0.len()).max().unwrap_or(0);
        // `startfield` / `nfield` as ints, clamped above to `maxw + 1` (past every line, so a clamped request stays
        // out of range).
        let top = (maxw + 2) as u32;
        let int_of = |s: &mut Self, v: &QV, o: &mut Vec<QStmt>| -> Result<QV, Diag> {
            match v {
                QV::K(x) => Ok(QV::K(x86_cvtt(*x).clamp(0, top as i32 - 1) as f32)),
                _ => s.let_(o, QE::PdIdx(top, v.clone())),
            }
        };
        // Every (count, window types) the shapes can give, and per count the window index of (shape, first field).
        let stride = maxw + 1;
        let mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)> = Vec::new();
        let mut total = 0;
        for k in 0..=maxw {
            let mut wins: Vec<Vec<bool>> = Vec::new();
            let mut sel = vec![0.0f32; shapes.len() * stride];
            for (q, (ty, _)) in shapes.iter().enumerate() {
                for s0 in 0..=ty.len() {
                    if s0 + k > ty.len() {
                        break;
                    }
                    let w = ty[s0..s0 + k].to_vec();
                    let j = match wins.iter().position(|x| *x == w) {
                        Some(j) => j,
                        None => {
                            wins.push(w);
                            wins.len() - 1
                        }
                    };
                    sel[q * stride + s0] = j as f32;
                }
            }
            total += wins.len();
            cases.push((k, wins, sel));
        }
        if total > TEXT_SHAPE_CAP {
            return Err(cerr(n, PD_TEXT_SHAPE_CAP_REFUSAL));
        }
        let pos_n = self.bin(n, out, BinOp::Gt, v2.clone(), QV::K(-1.0))?;
        let c = *c;
        self.text_if(
            pos_n,
            out,
            |s, o| {
                let sf = int_of(s, v1, o)?;
                let nf = int_of(s, v2, o)?;
                let lens = shapes.iter().map(|x| x.0.len() as f32).collect();
                let len = s.tx_per_shape(name, "wlen", lens, sv, o)?;
                let end = s.bin(n, o, BinOp::Add, sf.clone(), nf.clone())?;
                let fits = s.bin(n, o, BinOp::Lte, end, len)?;
                s.text_if(
                    fits,
                    o,
                    |s, o| {
                        let row = s.bin(n, o, BinOp::Mul, sv.clone(), QV::K(stride as f32))?;
                        let at = s.bin(n, o, BinOp::Add, row, sf.clone())?;
                        let base = s.tx_at(n, &c, i, 0, o)?;
                        let first = s.bin(n, o, BinOp::Add, base, sf.clone())?;
                        s.tx_count_chain(node, n, name, &c, &nf, &at, &first, cases, o, depth)
                    },
                    |_, _| Ok(()),
                )
            },
            |_, _| Ok(()),
        )
    }

    /// The window dispatch of [`Self::tx_fields`] for each count of `cases` (a chain on the run-time count `nf`,
    /// the last case its else): the window index from the count's table at `at`, its atoms the cells from `first`.
    #[allow(clippy::too_many_arguments)]
    fn tx_count_chain(
        &mut self,
        node: usize,
        n: &Node,
        name: &str,
        c: &TxCells,
        nf: &QV,
        at: &QV,
        first: &QV,
        mut cases: Vec<(usize, Vec<Vec<bool>>, Vec<f32>)>,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        if let QV::K(k) = nf {
            cases.retain(|x| x.0 == *k as usize);
        }
        let (k, wins, sel) = cases.remove(0);
        let mut a = Vec::new();
        let wv = if wins.len() > 1 {
            let t = self.text_table(name, &format!("wwin{}", k), sel);
            self.let_(&mut a, QE::TabRead(t, at.clone()))?
        } else {
            QV::K(0.0)
        };
        self.tx_dispatch(n, &wv, wins.len(), &mut a, |s, q, o| {
            let mut atoms = Vec::with_capacity(wins[q].len());
            for (j, is_sym) in wins[q].iter().enumerate() {
                let ix = s.bin(n, o, BinOp::Add, first.clone(), QV::K(j as f32))?;
                let v = s.let_(
                    o,
                    QE::CellAt(CellId::from_untyped(c.at), text_line_cap() as u32 * c.w, ix),
                )?;
                atoms.push(if *is_sym { QAtom::Id(v) } else { QAtom::F(v) });
            }
            s.emit(node, OutletIdx::new(0), &list_msg(atoms), o, depth)
        })?;
        if cases.is_empty() {
            for st in a {
                self.push(out, st)?;
            }
            return Ok(());
        }
        let mut b = Vec::new();
        self.tx_count_chain(node, n, name, c, nf, at, first, cases, &mut b, depth)?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(nf.clone(), (k as f32).to_bits()), a, b),
        )
    }

    /// `text search` over the written text `name` (`text_search_list`, x_text.c:1306-1480): every line slot below
    /// [`TEXT_LINE_CAP`] is unrolled; a slot below the line count dispatches on its shape, and a shape whose field
    /// types fit the input atoms compares the cells at run time. A matching line replaces the best one (cell `cb`, -1
    /// at the start) when there is none yet or [`Self::text_search_better`]'s verdict says so. `dynr`: the patch
    /// sends `range` (cells `cb + 1`, `cb + 2`).
    #[allow(clippy::too_many_arguments)]
    fn tx_search_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        keys: &[SearchKey],
        args: &[QAtom],
        cb: u32,
        dynr: bool,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let c = self.tx_cells(n, name)?;
        let shapes = self.tx_shapes(name);
        // Per shape: can a line of it match these input types at all (a field of each atom's type)?
        let mut can: Vec<bool> = Vec::with_capacity(shapes.len());
        for (ty, _) in &shapes {
            let mut ok = true;
            for (j, a) in args.iter().enumerate() {
                let key = search_key_at(keys, j);
                let sym = matches!(a, QAtom::Sym(_) | QAtom::Id(_));
                match ty.get(key.field) {
                    Some(t) if *t == sym => {
                        if sym && key.op != KeyOp::Eq {
                            return Err(cerr::<Diag>(n, PD_TEXT_SEARCH_SYMOP_REFUSAL)
                                .code(Code::SymbolValue));
                        }
                    }
                    _ => ok = false,
                }
            }
            can.push(ok);
        }
        self.push(out, QStmt::Store(CellId::from_untyped(cb), QV::K(-1.0)))?;
        if !can.iter().any(|x| *x) {
            return self.emit(
                node,
                OutletIdx::new(0),
                &[QAtom::F(QV::K(-1.0))],
                out,
                depth,
            );
        }
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let range = if dynr {
            let lo = self.let_(out, QE::Load(CellId::from_untyped(cb + 1)))?;
            let r = self.let_(out, QE::Load(CellId::from_untyped(cb + 2)))?;
            let hi = self.bin(n, out, BinOp::Add, lo.clone(), r)?;
            Some((lo, hi))
        } else {
            None
        };
        for k in 0..text_line_cap() {
            let kv = QV::K(k as f32);
            let mut slot = Vec::new();
            let sv = self.let_(&mut slot, QE::Load(CellId::from_untyped(c.sh + k as u32)))?;
            self.tx_dispatch(n, &sv, shapes.len(), &mut slot, |s, q, o| {
                if !can[q] {
                    return Ok(());
                }
                let mut conds: Vec<QCond> = Vec::new();
                let mut vals: Vec<QV> = Vec::with_capacity(args.len());
                for (j, a) in args.iter().enumerate() {
                    let key = search_key_at(keys, j);
                    let cell = c.at + (k * c.w as usize + key.field) as u32;
                    let v = s.let_(o, QE::Load(CellId::from_untyped(cell)))?;
                    vals.push(v.clone());
                    match a {
                        QAtom::F(x) => {
                            // Pass when nonzero (`=`), or when the failing relation is zero.
                            let (op, fail) = match key.op {
                                KeyOp::Eq => (BinOp::Eq, false),
                                KeyOp::Gt => (BinOp::Lte, true),
                                KeyOp::Ge => (BinOp::Lt, true),
                                KeyOp::Lt => (BinOp::Gte, true),
                                KeyOp::Le => (BinOp::Gt, true),
                                KeyOp::Near => continue,
                            };
                            let t = s.bin(n, o, op, v, x.clone())?;
                            conds.push(if fail {
                                QCond::BitsEq(t, 0.0f32.to_bits())
                            } else {
                                QCond::NonZero(t)
                            });
                        }
                        QAtom::Sym(x) => {
                            let id = s.syms.intern(x) as f32;
                            conds.push(QCond::BitsEq(v, id.to_bits()));
                        }
                        QAtom::Id(x) => {
                            let t = s.bin(n, o, BinOp::Eq, v, x.clone())?;
                            conds.push(QCond::NonZero(t));
                        }
                        QAtom::Bang => unreachable!("search_args holds no bang"),
                    }
                }
                let mut body = Vec::new();
                if k == 0 {
                    s.push(
                        &mut body,
                        QStmt::Store(CellId::from_untyped(cb), kv.clone()),
                    )?;
                } else {
                    let b = s.let_(&mut body, QE::Load(CellId::from_untyped(cb)))?;
                    let first = vec![QStmt::Store(CellId::from_untyped(cb), kv.clone())];
                    let mut other = Vec::new();
                    s.tx_search_better(n, &c, keys, args, &vals, k, &b, cb, &mut other)?;
                    s.push(
                        &mut body,
                        QStmt::If(QCond::BitsEq(b, (-1.0f32).to_bits()), first, other),
                    )?;
                }
                for cd in conds.into_iter().rev() {
                    body = vec![QStmt::If(cd, body, Vec::new())];
                    s.nstmt += 1;
                }
                for st in body {
                    s.push(o, st)?;
                }
                Ok(())
            })?;
            let mut conds = Vec::new();
            let below = self.bin(n, out, BinOp::Lt, kv.clone(), cnt.clone())?;
            conds.push(QCond::NonZero(below));
            if let Some((lo, hi)) = &range {
                let before = self.bin(n, out, BinOp::Lt, kv.clone(), lo.clone())?;
                let past = self.bin(n, out, BinOp::Gte, kv.clone(), hi.clone())?;
                conds.push(QCond::BitsEq(before, 0.0f32.to_bits()));
                conds.push(QCond::BitsEq(past, 0.0f32.to_bits()));
            }
            for cd in conds.into_iter().rev() {
                slot = vec![QStmt::If(cd, slot, Vec::new())];
                self.nstmt += 1;
            }
            for st in slot {
                self.push(out, st)?;
            }
        }
        let v = self.let_(out, QE::Load(CellId::from_untyped(cb)))?;
        self.emit(node, OutletIdx::new(0), &[QAtom::F(v)], out, depth)
    }

    /// [`Self::text_search_better`] over the cells of a written text: line `k`'s field values `vals` (one per input
    /// atom) against those of the best line `b`, read at its run-time index.
    #[allow(clippy::too_many_arguments)]
    fn tx_search_better(
        &mut self,
        n: &Node,
        c: &TxCells,
        keys: &[SearchKey],
        args: &[QAtom],
        vals: &[QV],
        k: usize,
        b: &QV,
        cb: u32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let mut verdicts: Vec<QV> = Vec::new();
        for (j, a) in args.iter().enumerate() {
            let key = search_key_at(keys, j);
            let QAtom::F(a) = a else {
                continue;
            };
            if key.op == KeyOp::Eq {
                continue;
            }
            let ix = self.tx_at(n, c, b, key.field, out)?;
            let bestv = self.let_(
                out,
                QE::CellAt(CellId::from_untyped(c.at), text_line_cap() as u32 * c.w, ix),
            )?;
            let v = self.text_verdict(n, key.op, vals[j].clone(), bestv, a.clone(), out)?;
            verdicts.push(v);
        }
        // r = v_0 decides unless 0, then v_1 ...: r = v_j + (1 - v_j * v_j) * r from the last key back.
        let mut r = QV::K(0.0);
        for v in verdicts.into_iter().rev() {
            let sq = self.bin(n, out, BinOp::Mul, v.clone(), v.clone())?;
            let w = self.bin(n, out, BinOp::Sub, QV::K(1.0), sq)?;
            let wr = self.bin(n, out, BinOp::Mul, w, r)?;
            r = self.bin(n, out, BinOp::Add, v, wr)?;
        }
        let better = self.bin(n, out, BinOp::Gt, r, QV::K(0.0))?;
        self.text_if(
            better,
            out,
            |s, o| s.push(o, QStmt::Store(CellId::from_untyped(cb), QV::K(k as f32))),
            |_, _| Ok(()),
        )
    }

    /// `text set` / `text insert`'s line number: the creation argument, or the cell its float inlet sets (a
    /// constant below 0 is refused: Pd posts).
    fn tx_line_arg(
        &mut self,
        node: usize,
        n: &Node,
        f1: f32,
        out: &mut Vec<QStmt>,
    ) -> Result<QV, Diag> {
        let fed = self
            .p
            .edges
            .iter()
            .any(|e| e.dst_node == node && e.dst_inlet == InletIdx::new(1));
        if fed {
            let c = self.text_box_cells(node, &[f1]);
            return self.let_(out, QE::Load(CellId::from_untyped(c)));
        }
        // A creation argument is a finite number: `(int) f1 < 0` is `f1 <= -1`.
        if f1 <= -1.0 {
            return Err(cerr(n, PD_TEXT_WRITE_LINE_REFUSAL));
        }
        Ok(QV::K(f1))
    }

    /// The types and values of a writer's list atoms (a symbol as its id).
    fn tx_vals(&mut self, n: &Node, args: &[QAtom]) -> Result<(Vec<bool>, Vec<QV>), Diag> {
        let mut ty = Vec::with_capacity(args.len());
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            let (t, v) = match a {
                QAtom::F(v) => (false, v.clone()),
                QAtom::Sym(s) => (true, QV::K(self.syms.intern(s) as f32)),
                QAtom::Id(v) => (true, v.clone()),
                QAtom::Bang => {
                    return Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))
                }
            };
            ty.push(t);
            vals.push(v);
        }
        Ok((ty, vals))
    }

    /// Line `i`'s shape index (`sh`, when it changes) and its fields `from ..` (`vals`).
    #[allow(clippy::too_many_arguments)]
    fn tx_store_line(
        &mut self,
        n: &Node,
        c: &TxCells,
        i: &QV,
        sh: Option<QV>,
        vals: &[QV],
        from: usize,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        if let Some(v) = sh {
            self.push(
                out,
                QStmt::StoreAt {
                    base: CellId::from_untyped(c.sh),
                    len: text_line_cap() as u32,
                    idx: i.clone(),
                    v,
                },
            )?;
        }
        for (j, v) in vals.iter().enumerate() {
            // Only a probe generation's text can be narrower than a line it writes (its plan is not kept).
            if from + j >= c.w as usize {
                break;
            }
            let idx = self.tx_at(n, c, i, from + j, out)?;
            self.push(
                out,
                QStmt::StoreAt {
                    base: CellId::from_untyped(c.at),
                    len: text_line_cap() as u32 * c.w,
                    idx,
                    v: v.clone(),
                },
            )?;
        }
        Ok(())
    }

    /// A write past [`TEXT_LINE_CAP`] lines: nothing, and the first one of the text posts (docs/DESIGN-compat.md).
    fn tx_overflow(&mut self, c: &TxCells, name: &str, out: &mut Vec<QStmt>) -> Result<(), Diag> {
        let p = self.let_(out, QE::Load(CellId::from_untyped(c.posted)))?;
        let atoms = [
            "text".to_string(),
            format!("{}:", name),
            "line".to_string(),
            "capacity".to_string(),
            text_line_cap().to_string(),
            "full:".to_string(),
            "write".to_string(),
            "dropped".to_string(),
        ]
        .into_iter()
        .map(QAtom::Sym)
        .collect();
        let mut a = Vec::new();
        self.push(
            &mut a,
            QStmt::Print {
                label: "error".to_string(),
                atoms,
            },
        )?;
        self.push(
            &mut a,
            QStmt::Store(CellId::from_untyped(c.posted), QV::K(1.0)),
        )?;
        self.push(
            out,
            QStmt::If(QCond::BitsEq(p, 0.0f32.to_bits()), a, Vec::new()),
        )
    }

    /// A new last line of shape index `k` and values `vals`, or [`Self::tx_overflow`] when the text is full.
    fn tx_append(
        &mut self,
        n: &Node,
        c: &TxCells,
        name: &str,
        k: usize,
        vals: &[QV],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let room = self.bin(
            n,
            out,
            BinOp::Lt,
            cnt.clone(),
            QV::K(text_line_cap() as f32),
        )?;
        self.text_if(
            room,
            out,
            |s, o| {
                s.tx_store_line(n, c, &cnt, Some(QV::K(k as f32)), vals, 0, o)?;
                let c1 = s.bin(n, o, BinOp::Add, cnt.clone(), QV::K(1.0))?;
                s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), c1))
            },
            |s, o| s.tx_overflow(c, name, o),
        )
    }

    /// Copy line `src` (its shape index and `w` atoms) onto line `dst`.
    fn tx_copy_line(
        &mut self,
        c: &TxCells,
        src: u32,
        dst: u32,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let v = self.let_(out, QE::Load(CellId::from_untyped(c.sh + src)))?;
        self.push(out, QStmt::Store(CellId::from_untyped(c.sh + dst), v))?;
        for a in 0..c.w {
            let v = self.let_(out, QE::Load(CellId::from_untyped(c.at + src * c.w + a)))?;
            self.push(
                out,
                QStmt::Store(CellId::from_untyped(c.at + dst * c.w + a), v),
            )?;
        }
        Ok(())
    }

    /// `memmove` of lines `p .. cnt - 1` one line up (`text_insert_list`), unrolled over the capacity.
    fn tx_shift_up(
        &mut self,
        n: &Node,
        c: &TxCells,
        p: &QV,
        cnt: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        for j in (1..text_line_cap() as u32).rev() {
            let g = self.bin(n, out, BinOp::Gt, QV::K(j as f32), p.clone())?;
            if g == QV::K(0.0) {
                continue;
            }
            let h = self.bin(n, out, BinOp::Lte, QV::K(j as f32), cnt.clone())?;
            let m = self.bin(n, out, BinOp::Mul, g, h)?;
            let mut a = Vec::new();
            self.tx_copy_line(c, j - 1, j, &mut a)?;
            self.push(out, QStmt::If(QCond::NonZero(m), a, Vec::new()))?;
        }
        Ok(())
    }

    /// `memmove` of lines `i + 1 .. cnt - 1` one line down (`text_delete_float`), unrolled over the capacity.
    fn tx_shift_down(
        &mut self,
        n: &Node,
        c: &TxCells,
        i: &QV,
        cnt: &QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        for j in 0..text_line_cap() as u32 - 1 {
            let g = self.bin(n, out, BinOp::Gte, QV::K(j as f32), i.clone())?;
            if g == QV::K(0.0) {
                continue;
            }
            let h = self.bin(n, out, BinOp::Lt, QV::K((j + 1) as f32), cnt.clone())?;
            let m = self.bin(n, out, BinOp::Mul, g, h)?;
            let mut a = Vec::new();
            self.tx_copy_line(c, j + 1, j, &mut a)?;
            self.push(out, QStmt::If(QCond::NonZero(m), a, Vec::new()))?;
        }
        Ok(())
    }

    /// `text set` (`text_set_list`, x_text.c:910-983) at line number `lf`, field number `f2` (module doc).
    fn tx_set_q(
        &mut self,
        n: &Node,
        name: &str,
        lf: QV,
        f2: f32,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let args = search_args(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let (ty, vals) = self.tx_vals(n, &args)?;
        let c = self.tx_cells(n, name)?;
        let fieldno = x86_cvtt(f2);
        let valid = self.bin(n, out, BinOp::Gt, lf.clone(), QV::K(-1.0))?;
        self.text_if(
            valid,
            out,
            |s, o| {
                let cnt = s.let_(o, QE::Load(CellId::from_untyped(c.cnt)))?;
                let inl = s.bin(n, o, BinOp::Lt, lf.clone(), cnt)?;
                if fieldno < 0 {
                    // The whole line: replaced (its terminator kept), or a new last line past the end.
                    s.text_if(
                        inl,
                        o,
                        |s, o| s.tx_set_line(n, &c, name, &lf, &ty, &vals, o),
                        |s, o| {
                            let k = s.tx_shape_ix(n, name, (ty.clone(), false))?;
                            s.tx_append(n, &c, name, k, &vals, o)
                        },
                    )
                } else {
                    // Fields from `fieldno` of an existing line (past the end Pd posts: nothing here).
                    s.text_if(
                        inl,
                        o,
                        |s, o| s.tx_set_fields(n, &c, name, &lf, fieldno as usize, &ty, &vals, o),
                        |_, _| Ok(()),
                    )
                }
            },
            // A run-time line number below 0: Pd posts, nothing here.
            |_, _| Ok(()),
        )
    }

    /// `text set`'s whole-line replacement of the existing line `(int) lf`: its new shape keeps the old line's
    /// terminator.
    #[allow(clippy::too_many_arguments)]
    fn tx_set_line(
        &mut self,
        n: &Node,
        c: &TxCells,
        name: &str,
        lf: &QV,
        ty: &[bool],
        vals: &[QV],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let shapes = self.tx_shapes(name);
        if shapes.is_empty() {
            return Ok(());
        }
        let mut map = Vec::with_capacity(shapes.len());
        for (_, comma) in &shapes {
            map.push(self.tx_shape_ix(n, name, (ty.to_vec(), *comma))? as f32);
        }
        let i = self.tx_line_ix(lf, out)?;
        let sv = if map.iter().all(|x| *x == map[0]) {
            QV::K(map[0])
        } else {
            let old = self.let_(
                out,
                QE::CellAt(
                    CellId::from_untyped(c.sh),
                    text_line_cap() as u32,
                    i.clone(),
                ),
            )?;
            let what = format!(
                "wset{}",
                ty.iter()
                    .map(|t| if *t { 's' } else { 'f' })
                    .collect::<String>()
            );
            self.tx_per_shape(name, &what, map, &old, out)?
        };
        self.tx_store_line(n, c, &i, Some(sv), vals, 0, out)
    }

    /// `text set`'s field write from field `fieldno` of the existing line `(int) lf`: a dispatch on its shape (a
    /// field past the line's end Pd posts: nothing here; the atoms past the line's end are dropped, as in Pd).
    #[allow(clippy::too_many_arguments)]
    fn tx_set_fields(
        &mut self,
        n: &Node,
        c: &TxCells,
        name: &str,
        lf: &QV,
        fieldno: usize,
        ty: &[bool],
        vals: &[QV],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let shapes = self.tx_shapes(name);
        if shapes.is_empty() {
            return Ok(());
        }
        let i = self.tx_line_ix(lf, out)?;
        let old = self.let_(
            out,
            QE::CellAt(
                CellId::from_untyped(c.sh),
                text_line_cap() as u32,
                i.clone(),
            ),
        )?;
        self.tx_dispatch(n, &old, shapes.len(), out, |s, q, o| {
            let (oty, comma) = &shapes[q];
            if fieldno >= oty.len() {
                return Ok(());
            }
            let m = ty.len().min(oty.len() - fieldno);
            let mut nty = oty.clone();
            nty[fieldno..fieldno + m].copy_from_slice(&ty[..m]);
            let k = s.tx_shape_ix(n, name, (nty, *comma))?;
            let sh = (k != q).then_some(QV::K(k as f32));
            s.tx_store_line(n, c, &i, sh, &vals[..m], fieldno, o)
        })
    }

    /// `text insert` (`text_insert_list`, x_text.c:1022-1052) at line number `lf`: a new line before line `(int)
    /// lf`, or after the last one past the end.
    fn tx_insert_q(
        &mut self,
        n: &Node,
        name: &str,
        lf: QV,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let args = search_args(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let (ty, vals) = self.tx_vals(n, &args)?;
        let c = self.tx_cells(n, name)?;
        let k = self.tx_shape_ix(n, name, (ty, false))?;
        let valid = self.bin(n, out, BinOp::Gt, lf.clone(), QV::K(-1.0))?;
        self.text_if(
            valid,
            out,
            |s, o| {
                let cnt = s.let_(o, QE::Load(CellId::from_untyped(c.cnt)))?;
                let room = s.bin(n, o, BinOp::Lt, cnt.clone(), QV::K(text_line_cap() as f32))?;
                s.text_if(
                    room,
                    o,
                    |s, o| {
                        // At or past the end (a constant at or past the capacity always is): the new last line.
                        let past = matches!(lf, QV::K(x) if x >= text_line_cap() as f32);
                        let p = if past {
                            cnt.clone()
                        } else {
                            let inl = s.bin(n, o, BinOp::Lt, lf.clone(), cnt.clone())?;
                            let ix = s.let_(o, QE::PdIdx(text_line_cap() as u32, lf.clone()))?;
                            let a = s.bin(n, o, BinOp::Mul, inl.clone(), ix)?;
                            let ni = s.bin(n, o, BinOp::Sub, QV::K(1.0), inl)?;
                            let b = s.bin(n, o, BinOp::Mul, ni, cnt.clone())?;
                            let p = s.bin(n, o, BinOp::Add, a, b)?;
                            s.tx_shift_up(n, &c, &p, &cnt, o)?;
                            p
                        };
                        s.tx_store_line(n, &c, &p, Some(QV::K(k as f32)), &vals, 0, o)?;
                        let c1 = s.bin(n, o, BinOp::Add, cnt.clone(), QV::K(1.0))?;
                        s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), c1))
                    },
                    |s, o| s.tx_overflow(&c, name, o),
                )
            },
            // A run-time line number below 0: Pd posts, nothing here.
            |_, _| Ok(()),
        )
    }

    /// `text delete` (`text_delete_float`, x_text.c:1077-1102): below 0 every line, else line `(int) f` (past the
    /// end Pd posts: nothing here).
    fn tx_delete_q(
        &mut self,
        n: &Node,
        name: &str,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let f = text_float(msg)
            .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let c = self.tx_cells(n, name)?;
        let valid = self.bin(n, out, BinOp::Gt, f.clone(), QV::K(-1.0))?;
        self.text_if(
            valid,
            out,
            |s, o| {
                let cnt = s.let_(o, QE::Load(CellId::from_untyped(c.cnt)))?;
                let inl = s.bin(n, o, BinOp::Lt, f.clone(), cnt.clone())?;
                s.text_if(
                    inl,
                    o,
                    |s, o| {
                        let i = s.tx_line_ix(&f, o)?;
                        s.tx_shift_down(n, &c, &i, &cnt, o)?;
                        let c1 = s.bin(n, o, BinOp::Sub, cnt.clone(), QV::K(1.0))?;
                        s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), c1))
                    },
                    |_, _| Ok(()),
                )
            },
            |s, o| s.push(o, QStmt::Store(CellId::from_untyped(c.cnt), QV::K(0.0))),
        )
    }

    /// `text define`'s `clear` (`binbuf_clear`), `set` (cleared, then the restored lines) and `addline` (the restored
    /// lines appended) on a written text; `text fromlist`'s list is a `set`. `why` is the refusal of atoms
    /// [`restored_lines`] does not hold.
    fn tx_define_write(
        &mut self,
        n: &Node,
        name: &str,
        sel: &str,
        args: &[QAtom],
        why: Diag,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let c = self.tx_cells(n, name)?;
        if sel == "clear" {
            return self.push(out, QStmt::Store(CellId::from_untyped(c.cnt), QV::K(0.0)));
        }
        let lines = restored_lines(args).ok_or(why)?;
        if sel == "set" {
            self.push(out, QStmt::Store(CellId::from_untyped(c.cnt), QV::K(0.0)))?;
        }
        for (atoms, comma) in lines {
            let (ty, vals) = self.tx_vals(n, &atoms)?;
            let k = self.tx_shape_ix(n, name, (ty, comma))?;
            self.tx_append(n, &c, name, k, &vals, out)?;
        }
        Ok(())
    }
}

/// A sequence over a written text with no onset (`0x7fffffff` in Pd): beyond every binbuf, and exact in f32.
const SEQ_NO_ONSET: f32 = 1_073_741_824.0;

/// What one `text sequence` over a written text generates code for.
struct SeqCtx<'b> {
    node: usize,
    cfg: &'b SeqCfg,
    c: TxCells,
    /// The sequence's cells: the onset (`x_onset`, an atom index into the binbuf with its terminators counted),
    /// whether a `bang`'s loop goes on, `x_eaten`, and `x_lastto` as its symbol id plus one (0: none).
    sc: u32,
    shapes: &'b [TxShape],
    /// The `-g` target names (the patch's `receive` names).
    names: &'b [String],
    /// The run-time binbuf length, terminators included.
    total: QV,
    /// A `bang` / list (its loop runs steps until a wait or the end) rather than a `step`.
    bang: bool,
}

/// The run-time line layout of a written text: its line count, and each line's first atom's index in the binbuf
/// (`cum[l]`; `cum[TEXT_LINE_CAP]` is the length), every line holding its atoms and one terminator.
struct SeqLayout {
    cnt: QV,
    sv: Vec<QV>,
    len: Vec<QV>,
    cum: Vec<QV>,
}

impl<'a> QSim<'a> {
    /// The line layout of written text `name` as it is when the message arrives ([`SeqLayout`]).
    fn tx_seq_layout(
        &mut self,
        n: &Node,
        name: &str,
        c: &TxCells,
        shapes: &[TxShape],
        out: &mut Vec<QStmt>,
    ) -> Result<SeqLayout, Diag> {
        let cnt = self.let_(out, QE::Load(CellId::from_untyped(c.cnt)))?;
        let lens: Vec<f32> = shapes.iter().map(|s| s.0.len() as f32).collect();
        let (mut sv, mut len, mut cum) = (Vec::new(), Vec::new(), vec![QV::K(0.0)]);
        for l in 0..text_line_cap() {
            let s = self.let_(out, QE::Load(CellId::from_untyped(c.sh + l as u32)))?;
            let ln = if shapes.is_empty() {
                QV::K(0.0)
            } else {
                self.tx_per_shape(name, "wlen", lens.clone(), &s, out)?
            };
            let used = self.bin(n, out, BinOp::Lt, QV::K(l as f32), cnt.clone())?;
            let w = self.bin(n, out, BinOp::Add, ln.clone(), QV::K(1.0))?;
            let w = self.bin(n, out, BinOp::Mul, w, used)?;
            let next = self.bin(n, out, BinOp::Add, cum[l].clone(), w)?;
            sv.push(s);
            len.push(ln);
            cum.push(next);
        }
        Ok(SeqLayout { cnt, sv, len, cum })
    }

    /// The `-g` target names of a sequence over a written text: every `receive` name of the patch (a line written
    /// at run time can name any), refused when there is none.
    fn tx_seq_names(&self, n: &Node, cfg: &SeqCfg) -> Result<Vec<String>, Diag> {
        if !cfg.global {
            return Ok(Vec::new());
        }
        let mut names: Vec<String> = self
            .bus
            .keys()
            .filter(|k| self.text_seq_receivers(n, k).is_ok())
            .cloned()
            .collect();
        names.sort();
        if names.is_empty() {
            return Err(cerr(n, PD_TEXT_SEQ_TARGET_REFUSAL));
        }
        Ok(names)
    }

    /// `text sequence` over a written text (module doc, "Written texts"): the onset is an atom index in a cell,
    /// and the line it falls in is found at run time from the line layout ([`SeqLayout`]).
    #[allow(clippy::too_many_arguments)]
    fn tx_seq_q(
        &mut self,
        node: usize,
        n: &'a Node,
        name: &str,
        cfg: &SeqCfg,
        msg: &[QAtom],
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sel = match msg {
            [QAtom::Sym(s), ..] => s.as_str(),
            _ => "list",
        };
        match (sel, msg.len()) {
            ("auto", _) => return Err(cerr(n, PD_TEXT_SEQ_AUTO_REFUSAL)),
            ("tempo", _) => return Err(cerr(n, PD_TEXT_SEQ_TEMPO_REFUSAL)),
            ("args", _) => return Ok(()),
            _ => {}
        }
        let c = self.tx_cells(n, name)?;
        let shapes = self.tx_shapes(name);
        if cfg.global
            && shapes
                .iter()
                .any(|s| s.1 || s.0.windows(2).any(|w| w[0] && w[1]))
        {
            return Err(cerr(n, PD_TEXT_SEQ_WRITTEN_G_REFUSAL));
        }
        let names = self.tx_seq_names(n, cfg)?;
        self.text_seq_check_names(node, n, cfg, &names)?;
        let sc = self.text_box_cells(node, &[SEQ_NO_ONSET, 0.0, 0.0, 0.0]);
        match (sel, msg.len()) {
            ("stop", 1) => self.push(out, QStmt::Store(CellId::from_untyped(sc + 1), QV::K(0.0))),
            ("line", 1 | 2) => {
                let f = match msg.get(1) {
                    None => QV::K(0.0),
                    Some(QAtom::F(v)) => v.clone(),
                    Some(_) => return Err(cerr(n, PD_TEXT_SEQ_LINE_REFUSAL)),
                };
                if let QV::K(x) = f {
                    line_of(x, text_line_cap())
                        .ok_or_else(|| cerr::<Diag>(n, PD_TEXT_SEQ_LINE_REFUSAL))?;
                }
                let lay = self.tx_seq_layout(n, name, &c, &shapes, out)?;
                let ok = self.tx_line_ok(n, &f, &lay.cnt, out)?;
                self.text_if(
                    ok,
                    out,
                    |s, o| match s.tx_line_ix(&f, o)? {
                        QV::K(k) => s.push(
                            o,
                            QStmt::Store(CellId::from_untyped(sc), lay.cum[k as usize].clone()),
                        ),
                        i => {
                            for (k, at) in lay.cum.iter().take(text_line_cap()).enumerate() {
                                let a = vec![QStmt::Store(CellId::from_untyped(sc), at.clone())];
                                s.push(
                                    o,
                                    QStmt::If(
                                        QCond::BitsEq(i.clone(), (k as f32).to_bits()),
                                        a,
                                        vec![],
                                    ),
                                )?;
                            }
                            Ok(())
                        }
                    },
                    |s, o| {
                        s.push(
                            o,
                            QStmt::Store(CellId::from_untyped(sc), QV::K(SEQ_NO_ONSET)),
                        )
                    },
                )?;
                self.push(out, QStmt::Store(CellId::from_untyped(sc + 2), QV::K(0.0)))?;
                self.push(out, QStmt::Store(CellId::from_untyped(sc + 3), QV::K(0.0)))
            }
            ("step" | "list" | "bang" | "float" | "symbol", _) => {
                let lay = self.tx_seq_layout(n, name, &c, &shapes, out)?;
                let ctx = SeqCtx {
                    node,
                    cfg,
                    c,
                    sc,
                    shapes: &shapes,
                    names: &names,
                    total: lay.cum[text_line_cap()].clone(),
                    bang: sel != "step",
                };
                self.tx_seq_run(n, &ctx, &lay, out, depth)
            }
            _ => Err(cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod)),
        }
    }

    /// A `bang` / list or a `step`: one pass over the lines in order (every step moves the onset on, a `bang`'s
    /// loop being the pass), each line's block running when the onset falls in it, then the end.
    fn tx_seq_run(
        &mut self,
        n: &Node,
        ctx: &SeqCtx,
        lay: &SeqLayout,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let sc = ctx.sc;
        self.push(out, QStmt::Store(CellId::from_untyped(sc + 1), QV::K(1.0)))?;
        for l in 0..text_line_cap() {
            let live = self.let_(out, QE::Load(CellId::from_untyped(sc + 1)))?;
            let f = self.let_(out, QE::Load(CellId::from_untyped(sc)))?;
            let used = self.bin(n, out, BinOp::Lt, QV::K(l as f32), lay.cnt.clone())?;
            let after = self.bin(n, out, BinOp::Gte, f.clone(), lay.cum[l].clone())?;
            let end = self.bin(n, out, BinOp::Add, lay.cum[l].clone(), lay.len[l].clone())?;
            let before = self.bin(n, out, BinOp::Lte, f.clone(), end)?;
            let act = self.bin(n, out, BinOp::Mul, used, live)?;
            let act = self.bin(n, out, BinOp::Mul, act, after)?;
            let act = self.bin(n, out, BinOp::Mul, act, before)?;
            let mut body = Vec::new();
            let j = self.bin(n, &mut body, BinOp::Sub, f, lay.cum[l].clone())?;
            self.tx_dispatch(n, &lay.sv[l], ctx.shapes.len(), &mut body, |s, q, o| {
                let len = ctx.shapes[q].0.len();
                s.tx_dispatch(n, &j, len + 1, o, |s, jj, o| {
                    s.tx_seq_step(n, ctx, (l, q, jj), &lay.cum[l], o, depth)
                })
            })?;
            self.push(out, QStmt::If(QCond::NonZero(act), body, Vec::new()))?;
        }
        // The end: `text_sequence_doit` with the onset at or past the binbuf's end.
        let live = self.let_(out, QE::Load(CellId::from_untyped(sc + 1)))?;
        let f = self.let_(out, QE::Load(CellId::from_untyped(sc)))?;
        let past = self.bin(n, out, BinOp::Gte, f, ctx.total.clone())?;
        let act = self.bin(n, out, BinOp::Mul, live, past)?;
        let mut body = Vec::new();
        self.push(
            &mut body,
            QStmt::Store(CellId::from_untyped(sc), QV::K(SEQ_NO_ONSET)),
        )?;
        self.push(
            &mut body,
            QStmt::Store(CellId::from_untyped(sc + 1), QV::K(0.0)),
        )?;
        let (_, _, end_out) = ctx.cfg.outlets();
        self.emit(ctx.node, end_out, &[QAtom::Bang], &mut body, depth)?;
        self.push(out, QStmt::If(QCond::NonZero(act), body, Vec::new()))
    }

    /// The atom `k` of line `l` as a message atom (`sym`: a symbol's id).
    fn tx_seq_atom(
        &mut self,
        c: &TxCells,
        (l, k): (usize, usize),
        sym: bool,
        out: &mut Vec<QStmt>,
    ) -> Result<QAtom, Diag> {
        let ix = QV::K((l * c.w as usize + k) as f32);
        let v = self.let_(
            out,
            QE::CellAt(CellId::from_untyped(c.at), text_line_cap() as u32 * c.w, ix),
        )?;
        Ok(if sym { QAtom::Id(v) } else { QAtom::F(v) })
    }

    /// The onset after a step that ends at binbuf index `next`: the end when that is past the binbuf.
    fn tx_seq_next(
        &mut self,
        n: &Node,
        ctx: &SeqCtx,
        next: QV,
        out: &mut Vec<QStmt>,
    ) -> Result<(), Diag> {
        let past = self.bin(n, out, BinOp::Gte, next.clone(), ctx.total.clone())?;
        let sc = ctx.sc;
        self.text_if(
            past,
            out,
            |s, o| {
                s.push(
                    o,
                    QStmt::Store(CellId::from_untyped(sc), QV::K(SEQ_NO_ONSET)),
                )
            },
            |s, o| s.push(o, QStmt::Store(CellId::from_untyped(sc), next)),
        )
    }

    /// One `text_sequence_doit` step (x_text.c:1586-1735) with the onset at field `jj` of line `l`, whose shape is
    /// `q` and whose first atom is at binbuf index `cum`: what it sends is fixed by the shape and `jj`, a wait by
    /// the cells `x_eaten` and `x_lastto`.
    fn tx_seq_step(
        &mut self,
        n: &Node,
        ctx: &SeqCtx,
        (l, q, jj): (usize, usize, usize),
        cum: &QV,
        out: &mut Vec<QStmt>,
        depth: usize,
    ) -> Result<(), Diag> {
        let (ty, comma) = (&ctx.shapes[q].0, ctx.shapes[q].1);
        let (len, sc, c, cfg) = (ty.len(), ctx.sc, ctx.c, ctx.cfg);
        let (main, wait_out, _) = cfg.outlets();
        let line_end = self.bin(n, out, BinOp::Add, cum.clone(), QV::K((len + 1) as f32))?;
        // The wait test: no `x_lastto`, and a leading float (`-w n`, not eaten) or the wait symbol.
        let mut wait: Option<QV> = None;
        match ty.get(jj) {
            Some(false) if cfg.wait_n > 0 => {
                let has = self.let_(out, QE::Load(CellId::from_untyped(sc + 3)))?;
                let eaten = self.let_(out, QE::Load(CellId::from_untyped(sc + 2)))?;
                let none = self.bin(n, out, BinOp::Eq, has, QV::K(0.0))?;
                let fresh = self.bin(n, out, BinOp::Sub, QV::K(1.0), eaten)?;
                wait = Some(self.bin(n, out, BinOp::Mul, none, fresh)?);
            }
            Some(true) if cfg.wait_sym.is_some() => {
                let ws = cfg.wait_sym.as_deref().unwrap_or_default();
                let id = self.syms.intern(ws) as f32;
                let has = self.let_(out, QE::Load(CellId::from_untyped(sc + 3)))?;
                let none = self.bin(n, out, BinOp::Eq, has, QV::K(0.0))?;
                let a = self.tx_seq_atom(&c, (l, jj), true, out)?;
                let QAtom::Id(v) = a else { unreachable!() };
                let same = self.bin(n, out, BinOp::Eq, v, QV::K(id))?;
                wait = Some(self.bin(n, out, BinOp::Mul, none, same)?);
            }
            _ => {}
        }
        let msg_path = |s: &mut Self, o: &mut Vec<QStmt>| -> Result<(), Diag> {
            s.tx_seq_next(n, ctx, line_end.clone(), o)?;
            s.push(o, QStmt::Store(CellId::from_untyped(sc + 2), QV::K(0.0)))?;
            if !ctx.bang {
                s.push(o, QStmt::Store(CellId::from_untyped(sc + 1), QV::K(0.0)))?;
            }
            let mut atoms = Vec::new();
            for (k, sym) in ty.iter().enumerate().skip(jj) {
                atoms.push(s.tx_seq_atom(&c, (l, k), *sym, o)?);
            }
            let Some(m) = main else {
                // `-g`: the first atom names the receivers (a number is Pd's `bug`: nothing is sent).
                let Some(QAtom::Id(target)) = atoms.first().cloned() else {
                    return Ok(());
                };
                let msg = list_msg(atoms[1..].to_vec());
                for nm in ctx.names {
                    let id = s.syms.intern(nm) as f32;
                    let mut a = Vec::new();
                    for r in s.text_seq_receivers(n, nm)? {
                        s.emit(r, OutletIdx::new(0), &msg, &mut a, depth)?;
                    }
                    let cond = QCond::BitsEq(target.clone(), id.to_bits());
                    s.push(o, QStmt::If(cond, a, Vec::new()))?;
                }
                return Ok(());
            };
            let has = s.let_(o, QE::Load(CellId::from_untyped(sc + 3)))?;
            let first = match (ty.get(jj), atoms.first()) {
                (Some(true), Some(QAtom::Id(v))) => Some(v.clone()),
                _ => None,
            };
            s.text_if(
                has.clone(),
                o,
                |s, o| {
                    let id = s.bin(n, o, BinOp::Sub, has.clone(), QV::K(1.0))?;
                    let mut with = vec![QAtom::Id(id)];
                    with.extend(atoms.iter().cloned());
                    if !comma {
                        s.push(o, QStmt::Store(CellId::from_untyped(sc + 3), QV::K(0.0)))?;
                    }
                    s.emit(ctx.node, m, &list_msg(with), o, depth)
                },
                |s, o| {
                    if let (true, Some(v)) = (comma, first) {
                        let id = s.bin(n, o, BinOp::Add, v, QV::K(1.0))?;
                        s.push(o, QStmt::Store(CellId::from_untyped(sc + 3), id))?;
                    }
                    s.emit(ctx.node, m, &list_msg(atoms.clone()), o, depth)
                },
            )
        };
        let Some(wc) = wait else {
            return msg_path(self, out);
        };
        let w =
            wait_out.ok_or_else(|| cerr::<Diag>(n, PD_TEXT_MSG_REFUSAL).code(Code::NoMethod))?;
        let float_wait = !ty[jj];
        self.text_if(
            wc,
            out,
            |s, o| {
                // A wait: the numbers (up to `-w n` of them), or the rest of the line after the wait symbol.
                let (from, to) = if float_wait {
                    let mut k = jj;
                    while k < len && !ty[k] && k < jj + cfg.wait_n {
                        k += 1;
                    }
                    (jj, k)
                } else {
                    (jj + 1, len)
                };
                if float_wait {
                    let next = s.bin(n, o, BinOp::Add, cum.clone(), QV::K(to as f32))?;
                    s.push(o, QStmt::Store(CellId::from_untyped(sc), next))?;
                } else {
                    s.tx_seq_next(n, ctx, line_end.clone(), o)?;
                }
                s.push(o, QStmt::Store(CellId::from_untyped(sc + 1), QV::K(0.0)))?;
                s.push(o, QStmt::Store(CellId::from_untyped(sc + 2), QV::K(1.0)))?;
                s.push(o, QStmt::Store(CellId::from_untyped(sc + 3), QV::K(0.0)))?;
                let mut atoms = Vec::new();
                for (k, sym) in ty.iter().enumerate().take(to).skip(from) {
                    atoms.push(s.tx_seq_atom(&c, (l, k), *sym, o)?);
                }
                s.emit(ctx.node, w, &list_msg(atoms), o, depth)
            },
            msg_path,
        )
    }
}
