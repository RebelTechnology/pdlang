//! libpd / pdlang mode: the IEM GUIs' own methods sent from a message box, lowered as Pd's methods do or refused by
//! name.
//!
//! [`super::desugar_gui`] lowers an IEM GUI as its value (a `float` body for `hsl` `vsl` `nbx` `hradio` `vradio`,
//! Pd's toggle for `tgl`, a bang for `bng`, the graph of [`super::dial`] for `hdl` / `vdl`), which takes floats and
//! bangs only. A message box wired straight into the GUI's inlet whose message's selector is one of the class's
//! methods below is read here; the edge from the box then goes to a new `[route <the selectors>]` whose last
//! (reject) outlet feeds the body, so every other message reaches the body as before. Per selector (Pd 0.56-5 at
//! f009fd8d, every class at compatibility level >= 46, where a slider, `nbx` and radio send the float they hold
//! unclipped):
//! * no effect on what the box sends, so its outlet stays unconnected: a slider's `range`, `log`, `lin`, `steady`
//!   (`src/g_slider.c` `slider_range` / `slider_log` / `slider_lin` re-set `x_val`, the drawn position, from
//!   `x_fval` and return before any change, `slider_set` :515-517; `slider_bang` :362-372 sends `x_fval`), an
//!   `nbx`'s `lin` and `log_height` (`src/g_numbox.c`: only `x_lin0_log1` / `x_k`, the drag step), an `hradio` /
//!   `vradio`'s `number` (`src/g_radio.c` `radio_number`: `x_on`, the drawn cell; `radio_bang` sends `x_fval`), a
//!   `bng`'s `flashtime` (the drawing), and `init` (`x_loadinit`, read only when the box is sent `loadbang`) unless
//!   it may change the flag while the patch loads ([`at_load`]) or the patch also sends the box `loadbang`.
//! * the editor methods, likewise no effect on what the box sends and no console post on a headless Pd (every body
//!   only sets drawing state and redraws when the canvas is visible): `color`, `delta`, `pos`, `size`, `label_pos`,
//!   `label_font` (`A_GIMME`, any arguments) and `label` (`A_DEFSYM`: none or a name; a number is Pd's "Bad
//!   arguments" error) on every class here, `orientation` (`A_FLOAT`) on a slider and a radio (`hdl` / `vdl` make
//!   a radio). The shared bodies are `src/g_all_guis.c` `iemgui_label` :534, `iemgui_label_pos` :541,
//!   `iemgui_label_font` :549, `iemgui_size` :593, `iemgui_delta` :603, `iemgui_pos` :611, `iemgui_color` :619; the
//!   per-class ones that do more: `src/g_slider.c` `slider_size` (re-clips the drawn range `x_val` / drag step `x_k`,
//!   then `slider_set(x, x_fval)`, which returns at once for the value it holds), `slider_orientation` (swaps width
//!   and height), `src/g_numbox.c` `my_numbox_size` / `my_numbox_label_font` (the digit width), `src/g_radio.c`
//!   `radio_orientation`, `src/g_toggle.c` / `src/g_bang.c` `*_size` (the square's side). Registered at
//!   `src/g_slider.c` :785-814, `src/g_toggle.c` :391-399, `src/g_bang.c` :437-456, `src/g_numbox.c` :775-794,
//!   `src/g_radio.c` :702-725.
//! * `set f` (a slider, `nbx`, radio): the value, no output: the body `float`'s right inlet. A `tgl`'s `set` and
//!   `nonzero` (`src/g_toggle.c` `toggle_set` / `toggle_nonzero`) change Pd's toggle's `x_on` / `x_nonzero`: the
//!   `tgl` becomes the graph of [`tgl_graph`] with those cells.
//! * `loadbang` (no argument: `LB_LOAD`): with the init flag set the box sends what it holds (`slider_loadbang`,
//!   `my_numbox_loadbang`, `radio_loadbang`, `bng_loadbang`): a bang into the body; without it nothing.
//! * a `tgl`'s `click` (five numbers, `A_FLOAT` each): `toggle_click` is `toggle_bang` (`src/g_toggle.c` :233), so
//!   the part becomes a bang (through a new `[t b]` when the box also feeds another box). A `bng`'s `click` and
//!   every other message into a `bng` are a bang already (`src/g_bang.c` :264-290): nothing is read here.
//! * an `nbx`'s `motion dx dy [up]` in linear mode for good (the record's and no `log` message), from a message box
//!   of numbers that feeds only the box (`src/g_numbox.c` `my_numbox_motion` :435-450): a non-zero `up` returns at
//!   once (the part goes); else the part is cut to `motion dy`, and the value the body holds minus `dy`, clipped
//!   to the range (`[max lo]` -> `[min hi]`, `my_numbox_clip`'s order), goes into the body, which sends it. Pd
//!   subtracts in double and stores a float: the float subtraction rounds the same exact difference once.
//! * an `nbx`'s `range min max` (two numbers) in linear mode for good (`my_numbox_range` :547,
//!   `my_numbox_check_minmax` :329): the range `motion` clips to, and the held value clipped to it and set, no
//!   output. An `nbx`'s `log` (`my_numbox_log` :588) with no `range` message: the record's range adjusted as log
//!   mode adjusts it, the held value clipped to it and set, no output. Both read the held value from a new `[f]`
//!   mirror that takes every value the body sends or is set to.
//! * `send NAME` / `receive NAME` (`src/g_all_guis.c` `iemgui_send` / `iemgui_receive`, `empty` = none): each name
//!   the box may send to (the record's and each `send` message's) gets a new `[spigot]` on the body's outlet into a
//!   `[send NAME]`, open only for the record's name, and each `send` message closes every spigot but its name's (a
//!   new `[route NAME ...]` on the route's outlet, `[0(` / `[1(` boxes into the spigots); a receive name likewise
//!   gets a `[receive NAME]` through a spigot into the route.
//! * a message Pd rejects ([`pd_post`], read against the class's whole method table, not only the methods above,
//!   for every class here but `bng`; the old dials are radios): a selector with no method posts `<class>: no method
//!   for '<sel>'` (`pd_defaultanything`, `src/m_class.c` :298-301), arguments the method's types refuse (a missing
//!   or symbol `A_FLOAT`, a symbol `A_DEFFLOAT`, a number `A_DEFSYM`, any `A_CANT`) post `bad arguments for message
//!   '<sel>' to object '<class>'` (`pd_typedmess` :1160-1162), `<class>` being the class Pd made (`hsl` for `vsl`,
//!   `hradio` for `vradio`, `hdl`, `vdl`); the box is not changed. Read only from a message box that feeds nothing
//!   but the GUI: a box whose parts are all rejected sends the posts' words into a new `[print error]` (Pd's error
//!   posts reach libpd's print hook as `error: ...` lines) and does not feed the body; in a box with other parts
//!   each rejected one becomes a marker message ([`POST_SEL`], one per post text) that the route sends to a new
//!   message box of the post's words, into the print, so each post keeps its place among the box's messages. A
//!   part decided by a token pdlang cannot read for sure (a `$` argument, `inf`) is not read here.
//! * the fixed slots `symbol`, `float` and `list` ([`pd_slot`], every class here but `bng`), read from a message box
//!   that feeds nothing but the GUI (a box that also feeds another box keeps them as they were): `symbol ...` and
//!   `list <symbol> ...` post `<class>: no method for 'symbol'` (an `nbx` drops them), `float <symbol>` posts the
//!   message box's own refusal, `bad arguments for message 'float' to object 'messresponder'`, each as a rejected
//!   message above; a bare `float` becomes `0`, `float <f> ...` and `list <f> ...` the float `f`, a bare `list` a
//!   `bang`, so the body sees only floats and bangs. `bang` and `pointer` parts are not read (`bang ...` is a bang
//!   already; a message box cannot hold a pointer), nor a `list <f>` into an `nbx` whose float method may not send.
//!   A `float <symbol>` into any other box keeps its old result.
//!
//! Refused by name ([`IEMMETH_REFUSED`], raised by the class check, `classes::check_node_class`), with what Pd does:
//! a slider's and an `nbx`'s `click` (after a slider sets and sends its value, both call `glist_grab`, which reads the
//! canvas's editor: a patch with no window has none and libpd crashes), a radio's `click` (the cell is where the click
//! is relative to the box's canvas position, which the lowered patch lacks), a slider's `motion` (it moves the held
//! pixel position `x_pos`), an `nbx`'s `motion` in log mode (a double-precision power of the step), with an argument
//! that is not a number, from a message box that also feeds another box, or on a box whose send name may equal its
//! receive name (`motion` sends where the float method does not), an `nbx`'s `range` in log mode or with a `log`
//! message, or with other than two numbers, a dial's `number` (the cells its
//! floats are clipped to), an `hradio` / `vradio`'s `single_change` / `double_change` (Pd posts an error), `init` at
//! load that may change the flag, `loadbang` when an `init` message may change the flag or on a `tgl` with its init
//! flag set, a `tgl`'s `set` with its init flag set, and a `send` / `receive` name that another box receives or that
//! equals a send / receive name of the same box (`iemgui_verify_snd_ne_rcv`: the box then stops sending what it is
//! sent).
//!
//! Left as it was (the earlier refusal): a GUI `-fhost-gui` lists, one whose body [`super::desugar_gui`] did not lower,
//! a message box with a `;` part or a `$` in a method's name argument, a method message pdlang does not lower
//! although Pd's argument check takes it (a `set` with two numbers, a `dialog`, ...), a part Pd rejects from a
//! message box that also feeds another box, and a method or a rejected message sent through the GUI's receive name
//! or from anything but a message box wired to it (a symbol that reaches the body at run time).

use super::{is_recv_obj, Arg, Edge, HashSet, Node, NodeKind, Patch, GUI_GEN_TAG};
use pdlang_front::compat::ClassModel;
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::pd_float_text;

/// The class of the node a refused method becomes; its args are the GUI's class and node, its body the reason.
pub(crate) const IEMMETH_REFUSED: &str = "__iemgui_method";

/// The IEM GUI classes whose methods this pass reads.
const CLASSES: &[&str] = &[
    "hsl", "vsl", "tgl", "hradio", "vradio", "hdl", "vdl", "nbx", "bng",
];

/// What a method does to the lowered box.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Meth {
    Nop,
    Set,
    Nonzero,
    Loadbang,
    Init,
    Send,
    Receive,
    /// A `tgl`'s `click`: `toggle_click` is `toggle_bang`.
    Click,
    /// An `nbx`'s `motion dx dy [up]` in linear mode: the value minus `dy`, clipped to the range, sent.
    Motion,
    /// An `nbx`'s `range min max` in linear mode: the new range, the value clipped to it, nothing sent.
    Range,
    /// An `nbx`'s `log`: log mode, the range adjusted for it, the value clipped to it, nothing sent.
    NbxLog,
    /// A message Pd rejects: its post, printed as `error` (the part's args hold the post's text, its selector the
    /// marker [`POST_SEL`] the box sends in its place).
    Post,
    Refuse(&'static str),
}

const GRAB: &str =
    "Pd grabs the mouse through the canvas's editor, which a patch with no window lacks \
                    (`glist_grab`, `src/g_graph.c`): libpd crashes";
const RADIO_CLICK: &str =
    "it picks the cell from where the click is relative to the box's position on the \
                           canvas, which the lowered patch does not hold";
const SLIDER_MOTION: &str =
    "it moves the slider's held pixel position `x_pos`, which the lowered box does not hold";
const NBX_LOG_MOTION: &str =
    "in log mode it scales the value by a double-precision power of the box's step";
const NBX_MOTION_ARGS: &str =
    "with an argument that is not a number, or from a message box that also feeds another box";
const NBX_RANGE_MODE: &str =
    "on a box in log mode, or with a `log` message, the minimum it sets depends on \
                              the box's mode, `my_numbox_check_minmax`";
const NBX_RANGE_ARGS: &str = "with other than two numbers";
const NBX_IN2OUT: &str =
    "on a box whose send name may equal its receive name, it sends what Pd's float \
                          method does not (`x_put_in2out`)";
const DIAL_NUMBER: &str = "it changes the number of cells the dial's floats are clipped to";
const RADIO_CHANGE: &str =
    "vanilla Pd posts \"radio: no method for '...'\" for a radio that is not an old dial";

/// The argument shape Pd's method takes (`class_addmethod`'s types): `A_FLOAT` (exactly one number taken; more are
/// ignored by Pd, one is required), `A_DEFSYM` (a name, read only when it is the only argument: `Sym`; or none or a
/// symbol, more ignored: `DefSym`), `A_DEFFLOAT` / none, `A_GIMME`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Float,
    Sym,
    DefSym,
    NoArg,
    Any,
    /// `n` x `A_FLOAT` (more arguments are ignored), then perhaps an `A_DEFFLOAT`.
    Floats(usize),
}

fn method(class: &str, sel: &str) -> Option<(Meth, Shape)> {
    let slider = matches!(class, "hsl" | "vsl");
    let radio = matches!(class, "hradio" | "vradio");
    let dial = matches!(class, "hdl" | "vdl");
    let nbx = class == "nbx";
    Some(match sel {
        "loadbang" => (Meth::Loadbang, Shape::NoArg),
        "init" => (Meth::Init, Shape::Float),
        "send" => (Meth::Send, Shape::Sym),
        "receive" => (Meth::Receive, Shape::Sym),
        "range" if slider => (Meth::Nop, Shape::Any),
        "log" | "lin" if slider => (Meth::Nop, Shape::Any),
        "steady" if slider => (Meth::Nop, Shape::Float),
        "lin" if nbx => (Meth::Nop, Shape::Any),
        "log_height" if nbx => (Meth::Nop, Shape::Float),
        "range" if nbx => (Meth::Range, Shape::Any),
        "log" if nbx => (Meth::NbxLog, Shape::Any),
        "click" if class == "tgl" => (Meth::Click, Shape::Floats(5)),
        "click" if slider || nbx => (Meth::Refuse(GRAB), Shape::Floats(5)),
        "click" if radio => (Meth::Refuse(RADIO_CLICK), Shape::Floats(5)),
        "motion" if slider => (Meth::Refuse(SLIDER_MOTION), Shape::Floats(2)),
        "motion" if nbx => (Meth::Motion, Shape::Floats(2)),
        "number" if radio => (Meth::Nop, Shape::Float),
        "number" if dial => (Meth::Refuse(DIAL_NUMBER), Shape::Float),
        "single_change" | "double_change" if radio => (Meth::Refuse(RADIO_CHANGE), Shape::Any),
        "flashtime" if class == "bng" => (Meth::Nop, Shape::Any),
        "color" | "delta" | "pos" | "size" | "label_pos" | "label_font" => (Meth::Nop, Shape::Any),
        "label" => (Meth::Nop, Shape::DefSym),
        "orientation" if slider || radio || dial => (Meth::Nop, Shape::Float),
        "set" if slider || radio || nbx || class == "tgl" => (Meth::Set, Shape::Float),
        "nonzero" if class == "tgl" => (Meth::Nonzero, Shape::Float),
        _ => return None,
    })
}

/// The selector of the message a box sends in place of a part Pd rejects (`__iemgui_post<k>`, one per post text of
/// a GUI): the GUI's route sends it to the box that prints the post.
const POST_SEL: &str = "__iemgui_post";

/// An argument type of a method in Pd's class table (`class_addmethod`'s list).
#[derive(Debug, Clone, Copy, PartialEq)]
enum PdArg {
    /// `A_FLOAT`: a number, required.
    F,
    /// `A_DEFFLOAT`: a number or nothing.
    DefF,
    /// `A_DEFSYM`: a symbol or nothing.
    DefS,
    /// `A_GIMME`: anything.
    Gimme,
    /// `A_CANT`: never from a message (Pd's argument check rejects every message).
    Cant,
}

/// A method of Pd's class table: its selector and its argument types.
type PdMethod = (&'static str, &'static [PdArg]);

/// The name Pd's posts give the class of GUI `class` (`class_new`'s name: `vsl` is made by `slider_class`, `hsl`,
/// `vradio` and the old dials by `radio_class`, `hradio`) and its method table (Pd 0.56-5 at f009fd8d:
/// `src/g_radio.c` :692-746, `src/g_slider.c` :773-816, `src/g_numbox.c` :762-804, `src/g_toggle.c` :382-403), past
/// the fixed slots `bang` / `float` / `symbol` / `list` / `pointer`. `None` for a class not read here (`bng` takes
/// every message as a bang, `src/g_bang.c` :264-290).
fn pd_table(class: &str) -> Option<(&'static str, Vec<PdMethod>)> {
    use PdArg::*;
    let (name, own): (&str, &[(&str, &[PdArg])]) = match class {
        "hsl" | "vsl" => (
            "hsl",
            &[
                ("motion", &[F, F, DefF]),
                ("range", &[Gimme]),
                ("log", &[]),
                ("lin", &[]),
                ("steady", &[F]),
                ("orientation", &[F]),
            ],
        ),
        "nbx" => (
            "nbx",
            &[
                ("motion", &[F, F, DefF]),
                ("range", &[Gimme]),
                ("log", &[]),
                ("lin", &[]),
                ("log_height", &[F]),
            ],
        ),
        "hradio" | "vradio" | "hdl" | "vdl" => (
            "hradio",
            &[
                ("number", &[F]),
                ("orientation", &[F]),
                ("single_change", &[]),
                ("double_change", &[]),
            ],
        ),
        "tgl" => ("tgl", &[("nonzero", &[F])]),
        _ => return None,
    };
    let shared: &[(&str, &[PdArg])] = &[
        ("click", &[F, F, F, F, F]),
        ("dialog", &[Gimme]),
        ("loadbang", &[DefF]),
        ("set", &[F]),
        ("size", &[Gimme]),
        ("delta", &[Gimme]),
        ("pos", &[Gimme]),
        ("color", &[Gimme]),
        ("send", &[DefS]),
        ("receive", &[DefS]),
        ("label", &[DefS]),
        ("label_pos", &[Gimme]),
        ("label_font", &[Gimme]),
        ("init", &[F]),
        ("zoom", &[Cant]),
    ];
    Some((name, shared.iter().chain(own).copied().collect()))
}

/// What Pd's argument check reads a message box token as: a number (Pd's float atom, [`pd_float_text`]: `inf` and
/// `+5` are symbols), a symbol, or neither for sure (a `$` argument or an escape).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Num,
    Sym,
    Unknown,
}

fn token(t: &str) -> Tok {
    if pd_float_text(t).is_some() {
        Tok::Num
    } else if plain_name(t) {
        Tok::Sym
    } else {
        Tok::Unknown
    }
}

/// Pd's post for message part `part` (selector first) sent to GUI `class`, when Pd rejects it: a selector with no
/// method (`pd_defaultanything`, `src/m_class.c` :298-301: `<class>: no method for '<sel>'`), or arguments the
/// method's types refuse (`pd_typedmess`'s `badarg`, :1160-1162: `bad arguments for message '<sel>' to object
/// '<class>'`: a missing or symbol `A_FLOAT`, a symbol `A_DEFFLOAT`, a number `A_DEFSYM`, any `A_CANT`). `None` when
/// Pd takes it, for a fixed-slot selector, and when a token pdlang cannot read for sure decides it.
pub(crate) fn pd_post(class: &str, part: &[String]) -> Option<String> {
    let (name, table) = pd_table(class)?;
    let sel = part.first()?.as_str();
    if matches!(sel, "bang" | "float" | "symbol" | "list" | "pointer") || token(sel) != Tok::Sym {
        return None;
    }
    let types = match table.iter().find(|(s, _)| *s == sel) {
        Some((_, t)) => *t,
        None => return Some(format!("{name}: no method for '{sel}'")),
    };
    let bad = Some(format!(
        "bad arguments for message '{sel}' to object '{name}'"
    ));
    let mut args = part[1..].iter().map(|t| token(t));
    for t in types {
        let a = match t {
            PdArg::Gimme => return None,
            PdArg::Cant => return bad,
            _ => args.next(),
        };
        match (t, a) {
            (_, Some(Tok::Unknown)) => return None,
            (PdArg::F, None) => return bad,
            (PdArg::F | PdArg::DefF, Some(Tok::Sym)) | (PdArg::DefS, Some(Tok::Num)) => return bad,
            _ => {}
        }
    }
    None
}

/// What a fixed-slot part of a message box (`symbol ...`, `float ...`, `list ...`) does once it reaches a GUI.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Slot {
    /// Pd posts this and nothing reaches the box's value.
    Post(String),
    /// Pd sends the box this message instead (a float or `bang`), which its body takes as Pd's method does.
    Send(String),
    /// Nothing happens.
    Drop,
}

/// The post of the message box's own responder for `float <symbol>` (`messresponder`, `src/g_text.c` :1865-1871,
/// its float method an `A_FLOAT` slot).
const MESSRESPONDER_FLOAT: &str = "bad arguments for message 'float' to object 'messresponder'";

/// What Pd does with fixed-slot part `part` (selector first) of a message box wired straight into GUI `class`, for
/// every class [`pd_table`] reads (`bng` takes every message as a bang). The box sends each part to its responder
/// (`messresponder`, `src/g_text.c` :380-405), which sends it on by the same slot, or rejects it first:
/// * `float` with no argument is 0, with a number that number, with a symbol the responder's post
///   [`MESSRESPONDER_FLOAT`] (`pd_typedmess` :1015-1034, `goto badarg`); more arguments are ignored.
/// * `symbol ...`: none of these classes has a symbol method, so `pd_defaultsymbol` (`src/m_class.c` :354-368) sends
///   it to the list method: an `nbx`'s (`my_numbox_list`, `src/g_numbox.c` :663-673) does nothing for a list whose
///   first atom is no number; the others have none (`pd_defaultlist` :374-415: no symbol method, no anything
///   method, so `obj_list`, `src/m_obj.c` :296-315, which sends the symbol back, `pd_defaultsymbol`, then the
///   anything method `pd_defaultanything` :298-301), posting `<class>: no method for 'symbol'`.
/// * `list` with no atom is a bang (`pd_defaultlist`, `my_numbox_list`); `list <f> ...` the float `f` (a single
///   float reaches the float method, more atoms `obj_list`, which sends the first one to the box, the GUIs having
///   no other inlet; an `nbx`'s list method sets `f` and sends, as its float method does unless the box's send
///   name equals its receive name, `my_numbox_float` :514-519: then the part is not read); `list <symbol> ...` as
///   `symbol <symbol>`.
///
/// `None` for another selector, and when a token pdlang cannot read for sure (a `$` argument, `inf`) decides it.
pub(crate) fn pd_slot(patch: &Patch, g: &Node, part: &[String]) -> Option<Slot> {
    let (name, _) = pd_table(&g.name)?;
    let nbx = g.name == "nbx";
    let no_symbol = || {
        if nbx {
            Slot::Drop
        } else {
            Slot::Post(format!("{name}: no method for 'symbol'"))
        }
    };
    let first = part.get(1).map(|t| token(t));
    match part.first()?.as_str() {
        "symbol" => Some(no_symbol()),
        "float" => match first {
            None => Some(Slot::Send("0".to_string())),
            Some(Tok::Num) => Some(Slot::Send(part[1].clone())),
            Some(Tok::Sym) => Some(Slot::Post(MESSRESPONDER_FLOAT.to_string())),
            Some(Tok::Unknown) => None,
        },
        "list" => match first {
            None => Some(Slot::Send("bang".to_string())),
            Some(Tok::Num) if nbx && nbx_in2out_off(patch, g) => None,
            Some(Tok::Num) => Some(Slot::Send(part[1].clone())),
            Some(Tok::Sym) => Some(no_symbol()),
            Some(Tok::Unknown) => None,
        },
        _ => None,
    }
}

/// Whether an `nbx`'s float method may not send (`x_put_in2out` off: its send name equals its receive name,
/// `iemgui_verify_snd_ne_rcv`): its record's names are equal, or a message box sends it a `send` / `receive`.
fn nbx_in2out_off(patch: &Patch, g: &Node) -> bool {
    let (s, r) = record_names(g);
    (s.is_some() && s == r)
        || patch
            .edges
            .iter()
            .filter(|e| e.dst_node == g.index)
            .filter_map(|e| patch.node(e.src_node))
            .any(|m| m.name == "msg" && m.body.iter().any(|t| t == "send" || t == "receive"))
}

/// A number token or a `$N` (a message-time argument).
fn number_like(t: &str) -> bool {
    pd_float_text(t).is_some()
        || t.strip_prefix("\\$")
            .or_else(|| t.strip_prefix('$'))
            .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}

/// A name argument pdlang reads as Pd does: a plain symbol, no `$`, `\`, quote or `,` / `;`.
fn plain_name(t: &str) -> bool {
    pd_float_text(t).is_none() && !t.chars().any(|c| matches!(c, '$' | '\\' | '"' | ',' | ';'))
}

/// The message box's parts (split at `\,`), or `None` when it has a `;` part or a `,` / `;` inside a token.
fn parts(m: &Node) -> Option<Vec<Vec<String>>> {
    if m.kind != NodeKind::Placeholder || m.name != "msg" {
        return None;
    }
    let mut out = vec![Vec::new()];
    for t in &m.body {
        if t == "\\," {
            out.push(Vec::new());
        } else if t.contains(',') || t.contains(';') {
            return None;
        } else {
            out.last_mut().expect("part").push(t.clone());
        }
    }
    Some(out.into_iter().filter(|p| !p.is_empty()).collect())
}

/// The record's init flag (`iem_inttosymargs`, bit 0 of the integer part of the class's flag argument).
fn init_flag(n: &Node) -> bool {
    let i = match n.name.as_str() {
        "hsl" | "vsl" | "nbx" => 5,
        "tgl" => 1,
        "hradio" | "vradio" | "hdl" | "vdl" => 2,
        "bng" => 3,
        _ => return false,
    };
    matches!(n.args.get(i), Some(Arg::Num(v)) if (*v as i64) & 1 == 1)
}

/// The record's (send, receive) names, `empty` = none.
fn record_names(n: &Node) -> (Option<String>, Option<String>) {
    let (si, ri) = match n.name.as_str() {
        "hsl" | "vsl" | "nbx" => (6, 7),
        "tgl" => (2, 3),
        "hradio" | "vradio" | "hdl" | "vdl" | "bng" => (4, 5),
        _ => return (None, None),
    };
    let name = |i: usize| match n.args.get(i) {
        Some(Arg::Sym(s)) if s != "empty" => Some(s.clone()),
        _ => None,
    };
    (name(si), name(ri))
}

/// Whether a message from box `m` may reach it while the patch loads: a backward walk from `m` that reaches a
/// `[loadbang]`, an IEM GUI with its init flag (it sends at load) or a receive (its senders are not followed), and
/// stops at the boxes that send only later (`delay`, `metro`, `pipe`, `line`, `vline~`, `timer`).
pub(crate) fn at_load(patch: &Patch, m: usize) -> bool {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut todo = vec![m];
    while let Some(i) = todo.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(n) = patch.node(NodeId::from_untyped(i)) {
            if n.kind == NodeKind::Object {
                let c = n.name.as_str();
                if matches!(
                    c,
                    "delay" | "del" | "metro" | "pipe" | "line" | "vline~" | "timer"
                ) {
                    continue;
                }
                if c == "loadbang" || is_recv_obj(n) || (CLASSES.contains(&c) && init_flag(n)) {
                    return true;
                }
            }
        }
        todo.extend(
            patch
                .edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(i))
                .map(|e| e.src_node.untyped()),
        );
    }
    false
}

/// One method message to one GUI.
struct Part {
    meth: Meth,
    sel: String,
    args: Vec<String>,
    msg: usize,
}

/// The marker selector of post `text` in the plan, once a part has it.
fn post_marker(plan: &[Part], text: &str) -> Option<String> {
    plan.iter()
        .find(|q| q.meth == Meth::Post && q.args[0] == text)
        .map(|q| q.sel.clone())
}

/// The GUI's lowering plan, or `Err(reason)` for its first refused method, or `Ok(None)` to leave it as it was.
fn read_gui(patch: &Patch, g: &Node) -> Result<Option<Vec<Part>>, &'static str> {
    let mut out: Vec<Part> = Vec::new();
    let mut any = false;
    for e in patch.edges.iter().filter(|e| e.dst_node == g.index) {
        let m = match patch.node(e.src_node) {
            Some(m) if m.kind == NodeKind::Placeholder && m.name == "msg" => m,
            _ => continue,
        };
        if e.dst_inlet != InletIdx::new(0) {
            continue;
        }
        let ps = match parts(m) {
            Some(ps) => ps,
            None => {
                if m.body.iter().any(|t| t.contains(';')) {
                    return Ok(None);
                }
                continue;
            }
        };
        for p in ps {
            let slot = pd_slot(patch, g, &p);
            if slot.is_some() && !feeds_only(patch, m.index.untyped(), g.index.untyped()) {
                // A fixed-slot part of a box that also feeds another box is left as it was.
                continue;
            }
            let post = match slot {
                Some(Slot::Post(text)) => Some(text),
                Some(Slot::Send(_) | Slot::Drop) => {
                    // Rewritten in the box (`lower_pd_iemgui_methods`), with no part of the plan.
                    any = true;
                    continue;
                }
                None => pd_post(&g.name, &p),
            };
            if let Some(text) = post {
                // Only a box that feeds nothing else can send the marker in the part's place.
                if !feeds_only(patch, m.index.untyped(), g.index.untyped()) {
                    return Ok(None);
                }
                any = true;
                let sel = post_marker(&out, &text).unwrap_or_else(|| {
                    let k = out.iter().filter(|q| q.meth == Meth::Post).count();
                    format!("{POST_SEL}{k}")
                });
                if out
                    .iter()
                    .all(|q| q.msg != m.index.untyped() || q.sel != sel)
                {
                    out.push(Part {
                        meth: Meth::Post,
                        sel,
                        args: vec![text],
                        msg: m.index.untyped(),
                    });
                }
                continue;
            }
            let (meth, shape) = match method(&g.name, &p[0]) {
                Some(x) => x,
                None => continue,
            };
            any = true;
            let args = p[1..].to_vec();
            let ok = match shape {
                Shape::Float => !args.is_empty() && number_like(&args[0]),
                Shape::Sym => args.len() == 1 && plain_name(&args[0]),
                Shape::DefSym => args.first().is_none_or(|a| plain_name(a)),
                Shape::NoArg => args.is_empty(),
                Shape::Any => true,
                Shape::Floats(k) => args.len() >= k && args[..k].iter().all(|a| number_like(a)),
            } && !(matches!(meth, Meth::Set | Meth::Nonzero) && args.len() != 1);
            if !ok {
                return Ok(None);
            }
            if out
                .iter()
                .all(|q| q.msg != m.index.untyped() || q.sel != p[0])
            {
                out.push(Part {
                    meth,
                    sel: p[0].clone(),
                    args,
                    msg: m.index.untyped(),
                });
            }
        }
    }
    if !any {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Why the plan refuses, checked against the patch.
fn refusal(patch: &Patch, g: &Node, plan: &[Part]) -> Option<String> {
    let class = g.name.as_str();
    if let Some(p) = plan.iter().find(|p| matches!(p.meth, Meth::Refuse(_))) {
        if let Meth::Refuse(why) = p.meth {
            return Some(refusal_text(class, &p.sel, why));
        }
    }
    if let Some(why) = nbx_refusal(patch, g, plan) {
        return Some(why);
    }
    let flag = init_flag(g);
    let may_change = |p: &Part| match pd_float_text(&p.args[0]) {
        Some(v) => (v != 0.0) != flag,
        None => true,
    };
    let inits: Vec<&Part> = plan.iter().filter(|p| p.meth == Meth::Init).collect();
    if inits.iter().any(|p| may_change(p) && at_load(patch, p.msg)) {
        return Some(refusal_text(
            class,
            "init",
            "at load it changes whether the box sends its value when the patch loads",
        ));
    }
    let has_lb = plan.iter().any(|p| p.meth == Meth::Loadbang);
    if has_lb && inits.iter().any(|p| may_change(p)) {
        return Some(refusal_text(
            class,
            "loadbang",
            "an `init` message changes whether it sends the box's value",
        ));
    }
    if class == "tgl" && flag {
        if has_lb {
            return Some(refusal_text(
                class,
                "loadbang",
                "on a `tgl` saved with its init flag, it sends the value the box holds without toggling",
            ));
        }
        if plan.iter().any(|p| p.meth == Meth::Set) {
            return Some(refusal_text(
                class,
                "set",
                "on a `tgl` saved with its init flag, the value it sets is what the box sends at load",
            ));
        }
    }
    // Send / receive names.
    let (s0, r0) = record_names(g);
    let sends: Vec<String> = s0
        .iter()
        .cloned()
        .chain(
            plan.iter()
                .filter(|p| p.meth == Meth::Send)
                .map(|p| p.args[0].clone()),
        )
        .filter(|s| s != "empty")
        .collect();
    let recvs: Vec<String> = r0
        .iter()
        .cloned()
        .chain(
            plan.iter()
                .filter(|p| p.meth == Meth::Receive)
                .map(|p| p.args[0].clone()),
        )
        .filter(|s| s != "empty")
        .collect();
    let dynamic = plan
        .iter()
        .any(|p| matches!(p.meth, Meth::Send | Meth::Receive));
    if dynamic && sends.iter().any(|s| recvs.contains(s)) {
        return Some(refusal_text(
            class,
            if plan.iter().any(|p| p.meth == Meth::Send) {
                "send"
            } else {
                "receive"
            },
            "a send name equal to the box's receive name stops it sending what it is sent, \
             `iemgui_verify_snd_ne_rcv`",
        ));
    }
    for p in plan.iter().filter(|p| p.meth == Meth::Receive) {
        let n = &p.args[0];
        if n == "empty" || Some(n) == r0.as_ref() {
            continue;
        }
        let other = patch.nodes.iter().any(|o| {
            o.index != g.index
                && ((is_recv_obj(o) && o.args.first() == Some(&Arg::Sym(n.clone())))
                    || (CLASSES.contains(&o.name.as_str())
                        && o.kind == NodeKind::Object
                        && record_names(o).1.as_ref() == Some(n)))
        });
        if other {
            return Some(refusal_text(
                class,
                "receive",
                "another box receives the name: the order of the receivers is not modelled",
            ));
        }
    }
    None
}

/// Does message box `m` feed only GUI `g`'s left inlet?
fn feeds_only(patch: &Patch, m: usize, g: usize) -> bool {
    patch
        .edges
        .iter()
        .filter(|e| e.src_node == NodeId::from_untyped(m))
        .all(|e| e.dst_node == NodeId::from_untyped(g) && e.dst_inlet == InletIdx::new(0))
}

/// The record's log flag of an `nbx` (`lin0_log1`, atom 4).
fn nbx_log_flag(g: &Node) -> bool {
    matches!(g.args.get(4), Some(Arg::Num(v)) if *v as i64 != 0)
}

/// The record's range of an `nbx` (atoms 2 and 3), as `my_numbox_new` passes it to `my_numbox_check_minmax`.
fn nbx_record_range(g: &Node) -> (f64, f64) {
    let f = |i: usize| match g.args.get(i) {
        Some(Arg::Num(v)) => *v as f32 as f64,
        _ => 0.0,
    };
    (f(2), f(3))
}

/// `my_numbox_check_minmax`'s range in log mode (`src/g_numbox.c` :333-347): a range through 0 is moved off it.
fn nbx_log_range(mut min: f64, mut max: f64) -> (f64, f64) {
    if min == 0.0 && max == 0.0 {
        max = 1.0;
    }
    if max > 0.0 {
        if min <= 0.0 {
            min = 0.01 * max;
        }
    } else if min > 0.0 {
        max = 0.01 * min;
    }
    (min, max)
}

/// Why an `nbx`'s `motion` / `range` / `log` cannot be lowered. They are lowered in linear mode for good (a
/// `motion`, a `range`) or with the range the record sets (a `log`), where the range and the step are known.
fn nbx_refusal(patch: &Patch, g: &Node, plan: &[Part]) -> Option<String> {
    if g.name != "nbx" {
        return None;
    }
    let has_log = plan.iter().any(|p| p.meth == Meth::NbxLog);
    let lin_for_good = !nbx_log_flag(g) && !has_log;
    let literal = |a: &[String]| a.iter().all(|t| pd_float_text(t).is_some());
    let (s0, r0) = record_names(g);
    let names_may_meet = (s0.is_some() && s0 == r0)
        || plan
            .iter()
            .any(|p| matches!(p.meth, Meth::Send | Meth::Receive));
    for p in plan {
        let why = match p.meth {
            Meth::Motion if !lin_for_good => NBX_LOG_MOTION,
            Meth::Motion
                if !literal(&p.args[..p.args.len().min(3)])
                    || !feeds_only(patch, p.msg, g.index.untyped()) =>
            {
                NBX_MOTION_ARGS
            }
            Meth::Motion if names_may_meet => NBX_IN2OUT,
            Meth::Range if !lin_for_good => NBX_RANGE_MODE,
            Meth::Range if p.args.len() != 2 || !literal(&p.args) => NBX_RANGE_ARGS,
            _ => continue,
        };
        return Some(refusal_text("nbx", &p.sel, why));
    }
    None
}

/// The refusal text of a method.
pub(crate) fn refusal_text(class: &str, method: &str, why: &str) -> String {
    format!(
        "`{}`'s `{}` method ({}) is not supported in libpd / pdlang mode",
        class, method, why
    )
}

/// The class check's refusal of a node this pass made ([`IEMMETH_REFUSED`]): (the GUI as a node to name, the text).
pub(crate) fn refused(n: &Node) -> Option<(Node, String)> {
    if n.kind != NodeKind::Object || n.name != IEMMETH_REFUSED {
        return None;
    }
    let class = match n.args.first() {
        Some(Arg::Sym(s)) => s.clone(),
        _ => return None,
    };
    let index = match n.args.get(1) {
        Some(Arg::Num(v)) => *v as usize,
        _ => n.index.untyped(),
    };
    Some((
        Node {
            index: NodeId::from_untyped(index),
            kind: NodeKind::Object,
            name: class,
            args: Vec::new(),
            body: Vec::new(),
        },
        n.body.join(" "),
    ))
}

/// The node each message box's edge into GUI `g` reaches in `p` (the lowered body), when one node does for all.
fn body_of(parsed: &Patch, p: &Patch, g: usize) -> Option<usize> {
    let mut found: Option<usize> = None;
    for e in parsed
        .edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(g))
    {
        let others: HashSet<usize> = parsed
            .edges
            .iter()
            .filter(|x| x.src_node == e.src_node && x.dst_node != NodeId::from_untyped(g))
            .map(|x| x.dst_node.untyped())
            .collect();
        for x in p
            .edges
            .iter()
            .filter(|x| x.src_node == e.src_node && !others.contains(&x.dst_node.untyped()))
        {
            if x.dst_inlet != InletIdx::new(0) || found.is_some_and(|b| b != x.dst_node.untyped()) {
                return None;
            }
            found = Some(x.dst_node.untyped());
        }
    }
    found
}

/// The node of `p` that sends what GUI `g`'s outlet sent in `parsed`: the source of `p`'s edge into the far end of one
/// of `g`'s edges, or of the edge into the `send` the name pass made for `g`'s send name.
fn outlet_node(parsed: &Patch, p: &Patch, g: usize) -> Option<usize> {
    let new = |i: usize| i == g || parsed.node(NodeId::from_untyped(i)).is_none();
    for e in parsed
        .edges
        .iter()
        .filter(|e| e.src_node == NodeId::from_untyped(g))
    {
        if let Some(x) = p.edges.iter().find(|x| {
            x.dst_node == e.dst_node && x.dst_inlet == e.dst_inlet && new(x.src_node.untyped())
        }) {
            return Some(x.src_node.untyped());
        }
    }
    let tag_of = |n: &Node| n.body.first().map(|t| t.as_str()) == Some(GUI_GEN_TAG);
    p.nodes
        .iter()
        .filter(|n| n.name == "send" && tag_of(n) && n.body.get(2) == Some(&g.to_string()))
        .find_map(|n| p.edges.iter().find(|e| e.dst_node == n.index))
        .map(|e| e.src_node.untyped())
}

/// One IEM GUI whose message boxes are lowered: `parsed` is the patch before [`super::desugar_gui`], `p` the lowered
/// one, `plan` the GUI's lowering plan and `b` the node of `p` its message boxes' edges reach (its body).
struct Gui<'a> {
    parsed: &'a Patch,
    p: &'a Patch,
    g: &'a Node,
    plan: Vec<Part>,
    b: usize,
}

/// libpd / pdlang mode: every IEM GUI a message box sends one of its methods to, lowered or refused as this module's
/// head says. `parsed` is the patch before [`super::desugar_gui`], `p` the lowered one. A patch with no such message
/// is returned unchanged.
pub(crate) fn lower_pd_iemgui_methods(parsed: &Patch, p: &Patch) -> Patch {
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return p.clone();
    }
    let listed = super::super::host::displayed_gui_nodes();
    let mut out = p.clone();
    let mut bld = Builder {
        next: out
            .nodes
            .iter()
            .map(|n| n.index.untyped() + 1)
            .max()
            .unwrap_or(0),
        nesting: None,
    };
    for g in &parsed.nodes {
        if g.kind != NodeKind::Object
            || !CLASSES.contains(&g.name.as_str())
            || listed.contains(&g.index.untyped())
        {
            continue;
        }
        if let Some((gui, body_class)) = gui_of(parsed, p, &out, g) {
            lower_gui(&gui, &body_class, &mut out, &mut bld);
        }
    }
    out
}

/// GUI `g` with its plan and body, and the body's class in `out`: when the plan reads, one body takes every message
/// box's edge and it is of the class the GUI's lowering makes.
fn gui_of<'a>(
    parsed: &'a Patch,
    p: &'a Patch,
    out: &Patch,
    g: &'a Node,
) -> Option<(Gui<'a>, String)> {
    let plan = match read_gui(parsed, g) {
        Ok(Some(plan)) => plan,
        _ => return None,
    };
    let b = body_of(parsed, p, g.index.untyped())?;
    let body_class = out
        .node(NodeId::from_untyped(b))
        .map(|n| n.name.clone())
        .unwrap_or_default();
    let expect = match g.name.as_str() {
        "tgl" => body_class == "tgl" || body_class == "f",
        "bng" => body_class == "bng",
        "hdl" | "vdl" => body_class == "route",
        _ => body_class == "float",
    };
    if !expect {
        return None;
    }
    Some((
        Gui {
            parsed,
            p,
            g,
            plan,
            b,
        },
        body_class,
    ))
}

/// One GUI's message boxes into `out`: a refusal node in their place, or each box rewritten and the boxes still
/// holding a method part sent through the route.
fn lower_gui(gui: &Gui, body_class: &str, out: &mut Patch, bld: &mut Builder) {
    let (parsed, g, b) = (gui.parsed, gui.g, gui.b);
    let msgs: Vec<usize> = parsed
        .edges
        .iter()
        .filter(|e| e.dst_node == g.index)
        .map(|e| e.src_node.untyped())
        .filter(|&m| {
            parsed
                .node(NodeId::from_untyped(m))
                .is_some_and(|n| n.name == "msg")
        })
        .collect();
    bld.nesting = out.nesting.get(&NodeId::from_untyped(b)).cloned();
    // A `tgl` saved on with its init flag has the body of `lower_iemgui_init`, not Pd's toggle.
    let refuse = refusal(parsed, g, &gui.plan).or_else(|| {
        gui.plan
            .iter()
            .find(|p| matches!(p.meth, Meth::Set | Meth::Nonzero))
            .filter(|_| g.name == "tgl" && body_class != "tgl")
            .map(|p| refusal_text("tgl", &p.sel, "on a `tgl` saved on with its init flag"))
    });
    // A refusal: the message boxes' edges into the body go, so no earlier stage (the plan's edge check, the
    // simulation) reports the message first, and an unconnected refusal node (never dropped, `classes::dropped_box`)
    // makes the class check name the method.
    if let Some(why) = refuse {
        bld.obj(
            out,
            IEMMETH_REFUSED,
            vec![Arg::Sym(g.name.clone()), Arg::Num(g.index.untyped() as f64)],
            vec![why],
        );
        out.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(b) && msgs.contains(&e.src_node.untyped()))
        });
        return;
    }
    // A message box that feeds only this box loses the parts that change nothing it sends (the static schedule
    // has no symbol messages), and a `loadbang` part becomes the bang the box then sends; a box left empty loses
    // its edges. The boxes still holding a method part go through the route.
    let mut routed: Vec<usize> = Vec::new();
    // The GUI's `[print error]`, made for its first post.
    let mut print: Option<usize> = None;
    for &m in &msgs {
        if rewrite_msg(gui, out, bld, &mut print, m) && !routed.contains(&m) {
            routed.push(m);
        }
    }
    if !routed.is_empty() {
        wire_route(gui, out, bld, &mut print, &routed);
    }
}

/// Message box `m` into the GUI, rewritten in `out` (`lower_gui`'s rule); true when the box goes through the route:
/// it feeds another box too and holds a part of the plan, or it still holds a method part or a post's marker.
fn rewrite_msg(
    gui: &Gui,
    out: &mut Patch,
    bld: &mut Builder,
    print: &mut Option<usize>,
    m: usize,
) -> bool {
    let g = gui.g;
    let only_g = gui
        .parsed
        .edges
        .iter()
        .filter(|e| e.src_node == NodeId::from_untyped(m))
        .all(|e| e.dst_node == g.index && e.dst_inlet == InletIdx::new(0));
    let ps = match out.node(NodeId::from_untyped(m)).and_then(parts) {
        Some(ps) if only_g => ps,
        _ => return gui.plan.iter().any(|p| p.msg == m),
    };
    let keep = kept_parts(gui, ps);
    let posts: Vec<&str> = keep
        .iter()
        .filter_map(|p| {
            gui.plan
                .iter()
                .find(|q| q.meth == Meth::Post && q.sel == p[0])
        })
        .map(|q| q.args[0].as_str())
        .collect();
    if !keep.is_empty() && posts.len() == keep.len() {
        send_posts(out, bld, print, m, gui.b, &posts);
        return false;
    }
    let routed = keep
        .iter()
        .any(|p| method(&g.name, &p[0]).is_some() || p[0].starts_with(POST_SEL));
    let body: Vec<String> = keep.join(&"\\,".to_string());
    if let Some(n) = out
        .nodes
        .iter_mut()
        .find(|n| n.index == NodeId::from_untyped(m))
    {
        if body.is_empty() {
            // Nothing left to send: the box becomes a comment, as an inert GUI does.
            n.name = "text".to_string();
            n.args.clear();
        }
        n.body = body;
    }
    if keep.is_empty() {
        out.edges.retain(|e| {
            e.src_node != NodeId::from_untyped(m) && e.dst_node != NodeId::from_untyped(m)
        });
    }
    routed
}

/// The parts `ps` of a message box that feeds only the GUI, as the box then sends them: a fixed slot's message, a
/// post's marker, nothing for a part that changes nothing it sends, the bang a `loadbang` (on a box saved with its
/// init flag) or a `click` becomes, `motion`'s `dy`, else the part as it was.
fn kept_parts(gui: &Gui, ps: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let (parsed, g, plan) = (gui.parsed, gui.g, &gui.plan);
    let flag = init_flag(g);
    ps.into_iter()
        .filter_map(|p| {
            let post = match pd_slot(parsed, g, &p) {
                Some(Slot::Send(m)) => return Some(vec![m]),
                Some(Slot::Drop) => return None,
                Some(Slot::Post(t)) => Some(t),
                None => pd_post(&g.name, &p),
            };
            if let Some(sel) = post.and_then(|t| post_marker(plan, &t)) {
                return Some(vec![sel]);
            }
            match method(&g.name, &p[0]).map(|x| x.0) {
                Some(Meth::Nop | Meth::Init) => None,
                Some(Meth::Loadbang) => flag.then(|| vec!["bang".to_string()]),
                Some(Meth::Click) => Some(vec!["bang".to_string()]),
                // `motion dx dy [up]`: a non-zero `up` returns at once; else only `dy` is read.
                Some(Meth::Motion) => match p.get(3).map(|u| pd_float_text(u)) {
                    Some(Some(u)) if u != 0.0 => None,
                    _ => Some(vec!["motion".to_string(), p[2].clone()]),
                },
                _ => Some(p),
            }
        })
        .collect()
}

/// Every part of message box `m` is one Pd rejects: the box sends the posts themselves, its edges into body `b`
/// moved to the GUI's `error` print (made for the GUI's first post).
fn send_posts(
    out: &mut Patch,
    bld: &mut Builder,
    print: &mut Option<usize>,
    m: usize,
    b: usize,
    posts: &[&str],
) {
    let body: Vec<String> = posts
        .iter()
        .map(|t| t.split(' ').map(String::from).collect::<Vec<String>>())
        .collect::<Vec<Vec<String>>>()
        .join(&"\\,".to_string());
    let pr = *print.get_or_insert_with(|| error_print(out, bld));
    if let Some(n) = out
        .nodes
        .iter_mut()
        .find(|n| n.index == NodeId::from_untyped(m))
    {
        n.body = body;
    }
    for e in out.edges.iter_mut() {
        if e.src_node == NodeId::from_untyped(m) && e.dst_node == NodeId::from_untyped(b) {
            e.dst_node = NodeId::from_untyped(pr);
            e.dst_inlet = InletIdx::new(0);
        }
    }
}

/// One GUI's route and what its selectors' wiring reads: `cells` the toggle graph's (x_on, x_nonzero, `[t f f]`),
/// `src` the node whose outlet is the box's, `v0` the value the body holds, (`rmin`, `rmax`) the record's range,
/// `mclip` `motion`'s clip pair.
struct Wire<'a> {
    gui: &'a Gui<'a>,
    route: usize,
    cells: Option<(usize, usize, usize)>,
    src: usize,
    v0: f64,
    rmin: f64,
    rmax: f64,
    mclip: Option<(usize, usize)>,
}

/// The route the message boxes `msgs` now send into: one outlet per selector of a routed box, in first-message
/// order, then the reject outlet into the body; each selector wired as its method says.
fn wire_route(
    gui: &Gui,
    out: &mut Patch,
    bld: &mut Builder,
    print: &mut Option<usize>,
    msgs: &[usize],
) {
    let (g, b) = (gui.g, gui.b);
    let mut sels: Vec<(String, Meth)> = Vec::new();
    for p in gui.plan.iter().filter(|p| msgs.contains(&p.msg)) {
        if !sels.iter().any(|(s, _)| *s == p.sel) {
            sels.push((p.sel.clone(), p.meth));
        }
    }
    let route = bld.obj(
        out,
        "route",
        sels.iter().map(|(s, _)| Arg::Sym(s.clone())).collect(),
        Vec::new(),
    );
    for e in out.edges.iter_mut() {
        if e.dst_node == NodeId::from_untyped(b) && msgs.contains(&e.src_node.untyped()) {
            e.dst_node = NodeId::from_untyped(route);
            e.dst_inlet = InletIdx::new(0);
        }
    }
    // A `tgl` with `set` / `nonzero` becomes Pd's toggle with its cells reachable.
    let cells = if g.name == "tgl"
        && sels
            .iter()
            .any(|(_, m)| matches!(m, Meth::Set | Meth::Nonzero))
    {
        Some(tgl_graph(out, b, bld))
    } else {
        None
    };
    // The node whose outlet is the box's: the toggle graph's `[t f f]`, else the one `p` sends the box's output
    // from (a dial's `[t a]`, else the body).
    let src = cells
        .map(|c| c.2)
        .unwrap_or_else(|| outlet_node(gui.parsed, gui.p, g.index.untyped()).unwrap_or(b));
    push_edge(out, route, OutletIdx::new(sels.len()), b, 0);
    // An `nbx`'s `motion` / `range` / `log`: each reads the value the body holds from a mirror `[f]` of it, and
    // clips with a `[max lo]` -> `[min hi]` pair (`my_numbox_clip`'s order: a minimum above the maximum gives
    // the maximum); `motion`'s pair holds the range each `range` message sets.
    let v0 = match out
        .node(NodeId::from_untyped(b))
        .and_then(|n| n.args.first())
    {
        Some(Arg::Num(v)) => *v,
        _ => 0.0,
    };
    let (rmin, rmax) = nbx_record_range(g);
    let mclip = sels
        .iter()
        .any(|(_, m)| *m == Meth::Motion)
        .then(|| clip_pair(out, bld, rmin, rmax));
    let w = Wire {
        gui,
        route,
        cells,
        src,
        v0,
        rmin,
        rmax,
        mclip,
    };
    let mut mirrors: Vec<usize> = Vec::new();
    for (j, (sel, meth)) in sels.iter().enumerate() {
        mirrors.extend(wire_sel(&w, out, bld, print, j, sel, *meth));
    }
    // Each mirror holds what the body holds: every value it sends, and every value set into its right inlet.
    for &m in &mirrors {
        let setters: Vec<(usize, OutletIdx)> = out
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(b) && e.dst_inlet == InletIdx::new(1))
            .map(|e| (e.src_node.untyped(), e.src_outlet))
            .collect();
        for (s, so) in setters {
            push_edge(out, s, so, m, 1);
        }
        push_edge(out, b, OutletIdx::new(0), m, 1);
    }
}

/// Route outlet `j`, selector `sel`, wired as method `meth` says; returns the mirror `[f]` of the body it made, if any.
fn wire_sel(
    w: &Wire,
    out: &mut Patch,
    bld: &mut Builder,
    print: &mut Option<usize>,
    j: usize,
    sel: &str,
    meth: Meth,
) -> Option<usize> {
    let (route, b) = (w.route, w.gui.b);
    match meth {
        Meth::Nop | Meth::Init | Meth::Refuse(_) => {}
        Meth::Post => wire_post(w, out, bld, print, j, sel),
        Meth::Click => {
            let t = bld.obj(out, "t", vec![Arg::Sym("b".into())], Vec::new());
            push_edge(out, route, OutletIdx::new(j), t, 0);
            push_edge(out, t, OutletIdx::new(0), b, 0);
        }
        Meth::Motion => return Some(wire_motion(w, out, bld, j)),
        Meth::Range => return Some(wire_range(w, out, bld, j)),
        Meth::NbxLog => return Some(wire_nbx_log(w, out, bld, j)),
        Meth::Set => match w.cells {
            Some((x, _, _)) => push_edge(out, route, OutletIdx::new(j), x, 1),
            None => push_edge(out, route, OutletIdx::new(j), b, 1),
        },
        Meth::Nonzero => {
            let (_, nz, _) = w.cells.expect("tgl cells");
            let sel0 = bld.obj(out, "sel", vec![Arg::Num(0.0)], Vec::new());
            push_edge(out, route, OutletIdx::new(j), sel0, 0);
            push_edge(out, sel0, OutletIdx::new(1), nz, 1);
        }
        Meth::Loadbang => {
            if init_flag(w.gui.g) {
                push_edge(out, route, OutletIdx::new(j), b, 0);
            }
        }
        Meth::Send | Meth::Receive => wire_names(w, out, bld, j, sel, meth == Meth::Send),
    }
    None
}

/// A post's marker: its bang sends a new box holding the post into the GUI's `error` print.
fn wire_post(
    w: &Wire,
    out: &mut Patch,
    bld: &mut Builder,
    print: &mut Option<usize>,
    j: usize,
    sel: &str,
) {
    let text = w
        .gui
        .plan
        .iter()
        .find(|p| p.sel == sel)
        .map(|p| p.args[0].clone())
        .unwrap_or_default();
    let pr = *print.get_or_insert_with(|| error_print(out, bld));
    let m = bld.node(
        out,
        NodeKind::Placeholder,
        "msg",
        Vec::new(),
        text.split(' ').map(String::from).collect(),
    );
    push_edge(out, w.route, OutletIdx::new(j), m, 0);
    push_edge(out, m, OutletIdx::new(0), pr, 0);
}

/// An `nbx`'s `motion`: the route sends `dy` (the message box's part was cut to it): held value - dy, clipped, into
/// the body, which sends it. Returns the mirror.
fn wire_motion(w: &Wire, out: &mut Patch, bld: &mut Builder, j: usize) -> usize {
    let (lo, hi) = w.mclip.expect("motion clip");
    let t = bld.obj(
        out,
        "t",
        vec![Arg::Sym("b".into()), Arg::Sym("f".into())],
        Vec::new(),
    );
    let m = bld.obj(out, "f", vec![Arg::Num(w.v0)], Vec::new());
    let sub = bld.obj(out, "-", Vec::new(), Vec::new());
    push_edge(out, w.route, OutletIdx::new(j), t, 0);
    push_edge(out, t, OutletIdx::new(1), sub, 1);
    push_edge(out, t, OutletIdx::new(0), m, 0);
    push_edge(out, m, OutletIdx::new(0), sub, 0);
    push_edge(out, sub, OutletIdx::new(0), lo, 0);
    push_edge(out, hi, OutletIdx::new(0), w.gui.b, 0);
    m
}

/// An `nbx`'s `range`: the route sends `min max`: both clip pairs take the range, then the held value, clipped, is
/// set without output. Returns the mirror.
fn wire_range(w: &Wire, out: &mut Patch, bld: &mut Builder, j: usize) -> usize {
    let t = bld.obj(
        out,
        "t",
        vec![Arg::Sym("b".into()), Arg::Sym("a".into())],
        Vec::new(),
    );
    let u = bld.obj(
        out,
        "unpack",
        vec![Arg::Sym("f".into()), Arg::Sym("f".into())],
        Vec::new(),
    );
    let (lo, hi) = clip_pair(out, bld, w.rmin, w.rmax);
    let m = bld.obj(out, "f", vec![Arg::Num(w.v0)], Vec::new());
    push_edge(out, w.route, OutletIdx::new(j), t, 0);
    push_edge(out, t, OutletIdx::new(1), u, 0);
    push_edge(out, u, OutletIdx::new(1), hi, 1);
    push_edge(out, u, OutletIdx::new(0), lo, 1);
    if let Some((mlo, mhi)) = w.mclip {
        push_edge(out, u, OutletIdx::new(1), mhi, 1);
        push_edge(out, u, OutletIdx::new(0), mlo, 1);
    }
    push_edge(out, t, OutletIdx::new(0), m, 0);
    push_edge(out, m, OutletIdx::new(0), lo, 0);
    push_edge(out, hi, OutletIdx::new(0), w.gui.b, 1);
    m
}

/// An `nbx`'s `log`: the record's range as log mode adjusts it (no `range` message reaches a box with `log`), the
/// held value clipped to it and set without output. Returns the mirror.
fn wire_nbx_log(w: &Wire, out: &mut Patch, bld: &mut Builder, j: usize) -> usize {
    let (lmin, lmax) = nbx_log_range(w.rmin, w.rmax);
    let (lo, hi) = clip_pair(out, bld, lmin as f32 as f64, lmax as f32 as f64);
    let m = bld.obj(out, "f", vec![Arg::Num(w.v0)], Vec::new());
    push_edge(out, w.route, OutletIdx::new(j), m, 0);
    push_edge(out, m, OutletIdx::new(0), lo, 0);
    push_edge(out, hi, OutletIdx::new(0), w.gui.b, 1);
    m
}

/// A `send` (`send` true) or `receive` method: a `[spigot]` per name, the record's first (open) then each message's
/// in first-message order, and a `[route]` of the messages' names that opens the named one's gate and closes the
/// others.
fn wire_names(w: &Wire, out: &mut Patch, bld: &mut Builder, j: usize, sel: &str, send: bool) {
    let (s0, r0) = record_names(w.gui.g);
    let first = if send { s0 } else { r0 };
    let msg_names: Vec<String> = w
        .gui
        .plan
        .iter()
        .filter(|p| p.sel == sel)
        .map(|p| p.args[0].clone())
        .fold(Vec::new(), |mut v, n| {
            if !v.contains(&n) {
                v.push(n);
            }
            v
        });
    let mut names: Vec<String> = first.iter().cloned().collect();
    for n in &msg_names {
        if n != "empty" && !names.contains(n) {
            names.push(n.clone());
        }
    }
    let gates = name_gates(w, out, bld, &names, first.as_ref(), send);
    let names_route = bld.obj(
        out,
        "route",
        msg_names.iter().map(|n| Arg::Sym(n.clone())).collect(),
        Vec::new(),
    );
    push_edge(out, w.route, OutletIdx::new(j), names_route, 0);
    for (k, n) in msg_names.iter().enumerate() {
        for (gn, gate) in &gates {
            let v = if gn == n { "1" } else { "0" };
            let m = bld.node(
                out,
                NodeKind::Placeholder,
                "msg",
                Vec::new(),
                vec![v.to_string()],
            );
            push_edge(out, names_route, OutletIdx::new(k), m, 0);
            push_edge(out, m, OutletIdx::new(0), *gate, 1);
        }
    }
}

/// One `[spigot]` per name of `names`, open for the record's name `first`: between the box's outlet and the name's
/// `send`, or between the name's `receive` and the route; the record's name keeps the `send` / `receive` the name pass
/// made for it, each other name gets a new one. Returns (name, gate) in `names`' order.
fn name_gates(
    w: &Wire,
    out: &mut Patch,
    bld: &mut Builder,
    names: &[String],
    first: Option<&String>,
    send: bool,
) -> Vec<(String, usize)> {
    let g = w.gui.g;
    let tag = vec![GUI_GEN_TAG.to_string(), g.name.clone(), g.index.to_string()];
    let generated = |out: &Patch, class: &str| {
        out.nodes
            .iter()
            .find(|n| n.name == class && n.body == tag)
            .map(|n| n.index)
    };
    let mut gates: Vec<(String, usize)> = Vec::new();
    for n in names {
        let open = Some(n) == first;
        let gate = bld.obj(
            out,
            "spigot",
            vec![Arg::Num(if open { 1.0 } else { 0.0 })],
            Vec::new(),
        );
        let class = if send { "send" } else { "receive" };
        let old = if open { generated(out, class) } else { None };
        let end = match old {
            Some(o) => o,
            None => {
                NodeId::from_untyped(bld.obj(out, class, vec![Arg::Sym(n.clone())], tag.clone()))
            }
        };
        if send {
            insert_gate(out, w.src, end.untyped(), gate, end.untyped());
        } else {
            insert_gate(out, end.untyped(), w.gui.b, gate, w.route);
        }
        gates.push((n.clone(), gate));
    }
    gates
}

/// `gate` on the first edge `from` -> `to` (on a new edge from `from`'s outlet 0 when there is none), then an edge
/// from it into `next`.
fn insert_gate(out: &mut Patch, from: usize, to: usize, gate: usize, next: usize) {
    match out.edges.iter_mut().find(|e| {
        e.src_node == NodeId::from_untyped(from) && e.dst_node == NodeId::from_untyped(to)
    }) {
        Some(e) => e.dst_node = NodeId::from_untyped(gate),
        None => push_edge(out, from, OutletIdx::new(0), gate, 0),
    }
    push_edge(out, gate, OutletIdx::new(0), next, 0);
}

/// An edge `s`:`so` -> `d`:`di` into `out`.
fn push_edge(out: &mut Patch, s: usize, so: OutletIdx, d: usize, di: usize) {
    out.edges.push(Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: so,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(di),
    });
}

/// A new `[print error]`: Pd's error posts enter libpd's print hook as a print with the label `error`.
fn error_print(out: &mut Patch, bld: &mut Builder) -> usize {
    // The label is read from the box's text (its body), as for a parsed `[print error]`.
    bld.obj(
        out,
        "print",
        vec![Arg::Sym("error".into())],
        vec!["error".to_string()],
    )
}

/// A `[max lo]` -> `[min hi]` pair, returned as (the `max`, the `min`).
fn clip_pair(out: &mut Patch, bld: &mut Builder, lo: f64, hi: f64) -> (usize, usize) {
    let a = bld.obj(out, "max", vec![Arg::Num(lo)], Vec::new());
    let z = bld.obj(out, "min", vec![Arg::Num(hi)], Vec::new());
    out.edges.push(Edge {
        src_node: NodeId::from_untyped(a),
        src_outlet: OutletIdx::new(0),
        dst_node: NodeId::from_untyped(z),
        dst_inlet: InletIdx::new(0),
    });
    (a, z)
}

/// Replace the `tgl` body `b` by Pd's toggle (`toggle_bang` / `toggle_float`, as `expand::pd_tgl_tmpl` builds it) with
/// its cells reachable: `[route bang]` at `b` (a bang toggles, anything else is a float into the `[t f f]`), x_on
/// `[f 0]` -> `[abs]` -> `[> 0]` -> `[sel 1 0]`: on -> `[f 0]`, off -> x_nonzero `[f nz]`, both -> `[t f f]`: x_on is
/// set first, then the value leaves by every edge the body had. Returns (x_on, x_nonzero, the `[t f f]`).
fn tgl_graph(out: &mut Patch, b: usize, bld: &mut Builder) -> (usize, usize, usize) {
    let nz = out
        .node(NodeId::from_untyped(b))
        .map(super::super::expand::pd_tgl_nonzero)
        .unwrap_or(1.0);
    let t = bld.obj(
        out,
        "t",
        vec![Arg::Sym("f".into()), Arg::Sym("f".into())],
        Vec::new(),
    );
    for e in out.edges.iter_mut() {
        if e.src_node == NodeId::from_untyped(b) {
            e.src_node = NodeId::from_untyped(t);
        }
    }
    let at = out
        .nodes
        .iter()
        .position(|n| n.index == NodeId::from_untyped(b))
        .expect("tgl body");
    out.nodes[at] = Node {
        index: NodeId::from_untyped(b),
        kind: NodeKind::Object,
        name: "route".to_string(),
        args: vec![Arg::Sym("bang".into())],
        body: Vec::new(),
    };
    let x = bld.obj(out, "f", vec![Arg::Num(0.0)], Vec::new());
    let abs = bld.obj(out, "abs", Vec::new(), Vec::new());
    let gt = bld.obj(out, ">", vec![Arg::Num(0.0)], Vec::new());
    let sel = bld.obj(out, "sel", vec![Arg::Num(1.0), Arg::Num(0.0)], Vec::new());
    let off = bld.obj(out, "f", vec![Arg::Num(0.0)], Vec::new());
    let on = bld.obj(out, "f", vec![Arg::Num(nz as f64)], Vec::new());
    let mut e = |s: usize, so: OutletIdx, d: usize, di: usize| {
        out.edges.push(Edge {
            src_node: NodeId::from_untyped(s),
            src_outlet: so,
            dst_node: NodeId::from_untyped(d),
            dst_inlet: InletIdx::new(di),
        })
    };
    e(b, OutletIdx::new(0), x, 0);
    e(b, OutletIdx::new(1), t, 0);
    e(x, OutletIdx::new(0), abs, 0);
    e(abs, OutletIdx::new(0), gt, 0);
    e(gt, OutletIdx::new(0), sel, 0);
    e(sel, OutletIdx::new(0), off, 0);
    e(sel, OutletIdx::new(1), on, 0);
    e(off, OutletIdx::new(0), t, 0);
    e(on, OutletIdx::new(0), t, 0);
    // `[t f f]`'s right outlet stores x_on before its left one sends the value.
    e(t, OutletIdx::new(1), x, 1);
    (x, on, t)
}

/// Allocates the new nodes' indices, each in the GUI's nesting.
struct Builder {
    next: usize,
    nesting: Option<(u32, usize)>,
}

impl Builder {
    fn node(
        &mut self,
        out: &mut Patch,
        kind: NodeKind,
        name: &str,
        args: Vec<Arg>,
        body: Vec<String>,
    ) -> usize {
        let i = self.next;
        self.next += 1;
        out.nodes.push(Node {
            index: NodeId::from_untyped(i),
            kind,
            name: name.to_string(),
            args,
            body,
        });
        if let Some(m) = self.nesting {
            out.nesting.insert(NodeId::from_untyped(i), m);
        }
        i
    }

    fn obj(&mut self, out: &mut Patch, name: &str, args: Vec<Arg>, body: Vec<String>) -> usize {
        self.node(out, NodeKind::Object, name, args, body)
    }
}

#[cfg(test)]
#[path = "iemmeth_tests.rs"]
mod iemmeth_tests;
