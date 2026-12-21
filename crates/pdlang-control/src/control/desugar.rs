//! Patch rewrites before the schedule: cyclone binops, signal-binop `__var`s, GUI objects, value-object expansion.

use super::prims::HV_SYMATOM;
use super::{
    bng_names_empty, bus_name, cerr, expansion_mode, is_fed_gui_lib, is_list_store, is_recv_obj,
    is_send_obj, is_seq_msg, is_signal_obj, is_table_obj, is_value_obj, pd_bind_serial,
    plain_symbol, table_resolves, tgl_names_empty, Arg, Edge, HashMap, HashSet, Node, NodeKind,
    Patch, SynOrigin, TObj, TableDef, Tmpl, Warning, GUI_GEN_TAG, MIDI_IN_RECEIVERS,
};
use pdlang_front::compat::{ClassModel, GraphRules, MessageRules, RouteRules, SignalInletRule};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::{atom_float, pd_float_text};

// ---------------------------------------------------------------------------------------------
// hvcc's GUI value objects, desugared the way pd2hv builds them.
// ---------------------------------------------------------------------------------------------

/// PdParser.py `arg_index`: (class, send arg index, receive arg index) of the GUIs pd2hv
/// wires to a `send` / `receive`. The index counts the atoms after the class name (pd2hv's
/// `obj_args = line[5:]`, PdParser.py:355-357, read as `obj_args[send_index]` /
/// `obj_args[recv_index]` at PdParser.py:579-587, hvcc 6fa166d). `popmenu` is the one class whose
/// send index is above its receive index: `"popmenu": (7, 6)` (PdParser.py:575).
pub(super) const GUI_NAME_ARGS: &[(&str, usize, usize)] = &[
    ("nbx", 6, 7),
    ("vsl", 6, 7),
    ("hsl", 6, 7),
    ("vradio", 4, 5),
    ("hradio", 4, 5),
    ("bng", 4, 5),
    ("tgl", 2, 3),
    ("knob", 5, 6),
    ("popmenu", 7, 6),
];

/// The classes whose library body is `inlet -> float 0 -> outlet` (libs/pd/nbx.pd, hsl.pd,
/// vsl.pd, hradio.pd, vradio.pd, libs/else/knob.pd, and libs/else/popmenu.pd, a
/// byte-identical copy of knob.pd at hvcc 6fa166d).
pub(super) const GUI_FLOAT_LIBS: &[&str] =
    &["nbx", "hsl", "vsl", "hradio", "vradio", "knob", "popmenu"];

/// The GUI classes lowered in hvcc mode only. In libpd / pdlang mode `popmenu` is ELSE's compiled
/// object, not an abstraction: it keeps its "not lowered" refusal there.
const GUI_HVCC_ONLY: &[&str] = &["popmenu"];

/// One GUI name as pd2hv reads it: the "no name" token (`empty` for an IEM GUI, `-` for a
/// floatatom) -> `Ok(None)`; a plain symbol -> `Ok(Some)`; anything pdlang does not prove (a
/// number, `$`, a backslash, a quote, a space, a missing atom) -> `Err(())`.
fn gui_name(a: Option<&str>, none: &str) -> Result<Option<String>, ()> {
    match a {
        Some(t) if t == none => Ok(None),
        Some(t) if plain_symbol(t) && t.parse::<f64>().is_err() => Ok(Some(t.to_string())),
        _ => Err(()),
    }
}

/// hvcc's handling of a MESSAGE into a cyclone bitwise abstraction
/// (`bitand~` `bitor~` `bitxor~` `bitnot~`, libs/cyclone/*.pd: `inlet~` -> `__bit_*~f` only). Its
/// generated C builds such a message and sends it nowhere (test-bit-and's `mode $1`), so the edge is dropped. A
/// message box or an
/// unnamed radio (`vradio` / `hradio`, every name `empty`) whose EVERY outgoing edge led only to
/// such dropped edges then has no effect at all and is removed with its incoming edges, repeatedly
/// (test-bit-and's `1` -> `vradio` -> `mode $1`). A patch without such an edge is returned unchanged.
pub fn drop_cyclone_bitwise_messages(patch: &Patch) -> Patch {
    let is_sig = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(is_signal_obj)
            .unwrap_or(false)
    };
    let into_bitwise = |e: &Edge| {
        patch
            .node(e.dst_node)
            .map(|d| {
                d.kind == NodeKind::Object && crate::cyclone_classes::is_cyclone_bitwise(&d.name)
            })
            .unwrap_or(false)
            && !is_sig(e.src_node.untyped())
    };
    if !patch.edges.iter().any(into_bitwise) {
        return patch.clone();
    }
    let pure = |n: &Node| match (n.kind, n.name.as_str()) {
        (NodeKind::Placeholder, "msg") => true,
        (NodeKind::Object, "vradio" | "hradio") => n.args.iter().all(|a| match a {
            Arg::Sym(s) => s == "empty" || s.starts_with('#'),
            _ => true,
        }),
        _ => false,
    };
    let mut p = patch.clone();
    p.edges.retain(|e| !into_bitwise(e));
    // Nodes that lost an outgoing edge; a pure one left with none is removed (with its inputs).
    let mut lost: Vec<usize> = patch
        .edges
        .iter()
        .filter(|e| into_bitwise(e))
        .map(|e| e.src_node.untyped())
        .collect();
    while let Some(i) = lost.pop() {
        let Some(n) = p.node(NodeId::from_untyped(i)).cloned() else {
            continue;
        };
        if !pure(&n)
            || p.edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(i))
        {
            continue;
        }
        lost.extend(
            p.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(i))
                .map(|e| e.src_node.untyped()),
        );
        p.edges.retain(|e| e.dst_node != NodeId::from_untyped(i));
        p.nodes.retain(|x| x.index != NodeId::from_untyped(i));
    }
    p
}

/// Batch 19 ba29 bo29 bx29 bn23: a connection into an inlet, or out of an outlet,
/// that a cyclone bitwise abstraction does not have. A graph (an abstraction instance) has exactly the inlets and outlets
/// its `[inlet~]` / `[outlet~]` objects declare (BN19 BN20): `bitand~` `bitor~` `bitxor~` have two inlets (0, 1), `bitnot~`
/// one (BN17 BN18), all one outlet. hv2ir's `add_connection` raises `connects to out-of-range let` on any connection beyond
/// them, a signal or a control one, whether or not the object reaches the `dac~` (BN21 BN22), so hvcc rejects the patch;
/// pdlang refuses it too. Run BEFORE [`drop_cyclone_bitwise_messages`] (which would drop a control edge silently).
pub fn check_cyclone_bitwise_lets(patch: &Patch) -> Result<(), Diag> {
    let bitwise = |i: usize| {
        patch.node(NodeId::from_untyped(i)).filter(|n| {
            n.kind == NodeKind::Object && crate::cyclone_classes::is_cyclone_bitwise(&n.name)
        })
    };
    for e in &patch.edges {
        if let Some(d) = bitwise(e.dst_node.untyped()) {
            let n_in = if d.name.strip_prefix("cyclone/").unwrap_or(&d.name) == "bitnot~" {
                1
            } else {
                2
            };
            if e.dst_inlet >= InletIdx::new(n_in) {
                return Err(diag!(
                    "`{}` (node {}) has no inlet {}: node {} is connected to it, but hvcc's libs/cyclone/{}.pd has {} inlet{} \
                     (0{}) and hv2ir rejects a connection into an out-of-range let",
                    d.name,
                    d.index,
                    e.dst_inlet,
                    e.src_node,
                    d.name.strip_prefix("cyclone/").unwrap_or(&d.name),
                    n_in,
                    if n_in == 1 { "" } else { "s" },
                    if n_in == 1 { "" } else { ", 1" },
                ).at_node(d.index, &d.name).code(Code::HvccPort));
            }
        }
        if let Some(s) = bitwise(e.src_node.untyped()) {
            if e.src_outlet >= OutletIdx::new(1) {
                return Err(diag!(
                    "`{}` (node {}) has no outlet {}: it is connected to node {}, but hvcc's libs/cyclone/{}.pd has 1 outlet \
                     (0) and hv2ir rejects a connection from an out-of-range let",
                    s.name,
                    s.index,
                    e.src_outlet,
                    e.dst_node,
                    s.name.strip_prefix("cyclone/").unwrap_or(&s.name),
                ).at_node(s.index, &s.name).code(Code::HvccPort));
            }
        }
    }
    Ok(())
}

/// hvcc's C for pw33,: a connection into
/// an inlet >= 2 of a `pow~`, or out of an outlet >= 1, hits hv2ir's `connects to out-of-range let` (a heavy `pow` has two
/// inlets and one outlet; quotes92 BN22 for the check itself), so hvcc rejects the patch; pdlang refuses it too. Only
/// `pow~` is checked here: master compiles the same connection on the other vanilla binops (`+~` ... `min~`, probe pw34), a
/// parity gap a caller may widen by passing more names.
pub fn check_pow_lets(patch: &Patch) -> Result<(), Diag> {
    let pow = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .filter(|n| n.kind == NodeKind::Object && n.name == "pow~")
    };
    for e in &patch.edges {
        if let Some(d) = pow(e.dst_node.untyped()) {
            if e.dst_inlet >= InletIdx::new(2) {
                return Err(diag!(
                    "`pow~` (node {}) has no inlet {}: node {} is connected to it, but a heavy `pow` has 2 inlets (0, 1) and \
                     hv2ir rejects a connection into an out-of-range let",
                    d.index, e.dst_inlet, e.src_node
                ).at_node(d.index, "pow~").code(Code::HvccPort));
            }
        }
        if let Some(s) = pow(e.src_node.untyped()) {
            if e.src_outlet >= OutletIdx::new(1) {
                return Err(diag!(
                    "`pow~` (node {}) has no outlet {}: it is connected to node {}, but a heavy `pow` has 1 outlet (0) and \
                     hv2ir rejects a connection from an out-of-range let",
                    s.index, e.src_outlet, e.dst_node
                ).at_node(s.index, "pow~").code(Code::HvccPort));
            }
        }
    }
    Ok(())
}

/// pd2hv resolves `else/knob` and `else/popmenu` through its sub-directory rule to libs/else/knob.pd and
/// libs/else/popmenu.pd, the SAME files a plain `knob` / `popmenu` resolves to, with the same GUI send / receive
/// argument indices (PdParser.py:573-576 at hvcc 6fa166d): the box is a `knob` / `popmenu`.
/// `else/knob` is renamed in every mode, `else/popmenu` in hvcc mode only (in libpd / pdlang mode it is ELSE's
/// compiled object and keeps its own refusal, [`GUI_HVCC_ONLY`]). Renamed before every other rewrite; a patch
/// without one is returned unchanged. In libpd / pdlang mode the result then goes through [`pd_class_aliases`]
/// (vanilla Pd's class aliases, the bare iemgui boxes and the bare `sel` / `select` / `route` / `unpack`); hvcc mode
/// is unchanged.
pub fn else_knob_as_knob(patch: &Patch) -> Patch {
    let p = else_knob_rename(patch);
    if patch.compat.rules().class_model() == ClassModel::Pd {
        pd_class_aliases(&lib_prefix_rename(&p))
    } else {
        p
    }
}

/// The class a box spelled `cyclone/<class>` stands for in libpd / pdlang mode: `<class>` when it is a lowered C
/// external ([`is_lowered_external`]), as a patch set that spells its cyclone boxes with the library prefix means it.
/// Any other `cyclone/<x>` (`cyclone/zl`, an abstraction of hvcc's `libs/cyclone` such as `cyclone/sinx~`) is `None`:
/// it keeps the name as written. Nor is a cyclone signal class pdlang lowers itself
/// (`cyclone_classes::is_cyclone_signal_class`, `cyclone/tanh~`): Pd finds the external for the bare name only, so
/// with an `--ext-path` descriptor of `tanh~` (ELSE's) a bare `tanh~` is that external and `cyclone/tanh~` keeps
/// cyclone's kernel, in one patch too.
///
/// Any other library prefix, `<lib>/<class>` (`else/order`, [`super::ext::lib_prefixed_class`]), stands for `<class>`
/// when that is a lowered C external whose descriptor's library is `<lib>` ([`super::ExtClass::library_name`]): Pd
/// loads the box from the library's folder and the class takes the longer name too (src/m_class.c:467-478 at
/// f009fd8d). `else/order` with ELSE's `order` descriptor is `order`; with a descriptor of another library it keeps
/// the name as written.
pub fn lib_prefixed_external(class: &str) -> Option<&str> {
    if let Some(c) = class.strip_prefix("cyclone/") {
        return Some(c)
            .filter(|c| super::is_lowered_external(c))
            .filter(|_| !crate::cyclone_classes::is_cyclone_signal_class(class));
    }
    let (lib, c) = super::ext::lib_prefixed_class(class)?;
    Some(c)
        .filter(|c| super::is_lowered_external(c))
        .filter(|c| super::ext::ext_class(c).is_some_and(|d| d.library_name() == lib))
}

/// [`lib_prefixed_external`] under the name the control layer exports it by.
pub use self::lib_prefixed_external as cyclone_prefixed_external;

/// libpd / pdlang mode: every object box `<lib>/<class>` that stands for a lowered `<class>` takes the name `<class>`
/// ([`lib_prefixed_external`]); creation arguments and connections stay. A patch without one is returned unchanged.
fn lib_prefix_rename(patch: &Patch) -> Patch {
    let renamed = |n: &Node| -> Option<String> {
        if n.kind != NodeKind::Object {
            return None;
        }
        lib_prefixed_external(&n.name).map(str::to_string)
    };
    if !patch.nodes.iter().any(|n| renamed(n).is_some()) {
        return patch.clone();
    }
    let mut p = patch.clone();
    for n in p.nodes.iter_mut() {
        if let Some(to) = renamed(n) {
            n.name = to;
        }
    }
    p
}

fn else_knob_rename(patch: &Patch) -> Patch {
    let hv = patch.compat.rules().class_model() == ClassModel::Hvcc;
    let rename = |n: &Node| -> Option<&'static str> {
        if n.kind != NodeKind::Object {
            return None;
        }
        match n.name.as_str() {
            "else/knob" => Some("knob"),
            "else/popmenu" if hv => Some("popmenu"),
            _ => None,
        }
    };
    if !patch.nodes.iter().any(|n| rename(n).is_some()) {
        return patch.clone();
    }
    let mut p = patch.clone();
    for n in p.nodes.iter_mut() {
        if let Some(to) = rename(n) {
            n.name = to.to_string();
        }
    }
    p
}

/// Vanilla Pd's class aliases: `class_addcreator` makes each name create the same object as its target, from the
/// same creation arguments (Pd 0.56-5, pure-data f009fd8d): `toggle` (src/g_toggle.c:381), `hslider` / `vslider`
/// (src/g_slider.c:769-771; `slider_new` makes a name starting with 'v' vertical), `my_canvas` (src/g_mycanvas.c:338),
/// `my_numbox` (src/g_numbox.c:761), `rdb` / `radiobut` / `radiobutton` (src/g_radio.c:686-690: `radio_new`, horizontal
/// since the name does not start with 'v') and `fswap` (src/x_connective.c). `page` (src/g_canvas.c:2188:
/// `subcanvas_new`, like `pd`) is read as `pd` where it closes a sub-canvas (`pdtree::pd_page_restores`); a lone `page`
/// box, an empty sub-canvas, keeps its refusal like a lone `pd` one. `hdl` / `vdl` are not here: `dial_new` sets the
/// radio's `x_compat`, which changes what it sends; they are lowered as dials ([`dial`]).
pub(crate) const PD_CLASS_ALIASES: &[(&str, &str)] = &[
    ("toggle", "tgl"),
    ("hslider", "hsl"),
    ("vslider", "vsl"),
    ("my_canvas", "cnv"),
    ("my_numbox", "nbx"),
    ("rdb", "hradio"),
    ("radiobut", "hradio"),
    ("radiobutton", "hradio"),
    ("fswap", "swap"),
];

/// The record an iemgui box with no creation arguments stands for: each `*_new` takes its defaults when the argument
/// count is not the saved record's (the `argc` branches of `toggle_new` src/g_toggle.c:326-366, `slider_new`
/// src/g_slider.c:672-760, `my_numbox_new` src/g_numbox.c:675-750, `radio_donew` src/g_radio.c:596-670), and this is
/// that state as a saved record: no send / receive / label name (`empty`), the init flag clear, a `tgl`'s nonzero
/// value 1, a slider's range 0..127 (linear), an `nbx`'s range -1e+37..1e+37, a radio's 8 cells. The size, label
/// position, font and colour fields are drawing state the lowering does not read.
pub(crate) const PD_BARE_IEMGUI: &[(&str, &str)] = &[
    (
        "tgl",
        "15 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 1",
    ),
    (
        "hsl",
        "128 15 0 127 0 0 empty empty empty -2 -8 0 10 #fcfcfc #000000 #000000 0 1",
    ),
    (
        "vsl",
        "15 128 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1",
    ),
    (
        "nbx",
        "5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256",
    ),
    (
        "hradio",
        "15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
    ),
    (
        "vradio",
        "15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
    ),
    // The old dials share the radio's constructor (`radio_donew`, change flag 1 by default).
    (
        "hdl",
        "15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
    ),
    (
        "vdl",
        "15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0",
    ),
];

/// The creation arguments a control box with none stands for in libpd / pdlang mode (Pd 0.56-5, src/x_connective.c):
/// `select_new` (:456-464) and `route_new` (:648-659) make a box with no argument a one-case box over the float 0 (its
/// float right inlet sets the compared value), and `unpack_new` (:879-891) makes a bare `unpack` two float outlets.
/// Pd posts nothing for any of them. hvcc mode keeps hvcc's refusal of each (`expand.rs`).
pub(crate) const PD_BARE_CONTROL: &[(&str, &str)] = &[
    ("sel", "0"),
    ("select", "0"),
    ("route", "0"),
    ("unpack", "0 0"),
];

/// The cases a `sel` / `select` box of 2 or more arguments, or a `route` box, holds in libpd / pdlang mode when its
/// arguments mix floats and symbols (Pd 0.56-5, src/x_connective.c `select_new` :456-499, `route_new` :648-678):
/// the box takes its first argument's type and reads every case as that type, `atom_getfloatarg` (a symbol is 0) or
/// `atom_getsymbolarg` (a float is the empty symbol). `None` when nothing changes: another class, one `sel`
/// argument (Pd's one-case `select` keeps its argument's own type), arguments of one type, or a symbol argument
/// holding a `$` (its type is known only once it is substituted).
pub(crate) fn pd_typed_cases(class: &str, args: &[Arg]) -> Option<Vec<Arg>> {
    let min = match class {
        "sel" | "select" => 2,
        "route" => 1,
        _ => return None,
    };
    if args.len() < min
        || args
            .iter()
            .any(|a| matches!(a, Arg::Sym(s) if s.contains('$')))
    {
        return None;
    }
    let float_box = matches!(args.first(), Some(Arg::Num(_)));
    let mixed = args.iter().any(|a| matches!(a, Arg::Num(_)) != float_box);
    if !mixed {
        return None;
    }
    Some(
        args.iter()
            .map(|a| match a {
                Arg::Sym(_) if float_box => Arg::Num(0.0),
                Arg::Num(_) if !float_box => Arg::Sym(String::new()),
                a => a.clone(),
            })
            .collect(),
    )
}

/// The static loadbang schedule's refusal of an `hdl` / `vdl` box, in every mode: hvcc mode never lowers one, and a
/// libpd / pdlang mode box left there is one [`dial::lower_pd_dials`] does not lower (its record, its names or its
/// cells; the refusal does not say which).
pub(crate) const HDL_VDL_REFUSAL: &str = "is vanilla Pd's old dial (`dial_new`, src/g_radio.c: a radio with `x_compat` \
     set, which sends an (index, 1) list, after an (old index, 0) list when the index changes, where `hradio` / \
     `vradio` send a float); pdlang does not lower it";

pub(crate) mod canvasmeth;

pub(crate) mod dial;

pub(crate) mod iemmeth;

pub(crate) mod savestate;

pub(crate) mod sigset;

pub(crate) mod trace;

/// libpd / pdlang mode: every box of a vanilla Pd alias ([`PD_CLASS_ALIASES`]) takes its target's class name, and an
/// iemgui box with no creation arguments (`tgl` `hsl` `vsl` `nbx` `hradio` `vradio` `hdl` `vdl`, after the renaming) takes the
/// record of Pd's defaults ([`PD_BARE_IEMGUI`]), and a `sel` / `select` / `route` / `unpack` with none takes the
/// arguments Pd gives it ([`PD_BARE_CONTROL`]), and one whose arguments mix floats and symbols takes them typed by its
/// first ([`pd_typed_cases`]), so every later rewrite sees the box Pd creates. A patch without one is returned
/// unchanged.
pub(crate) fn pd_class_aliases(patch: &Patch) -> Patch {
    // `samplerate~` is a control object: renamed before any pass takes its `~` for a signal object, with the
    // canvas factor of the `block~` / `switch~` boxes around it (samplerate.rs).
    if super::samplerate::has_raw_samplerate(patch) {
        return pd_class_aliases(&super::samplerate::lower_pd_samplerate(patch));
    }
    let target = |n: &Node| -> Option<&'static str> {
        if n.kind != NodeKind::Object {
            return None;
        }
        PD_CLASS_ALIASES
            .iter()
            .find(|(a, _)| *a == n.name)
            .map(|(_, t)| *t)
    };
    let bare = |name: &str, n: &Node| -> Option<&'static str> {
        if n.kind != NodeKind::Object || !n.args.is_empty() {
            return None;
        }
        PD_BARE_IEMGUI
            .iter()
            .chain(PD_BARE_CONTROL)
            .find(|(c, _)| *c == name)
            .map(|(_, r)| *r)
    };
    let typed = |name: &str, n: &Node| -> Option<Vec<Arg>> {
        if n.kind != NodeKind::Object {
            return None;
        }
        pd_typed_cases(name, &n.args)
    };
    let touched =
        |n: &Node| target(n).is_some() || bare(&n.name, n).is_some() || typed(&n.name, n).is_some();
    if !patch.nodes.iter().any(touched) {
        return patch.clone();
    }
    let mut p = patch.clone();
    for n in p.nodes.iter_mut() {
        if let Some(t) = target(n) {
            n.name = t.to_string();
        }
        if let Some(args) = typed(&n.name.clone(), n) {
            n.args = args;
        }
        if let Some(rec) = bare(&n.name.clone(), n) {
            n.args = rec
                .split(' ')
                .map(|t| match t.parse::<f64>() {
                    Ok(v) => Arg::Num(v),
                    Err(_) => Arg::Sym(t.to_string()),
                })
                .collect();
        }
    }
    p
}

/// The nesting serial a box the desugaring adds starts from: one past every serial in `patch` (the file objects' and
/// any an earlier rewrite added), so `after + index` orders the added boxes after all of them, among themselves by
/// node index. Computed from the patch rather than a wide constant, so it fits a 32-bit `usize`.
fn after_file_serial(patch: &Patch) -> usize {
    patch
        .nesting
        .values()
        .map(|&(_, s)| s + 1)
        .max()
        .unwrap_or(0)
}

/// Its MIDI half: a message box's `;` remote messages to one of hvcc's 8 MIDI input receiver names,
/// as pd2hv builds them: each remote part becomes a new message box (the part's
/// atoms) -> a new `[s <receiver>]`, and every connection into the ORIGINAL box's inlet 0 is copied, from its source's
/// OUTLET 0, into the new box's inlet 0, after all the patch's own connections (they fire after them: RV22). The
/// original box keeps its local message. Only a box whose remote parts ALL name a MIDI input receiver with a
/// non-empty message and whose local part is not empty is rewritten (every other `;` shape is unchanged: the queue
/// keeps QUEUE_REMOTE_REFUSAL for it); a patch without one is returned unchanged. Run by `build_queue` only.
pub(crate) fn lower_midi_remote_sends(patch: &Patch) -> Patch {
    // (local tokens, [(receiver, raw message tokens)]) of a box that qualifies.
    type Parts = (Vec<String>, Vec<(String, Vec<String>)>);
    let parts = |n: &Node| -> Option<Parts> {
        if !super::msg::is_seq_msg_in(patch.compat, n) {
            return None;
        }
        let sp = super::msg::split_msg_in(patch.compat, n).ok()?;
        if sp.remote.is_empty() || sp.local.is_empty() {
            return None;
        }
        if n.body.iter().any(|t| t.contains("\\;") && t != "\\;") {
            return None;
        }
        let mut groups = n.body.split(|t| t == "\\;");
        let local: Vec<String> = groups.next()?.to_vec();
        let mut rem = Vec::new();
        for g in groups {
            let (r, m) = g.split_first()?;
            if !MIDI_IN_RECEIVERS.contains(&r.as_str()) || m.is_empty() {
                return None;
            }
            rem.push((r.clone(), m.to_vec()));
        }
        // The raw split must agree with split_msg's (the same receivers, in order).
        let names: Vec<&String> = rem.iter().map(|(r, _)| r).collect();
        let want: Vec<&String> = sp.remote.iter().map(|(r, _)| r).collect();
        if local.is_empty() || names != want {
            return None;
        }
        Some((local, rem))
    };
    if !patch.nodes.iter().any(|n| parts(n).is_some()) {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .max()
        .unwrap_or(0)
        + 1;
    let after = after_file_serial(patch);
    let mut extra_edges = Vec::new();
    for k in 0..patch.nodes.len() {
        let n = &patch.nodes[k];
        let (local, rem) = match parts(n) {
            Some(v) => v,
            None => continue,
        };
        p.nodes[k].body = local;
        let ups: Vec<usize> = patch
            .edges
            .iter()
            .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
            .map(|e| e.src_node.untyped())
            .collect();
        let nest = patch.nesting.get(&n.index).cloned();
        for (r, m) in rem {
            let (mi, si) = (next, next + 1);
            next += 2;
            p.nodes.push(Node {
                index: NodeId::from_untyped(mi),
                kind: NodeKind::Placeholder,
                name: "msg".to_string(),
                args: Vec::new(),
                body: m,
            });
            p.nodes.push(Node {
                index: NodeId::from_untyped(si),
                kind: NodeKind::Object,
                name: "s".to_string(),
                args: vec![Arg::Sym(r)],
                body: Vec::new(),
            });
            if let Some((d, _)) = nest {
                // After every file object (a send has no priority; only a receive's position is read).
                p.nesting.insert(NodeId::from_untyped(mi), (d, after + mi));
                p.nesting.insert(NodeId::from_untyped(si), (d, after + si));
            }
            for &u in &ups {
                extra_edges.push(Edge {
                    src_node: NodeId::from_untyped(u),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(mi),
                    dst_inlet: InletIdx::new(0),
                });
            }
            extra_edges.push(Edge {
                src_node: NodeId::from_untyped(mi),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(si),
                dst_inlet: InletIdx::new(0),
            });
        }
    }
    p.edges.extend(extra_edges);
    p
}

/// The signal-only inlets of hvcc's plain-PdGraph filter abstractions (pd2hv loads
/// them as plain PdGraphs, quotes12 F01 / quotes82 P23): every inlet of `rpole~` `rzero~` `rzero_rev~` (2) and
/// `cpole~` `czero~` `czero_rev~` (4), and `bp~`'s inlet 0 (P01). Each is a plain `[inlet~]`.
/// -> the number of such inlets, counted from inlet 0 (0 = the object has none).
fn plain_signal_inlets(n: &Node) -> usize {
    if n.kind != NodeKind::Object {
        return 0;
    }
    match n.name.as_str() {
        "rpole~" | "rzero~" | "rzero_rev~" => 2,
        "cpole~" | "czero~" | "czero_rev~" => 4,
        "bp~" => 1,
        // env~.pd's only inlet is a plain [inlet~].
        "env~" => 1,
        // samphold~.pd's two inlets,
        // vd~.pd's / delread4~.pd's one, and vcf~.pd's `inlet~ in` / `inlet~ f` (its inlet 2 is `inlet q`).
        "samphold~" | "vcf~" => 2,
        "vd~" | "delread4~" => 1,
        _ => 0,
    }
}

/// The objects whose control-only plain `[inlet~]` is lowered as hvcc's ZERO buffer by an
/// inserted `sig~ 0` (quotes86 DL09-DL11: an inlet fed only by a message keeps its inner connections, which read
/// zero). For `vcf~`'s inlet 1 this differs from an UNCONNECTED inlet, whose binop chain hv2ir removes (DL12, DL26);
/// for the others the two give the same numbers (DL14-DL17, DL20, DL28), and the zero source is the same.
fn zero_buffer_inlet(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "samphold~" | "vd~" | "delread4~" | "vcf~")
}

/// A CONTROL message into a plain `[inlet~]` of those abstractions goes nowhere in
/// hvcc: the graph inlet forwards a message only along its control outlet connections (F20 / quotes82 P28), and a
/// plain `[inlet~]`'s inner connections are signal connections (F41), so the inner object reads the inlet's signal
/// (the ZERO buffer when no signal is connected, F22). The edge is dropped, with the message chain that only fed it
/// (as [`drop_cyclone_bitwise_messages`]), and one warning per object names what is ignored: for `rzero~`
/// `rzero_rev~` `czero~` `czero_rev~` pd2hv's own warning text (P23); for `rpole~` `cpole~` `bp~` (where pd2hv
/// prints none) the same cause in pdlang's words. A source with a control outlet (`snapshot~` `threshold~` `env~`)
/// sends messages too. An edge into an inlet the object does not have is kept (its refusal is unchanged). A patch
/// without such an edge is returned unchanged, with no warning. The warnings are `pdlang: warning:` lines
/// ([`drop_plain_inlet_messages_named`]'s).
pub fn drop_plain_inlet_messages(patch: &Patch) -> (Patch, Vec<String>) {
    let (p, w) = drop_plain_inlet_messages_named(patch);
    (p, w.iter().map(Warning::line).collect())
}

/// [`drop_plain_inlet_messages`] with `ignored-signal-message` warnings.
pub fn drop_plain_inlet_messages_named(patch: &Patch) -> (Patch, Vec<Warning>) {
    // libpd / pdlang mode: a signal into the float inlet of a signal binop with an argument is dropped first, as Pd's
    // DSP sort ignores it ([`pd_drop_sig_into_float_inlets`]), and so is a signal into `r~` / `catch~`
    // ([`pd_drop_sig_into_bus_receives`]); then the methods of a filter's left inlet get their
    // carriers ([`pd_sigmeth_inlets`]), after a message a filter's float inlet has no method for becomes Pd's post
    // ([`pd_filter_inlet_wrong`]) and a receive that mixes `clear` and floats is followed to its `clear` boxes
    // ([`pd_mixed_clear_receives`]); the drops below then remove only what Pd ignores (a float beside a signal).
    // Before all of them, a load-time `set` of an `r~` / `throw~` becomes the box's name and a message a signal bus
    // box has no method for becomes Pd's post ([`sigset::pd_sig_bus_messages`]).
    let lifted;
    let (patch, mut warns) = if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
        let (bus, mut w) = sigset::pd_sig_bus_messages(patch);
        let (p, mut w1) = pd_drop_sig_into_float_inlets(&bus);
        w.append(&mut w1);
        let (p, mut w1) = pd_drop_sig_into_bus_receives(&p);
        w.append(&mut w1);
        let p = pd_mixed_clear_receives(&pd_filter_inlet_wrong(&p));
        lifted = pd_sigmeth_inlets(&p);
        (&lifted, w)
    } else {
        (patch, Vec::new())
    };
    // In libpd / pdlang mode the six raw filters' control edges are Pd's scalar
    // inlets ([`pd_filter_scalar_inlets`]), so none of them reaches the hvcc drop below.
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && patch.nodes.iter().any(|n| pd_scalar_filter(n).is_some())
    {
        let (p, mut w1) = pd_filter_scalar_inlets(patch);
        let (q, mut w2) = drop_plain_inlet_messages_hvcc(&p);
        warns.append(&mut w1);
        warns.append(&mut w2);
        return (q, warns);
    }
    let (q, mut w2) = drop_plain_inlet_messages_hvcc(patch);
    warns.append(&mut w2);
    (q, warns)
}

/// The vanilla signal binops whose creation argument makes their right inlet a float inlet (Pd 0.56-5,
/// `src/d_arithmetic.c`: `plus_new` ... `pow_tilde_new` build the scalar class, with `floatinlet_new`, whenever
/// `argc` is not 0, a symbol argument included; without an argument the right inlet is a signal inlet).
fn pd_scalar_binop(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && !n.args.is_empty()
        && matches!(
            n.name.as_str(),
            "+~" | "-~" | "*~" | "/~" | "max~" | "min~" | "log~" | "pow~"
        )
}

/// libpd / pdlang mode: a signal connection into the right inlet of a [`pd_scalar_binop`] (`[pow~ 2]` with a signal
/// into inlet 1). Pd keeps the connection in the canvas, but its DSP sort finds no signal inlet of that number and
/// ignores it, posting "audio signal outlet connected to nonsignal inlet (ignored)" (`ugen_connect`,
/// `src/d_ugen.c:804-813` at f009fd8d), so the binop reads its argument (or the floats sent to that inlet). Each such
/// edge is dropped, with one `dropped-connection` warning per edge; control edges into the inlet are kept. Every other
/// patch, and hvcc mode, is returned unchanged.
fn pd_drop_sig_into_float_inlets(patch: &Patch) -> (Patch, Vec<Warning>) {
    let is_drop = |e: &Edge| {
        e.dst_inlet == InletIdx::new(1)
            && patch.node(e.dst_node).is_some_and(pd_scalar_binop)
            && !super::build_queue::pd_ctl_edge(patch, e)
    };
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || !patch.edges.iter().any(is_drop)
    {
        return (patch.clone(), Vec::new());
    }
    let mut warns = Vec::new();
    for e in patch.edges.iter().filter(|e| is_drop(e)) {
        let d = patch.node(e.dst_node).expect("edge target exists");
        let s = patch
            .node(e.src_node)
            .map(|n| n.name.as_str())
            .unwrap_or("");
        warns.push(Warning::of(super::warn::DROPPED_CONNECTION, cerr::<Diag>(d,
                &format!(
                    "the signal connection from `{}` (node {}) outlet {} into inlet {} is dropped, as vanilla Pd \
                     ignores it (\"audio signal outlet connected to nonsignal inlet (ignored)\"): the creation \
                     argument makes inlet {} of `{}` a float inlet",
                    s, e.src_node, e.src_outlet, e.dst_inlet, e.dst_inlet, d.name
                ),
            ),
        ));
    }
    let mut p = patch.clone();
    p.edges.retain(|e| !is_drop(e));
    (p, warns)
}

/// libpd / pdlang mode: a signal connection into the inlet of an `r~` / `receive~` / `catch~`. Their only inlet is a
/// message inlet (`r~`'s `set`, `catch~`'s `channels`: `src/d_global.c` 223-230, 315-320 at f009fd8d), so Pd's DSP
/// sort ignores the connection, posting "audio signal outlet connected to nonsignal inlet (ignored)" (`ugen_connect`,
/// `src/d_ugen.c:804-813`), and the box reads its bus alone. Each such edge (from a signal outlet: not a control
/// outlet, `pd_ctl_edge`, nor `env~`'s) is dropped, with one `dropped-connection` warning per edge; a message into
/// the box is kept, for [`sigset::pd_sig_bus_messages`]' lowering or refusal. Every other patch, and hvcc mode (whose
/// lowering refuses the edge), is returned unchanged.
fn pd_drop_sig_into_bus_receives(patch: &Patch) -> (Patch, Vec<Warning>) {
    let is_drop = |e: &Edge| {
        patch.node(e.dst_node).is_some_and(|d| {
            d.kind == NodeKind::Object && matches!(d.name.as_str(), "r~" | "receive~" | "catch~")
        }) && patch
            .node(e.src_node)
            .is_some_and(|s| crate::pdparse::sig_src_node(s) && !super::params::pd_sigctl_src(s))
            && !super::build_queue::pd_ctl_edge(patch, e)
    };
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || !patch.edges.iter().any(is_drop)
    {
        return (patch.clone(), Vec::new());
    }
    let mut warns = Vec::new();
    for e in patch.edges.iter().filter(|e| is_drop(e)) {
        let d = patch.node(e.dst_node).expect("edge target exists");
        let s = patch
            .node(e.src_node)
            .map(|n| n.name.as_str())
            .unwrap_or("");
        warns.push(Warning::of(super::warn::DROPPED_CONNECTION, cerr::<Diag>(d,
                &format!(
                    "the signal connection from `{}` (node {}) outlet {} into inlet {} is dropped, as vanilla Pd \
                     ignores it (\"audio signal outlet connected to nonsignal inlet (ignored)\"): `{}` has no \
                     signal inlet and reads only its bus",
                    s, e.src_node, e.src_outlet, e.dst_inlet, d.name
                ),
            ),
        ));
    }
    let mut p = patch.clone();
    p.edges.retain(|e| !is_drop(e));
    (p, warns)
}

/// The `body` of a carrier `sig~` that [`pd_sigmeth_inlets`] adds (an object's `body` is otherwise empty): it tells
/// the carrier from a user's `sig~` wherever its edge into a filter is read.
pub(crate) const SIGMETH_TAG: &str = "__sigmeth";

/// The `body` of the `__switchcase` [`expand_values`] makes for a `sel` / `select` / `route` box of the patch (not
/// one inside another class's expansion, such as `change`'s `route bang set`): it tells that box's switchcase from
/// the others wherever a message box's targets are read (`sim::pd_sym_case_switch`).
pub(crate) const USER_CASES_TAG: &str = "__usercases";

/// libpd / pdlang mode: the left-inlet methods of a signal filter that pdlang lowers (Pd 0.56-5): `set` and
/// `clear` of `rpole~` `rzero~` `rzero_rev~` (`src/d_filter.c` 643 715 788) and `cpole~` `czero~` `czero_rev~`
/// (881 971 1063), `samphold~`'s `set` and `reset` (570 572), `bp~`'s `ft1` / `ft2` and `clear` (370 372 373),
/// `vcf~`'s `ft1` and `clear` (`src/d_osc.c` 362 357), `hip~`'s `ft1` and `clear` (`src/d_filter.c` 134 136), `lop~`'s `clear` (239), and the
/// `ft1` (the phase) of `osc~` and `phasor~` (`src/d_osc.c` 284 132), and `fexpr~`'s `stop`, `start`, `clear` and
/// `set` (`src/x_vexp_if.c` 657 665 686 788; its inlet count is its largest `$x`, [`fexpr_meth_box`] the boxes
/// lowered; its carriers are the two shared ones, and one more per distinct `clear x#` / `clear y#` / `set` method,
/// [`SigMethRole::FxAct`]). Each is (the class's Pd inlets, its carriers, the method names).
fn sigmeth_class(n: &Node) -> Option<(usize, usize, &'static [&'static str])> {
    if n.kind != NodeKind::Object {
        return None;
    }
    Some(match n.name.as_str() {
        "rpole~" | "rzero~" | "rzero_rev~" => (2, 2, &["set", "clear"]),
        "cpole~" | "czero~" | "czero_rev~" => (4, 3, &["set", "clear"]),
        "samphold~" => (2, 4, &["set", "reset"]),
        "bp~" => (3, 3, &["ft1", "ft2", "clear"]),
        "vcf~" => (3, 2, &["ft1", "clear"]),
        "hip~" => (2, 2, &["ft1", "clear"]),
        "lop~" => (2, 1, &["clear"]),
        "osc~" | "phasor~" => (2, 0, &["ft1"]),
        "threshold~" => (2, 0, &["ft1", "set"]),
        "biquad~" => (1, 3, &["set", "clear"]),
        "slop~" => (6, 2, &["set"]),
        "noise~" => (1, 2, &["seed"]),
        "fexpr~" => (
            pdlang_front::expr::boxes::pd_fexpr_box(n).ok()?.inlets,
            2,
            &["stop", "start", "clear", "set"],
        ),
        _ => return None,
    })
}

/// The method message box `n` sends into the left inlet of `fexpr~` node `fx` when pdlang lowers it there
/// (`expr::boxes::pd_fexpr_meth`'s `Ok`: one constant `stop`, `start`, `clear [x# | y#]` or `set ...` message).
/// Every other message into an `fexpr~` stays refused (`expr::boxes::FEXPR_PD_MESSAGE_REFUSAL`, or
/// `FEXPR_PD_METHOD_REFUSAL` for a method Pd only posts about).
pub(crate) use pdlang_front::expr::boxes::FexprMeth;

pub(crate) fn fexpr_meth_box(n: &Node, fx: &Node) -> Option<FexprMeth> {
    pdlang_front::expr::boxes::pd_fexpr_meth(n, fx)?.ok()
}

/// Whether `fexpr~` method `m` gets a carrier of its own (`SigMethRole::FxAct`): every method but `stop`, `start`,
/// bare `clear` (the shared `FxStop` / `FxClear`) and a bare `set` (nothing to do).
pub(crate) fn fexpr_act(m: &FexprMeth) -> bool {
    !matches!(
        m,
        FexprMeth::Stop | FexprMeth::Start | FexprMeth::Clear | FexprMeth::Nop
    )
}

/// What a carrier [`pd_sigmeth_inlets`] added to a filter holds; the carrier feeds the filter's inlet `nin + r`
/// (`nin` its Pd inlets, `r` the role's place below).
///
/// A raw filter's carriers: `RawGen` (r 0) counts its `set` / `clear` messages, `RawRe` (r 1) and `RawIm` (r 2, the
/// complex ones) hold the state the last one wrote (`x_last`, or `x_lastre` / `x_lastim`); `true` marks a complex
/// filter's. The kernel writes the state when the count differs from the one it last saw, so each message is applied
/// once, before the next sample. `samphold~`'s: `SetGen` / `SetVal` (r 0 / 1) for `set` (`x_lastout`), `ResetGen` /
/// `ResetVal` (r 2 / 3) for `reset` (`x_lastin`). `bp~`'s `BpFc` / `BpQ` (r 0 / 1) hold its centre frequency and q:
/// a float into the carrier's inlet 0 (from the `bp~`'s inlet 1 / 2) sets it, as a `sig~`'s; its inlet 1 takes the
/// left inlet's messages, of which `ft1` / `ft2` set it ([`SigMethRole::takes_floats`]). `hip~`'s `HipFc` (r 0) holds
/// its cutoff the same way (from inlet 1 and `ft1`), and `vcf~`'s `VcfQ` (r 1) its q (from inlet 2, which the hidden
/// `[route ft1]` feeds too; the kernel clamps it as `sigvcf_ft1` does). `ClearGen` (`hip~` r 1, `lop~` r 0, `bp~` r 2,
/// `vcf~` r 0) counts its filter's `clear` messages; the kernel zeroes its state (`hip~` / `lop~` `c_x`, `bp~` `c_x1`
/// and `c_x2`, `vcf~` `c_re` and `c_im`) when the count changes. `fexpr~`'s `FxStop` (r 0) holds
/// its stop flag (`stop` 1, `start` 0; Pd's `EF_STOP`): while it is set the kernel outputs zeros and keeps its history
/// as it was. Its `FxClear` (r 1) counts its `clear` messages; the kernel zeroes every history ring when it changes.
/// Each `FxAct(k)` (r 2 + k) counts the messages of one constant `clear x#` / `clear y#` / `set ...` method (all the
/// boxes wired into it send the same, [`fexpr_act`]); the kernel applies that method, whose values it reads from the
/// boxes, when the count changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SigMethRole {
    RawGen(bool),
    RawRe(bool),
    RawIm,
    SetGen,
    SetVal,
    ResetGen,
    ResetVal,
    BpFc,
    BpQ,
    HipFc,
    VcfQ,
    ClearGen,
    BqGen,
    BqLast,
    BqPrev,
    SlopGen,
    SlopVal,
    SeedGen,
    SeedVal,
    FxStop,
    FxClear,
    FxAct(usize),
}

impl SigMethRole {
    /// A carrier whose inlet 0 is a plain `sig~`'s (a float sets it) and whose inlet 1 takes the methods; every other
    /// carrier takes the methods on inlet 0 and ignores a float.
    pub(crate) fn takes_floats(self) -> bool {
        matches!(
            self,
            SigMethRole::BpFc | SigMethRole::BpQ | SigMethRole::HipFc | SigMethRole::VcfQ
        )
    }
}

/// The role of carrier `sig~` node `carrier` ([`SIGMETH_TAG`]): from its edge into a filter's inlet past Pd's. `None`
/// for every other node, and for `bp~`'s carriers (plain message-driven `sig~`s).
pub(crate) fn sigmeth_role(patch: &Patch, carrier: usize) -> Option<SigMethRole> {
    let c = patch.node(NodeId::from_untyped(carrier))?;
    if c.kind != NodeKind::Object
        || c.name != "sig~"
        || c.body.first().map(|s| s.as_str()) != Some(SIGMETH_TAG)
    {
        return None;
    }
    patch
        .edges
        .iter()
        .filter(|e| e.src_node == NodeId::from_untyped(carrier))
        .find_map(|e| {
            let d = patch.node(e.dst_node)?;
            let (nin, nc, _) = sigmeth_class(d)?;
            // An `fexpr~`'s carriers past its two shared ones are its `FxAct`s, as many as it has methods.
            let r = e
                .dst_inlet
                .index()
                .checked_sub(nin)
                .filter(|r| *r < nc || d.name == "fexpr~")?;
            Some(match (d.name.as_str(), r) {
                ("samphold~", 0) => SigMethRole::SetGen,
                ("samphold~", 1) => SigMethRole::SetVal,
                ("samphold~", 2) => SigMethRole::ResetGen,
                ("samphold~", _) => SigMethRole::ResetVal,
                ("bp~", 0) => SigMethRole::BpFc,
                ("bp~", 1) => SigMethRole::BpQ,
                ("hip~", 0) => SigMethRole::HipFc,
                ("vcf~", 1) => SigMethRole::VcfQ,
                ("hip~" | "lop~" | "bp~" | "vcf~", _) => SigMethRole::ClearGen,
                ("biquad~", 0) => SigMethRole::BqGen,
                ("biquad~", 1) => SigMethRole::BqLast,
                ("biquad~", _) => SigMethRole::BqPrev,
                ("slop~", 0) => SigMethRole::SlopGen,
                ("slop~", _) => SigMethRole::SlopVal,
                ("noise~", 0) => SigMethRole::SeedGen,
                ("noise~", _) => SigMethRole::SeedVal,
                ("fexpr~", 0) => SigMethRole::FxStop,
                ("fexpr~", 1) => SigMethRole::FxClear,
                ("fexpr~", r) => SigMethRole::FxAct(r - 2),
                ("osc~" | "phasor~" | "threshold~", _) => return None,
                (_, 0) => SigMethRole::RawGen(nc == 3),
                (_, 1) => SigMethRole::RawRe(nc == 3),
                _ => SigMethRole::RawIm,
            })
        })
}

/// One argument of a method message as [`sigmeth_act`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MethArg {
    Num,
    Sym,
    Missing,
}

/// What a method message does to a carrier ([`sigmeth_act`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SigMethAct {
    /// The count goes up by one ([`sigmeth_next_gen`]).
    Inc,
    /// The value is the message's atom `i` (0 is the selector).
    Arg(usize),
    /// The value is this constant.
    Const(f32),
}

/// The largest count a generation carrier holds before it starts again at 1 (every count up to it is exact in f32).
pub(crate) const SIGMETH_GEN_WRAP: f32 = 8_388_608.0;

/// The count after `g` ([`SigMethAct::Inc`]): `g + 1`, or 1 from [`SIGMETH_GEN_WRAP`] on. Never 0, the count the
/// kernel starts from, so the first message is always seen.
pub(crate) fn sigmeth_next_gen(g: f32) -> f32 {
    let n = g + 1.0;
    if n >= SIGMETH_GEN_WRAP {
        1.0
    } else {
        n
    }
}

/// What the message `sel` (with its arguments' kinds, `arg(i)` for atom `i`) does to a carrier of role `role`, as
/// Pd's method: `None` when it leaves it unchanged. `set` of the raw filters and of `samphold~` takes A_DEFFLOAT
/// arguments (a missing one is 0; a symbol one is Pd's "Bad arguments" error, and the method is not called); `clear`
/// writes 0; `samphold~`'s `reset` is A_GIMME: its first atom when it is a float, else 1e20.
pub(crate) fn sigmeth_act(
    role: SigMethRole,
    sel: &str,
    arg: impl Fn(usize) -> MethArg,
) -> Option<SigMethAct> {
    use SigMethRole::*;
    let deffloat = |i: usize| match arg(i) {
        MethArg::Num => Some(SigMethAct::Arg(i)),
        MethArg::Missing => Some(SigMethAct::Const(0.0)),
        MethArg::Sym => None,
    };
    match (role, sel) {
        (RawGen(_) | RawRe(_) | RawIm, "clear") => Some(match role {
            RawGen(_) => SigMethAct::Inc,
            _ => SigMethAct::Const(0.0),
        }),
        (RawGen(_) | RawRe(_) | RawIm, "set") => {
            // A complex filter's `set` reads two floats, a real one's one: a symbol in any of them is the error.
            let complex = matches!(role, RawGen(true) | RawRe(true) | RawIm);
            if arg(1) == MethArg::Sym || (complex && arg(2) == MethArg::Sym) {
                return None;
            }
            match role {
                RawGen(_) => Some(SigMethAct::Inc),
                RawRe(_) => deffloat(1),
                _ => deffloat(2),
            }
        }
        (SetGen, "set") => (arg(1) != MethArg::Sym).then_some(SigMethAct::Inc),
        (SetVal, "set") => deffloat(1),
        (ResetGen, "reset") => Some(SigMethAct::Inc),
        (ResetVal, "reset") => Some(match arg(1) {
            MethArg::Num => SigMethAct::Arg(1),
            _ => SigMethAct::Const(1e20),
        }),
        // `bp~`'s `ft1` / `ft2` take an A_FLOAT: without a float it is Pd's "Bad arguments" error.
        (BpFc | HipFc, "ft1") | (BpQ, "ft2") => {
            (arg(1) == MethArg::Num).then_some(SigMethAct::Arg(1))
        }
        // `hip~` / `lop~` / `bp~` / `vcf~` `clear` take no argument; Pd drops any it is given.
        (ClearGen, "clear") => Some(SigMethAct::Inc),
        // `biquad~`'s `set` and `clear` are one A_GIMME method (`sigbiquad_set`): its two state words take atoms 1
        // and 2 by `atom_getfloatarg`, 0 for a missing or symbol one.
        (BqGen, "set" | "clear") => Some(SigMethAct::Inc),
        (BqLast | BqPrev, "set" | "clear") => {
            let i = if role == BqLast { 1 } else { 2 };
            Some(match arg(i) {
                MethArg::Num => SigMethAct::Arg(i),
                _ => SigMethAct::Const(0.0),
            })
        }
        // `slop~`'s `set` and `noise~`'s `seed` take an A_FLOAT: without a float it is Pd's "Bad arguments" error.
        (SlopGen, "set") | (SeedGen, "seed") => (arg(1) == MethArg::Num).then_some(SigMethAct::Inc),
        (SlopVal, "set") | (SeedVal, "seed") => {
            (arg(1) == MethArg::Num).then_some(SigMethAct::Arg(1))
        }
        // `fexpr~`'s `stop` / `start` take no argument (Pd drops any); `clear` with an argument clears one buffer, its
        // own `FxAct`'s method, as is each `set`: only the boxes of that one method reach an `FxAct`
        // ([`pd_sigmeth_inlets`]), so it counts each.
        (FxStop, "stop") => Some(SigMethAct::Const(1.0)),
        (FxStop, "start") => Some(SigMethAct::Const(0.0)),
        (FxClear, "clear") => (arg(1) == MethArg::Missing).then_some(SigMethAct::Inc),
        (FxAct(_), "clear") => (arg(1) != MethArg::Missing).then_some(SigMethAct::Inc),
        (FxAct(_), "set") => Some(SigMethAct::Inc),
        _ => None,
    }
}

/// What a control source may send into a filter's left inlet, as the patch shows: a message box's local messages by
/// their first word (a float, a number list or a `$` word: `float`; one of `meths`: `meth`; another word: `other`,
/// the first such); a box that passes on what it receives or builds a message (a receive, `route`, `list`, a
/// `trigger` with an `anything` / `symbol` / `list` / `pointer` outlet, ...: [`passes_anything`]) may send anything;
/// any other box sends numbers (or bangs).
#[derive(Default)]
struct SrcSends {
    float: bool,
    meth: bool,
    other: Option<String>,
}

fn src_sends(patch: &Patch, src: usize, meths: &[&str]) -> SrcSends {
    let anything = SrcSends {
        float: true,
        meth: true,
        other: None,
    };
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return anything;
    };
    if n.kind == NodeKind::Object && !passes_anything(n) {
        return SrcSends {
            float: true,
            meth: false,
            other: None,
        };
    }
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return anything;
    }
    let Ok(sp) = super::msg::split_msg_in(patch.compat, n) else {
        return anything;
    };
    let mut s = SrcSends::default();
    for m in &sp.local {
        match m.first().map(|t| t.as_str()) {
            Some(t) if atom_float(patch.compat, t).is_some() || t == "list" || t == "float" => {
                s.float = true
            }
            Some(t) if t.starts_with('$') => {
                s.float = true;
                s.meth = true;
            }
            Some(t) if meths.contains(&t) => s.meth = true,
            Some(t) => {
                s.other.get_or_insert_with(|| t.to_string());
            }
            None => {
                s.other.get_or_insert_with(|| "bang".to_string());
            }
        }
    }
    s
}

/// Whether every control edge into inlet `k` of node `d` comes from a source that sends only numbers as far as the
/// patch shows ([`src_sends`] names no other word: a `[symbol x(` or `[bang(` box into a float inlet is Pd's
/// `inlet_wrong` post, which a carrier would drop), with at least one such edge.
fn plain_float_inlet(patch: &Patch, d: usize, k: usize, ctl_src: &dyn Fn(usize) -> bool) -> bool {
    let es: Vec<&Edge> = patch
        .edges
        .iter()
        .filter(|e| {
            e.dst_node == NodeId::from_untyped(d)
                && e.dst_inlet == InletIdx::new(k)
                && ctl_src(e.src_node.untyped())
        })
        .collect();
    !es.is_empty()
        && es
            .iter()
            .all(|e| src_sends(patch, e.src_node.untyped(), &[]).other.is_none())
}

/// Whether object `n` may send a message whose selector is a word (it passes on what it receives, or builds a
/// message): a receive or inlet, `route` / `sel` / `select` (a rejected message, or a list's rest), `list`, `spigot`,
/// `pack`, `value`, `text` / `array` / `makefilename`-style builders, a `trigger` with an `a` / `s` / `l` / `p` outlet,
/// and any class pdlang does not know to send only numbers and bangs. Conservative: a box listed here
/// that sends only numbers just gets carriers it never writes.
fn passes_anything(n: &Node) -> bool {
    const NUMERIC: &[&str] = &[
        "f",
        "float",
        "i",
        "int",
        "loadbang",
        "bang",
        "b",
        "bng",
        "tgl",
        "toggle",
        "nbx",
        "hsl",
        "vsl",
        "hslider",
        "vslider",
        "hradio",
        "vradio",
        "knob",
        "floatatom",
        "del",
        "delay",
        "metro",
        "timer",
        "random",
        "line",
        "mtof",
        "ftom",
        "dbtorms",
        "rmstodb",
        "powtodb",
        "dbtopow",
        "clip",
        "moses",
        "change",
        "swap",
        "until",
        "wrap",
        "abs",
        "sqrt",
        "exp",
        "log",
        "sin",
        "cos",
        "tan",
        "atan",
        "atan2",
        "snapshot~",
        "env~",
        "threshold~",
        "notein",
        "ctlin",
        "bendin",
        "pgmin",
        "touchin",
        "key",
        "keyup",
        "expr",
        "samplerate~",
        "realtime",
        "cputime",
    ];
    if NUMERIC.contains(&n.name.as_str()) || super::binop_of(&n.name).is_some() {
        return false;
    }
    if matches!(n.name.as_str(), "t" | "trigger") {
        // No argument is Pd's `t b b`.
        return n.args.iter().any(|a| match a {
            Arg::Sym(s) => !matches!(s.as_str(), "f" | "float" | "b" | "bang"),
            Arg::Num(_) => false,
        });
    }
    true
}

/// libpd / pdlang mode: whether the control edges into inlet `k` of `n` hold a source that may send what Pd ignores
/// there (a float, or a message pdlang does not lower) and, if so, the warning's words for it: `Some("a float")`, or
/// `Some("a `sel` message")` when no source sends a float.
fn ignored_sends(
    patch: &Patch,
    n: &Node,
    k: InletIdx,
    ctl_src: &dyn Fn(usize) -> bool,
) -> Option<String> {
    let meths: &[&str] = match sigmeth_class(n) {
        // A `vcf~` whose `clear` [`pd_sigmeth_inlets`] leaves ignored ([`vcf_q_ctl`]).
        Some((_, _, m)) if k == InletIdx::new(0) && vcf_q_ctl(patch, n, ctl_src) => {
            &m[..m.len() - 1]
        }
        Some((_, _, m)) if k == InletIdx::new(0) => m,
        _ => &[],
    };
    let mut other = None;
    for e in patch
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == k && ctl_src(e.src_node.untyped()))
    {
        // A receive only `clear` reaches calls the lowered `clear` ([`pd_sigmeth_inlets`]): nothing is ignored.
        if meths.contains(&"clear") && receive_only_meth(patch, e.src_node.untyped(), "clear") {
            continue;
        }
        let s = src_sends(patch, e.src_node.untyped(), meths);
        if s.float {
            return Some("a float".to_string());
        }
        if other.is_none() {
            other = s.other;
        }
    }
    other.map(|w| format!("a `{}` message", w))
}

/// Whether `n` is a `vcf~` with a control edge into its q inlet 2 that its q carrier does not take
/// ([`vcf_q_carried`]): [`pd_sigmeth_inlets`] lowers no `clear` for it (the run-time queue that drives that q takes no
/// carrier past Pd's inlets), so its `clear` stays ignored.
fn vcf_q_ctl(patch: &Patch, n: &Node, ctl_src: &dyn Fn(usize) -> bool) -> bool {
    n.kind == NodeKind::Object
        && n.name == "vcf~"
        && patch.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(2)
                && ctl_src(e.src_node.untyped())
        })
        && vcf_q_carried(patch, n, ctl_src).is_none()
}

/// libpd / pdlang mode, a `vcf~` whose q inlet 2 [`pd_sigmeth_inlets`] gives a carrier (`VcfQ`): its creation q, when
/// `sigvcf_ft1`'s clamp leaves it as it is (0 ..= `BIGFLOAT`; Pd uses the creation q unclamped until the first q
/// message) and no control source into inlet 2 may send a word (Pd's `inlet_wrong` post, which a carrier would drop).
fn vcf_q_carried(patch: &Patch, n: &Node, ctl_src: &dyn Fn(usize) -> bool) -> Option<f64> {
    if n.kind != NodeKind::Object || n.name != "vcf~" {
        return None;
    }
    let q = match n.args.first() {
        None => Some(0.0),
        Some(a) => a.as_num(),
    }?;
    let plain = patch
        .edges
        .iter()
        .filter(|e| {
            e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(2)
                && ctl_src(e.src_node.untyped())
        })
        .all(|e| src_sends(patch, e.src_node.untyped(), &[]).other.is_none());
    ((0.0..=1.0e19).contains(&q) && plain).then_some(q)
}

/// The classes of [`sigmeth_class`] whose methods are lowered only from a message box that names them
/// ([`names_meth`]): `hip~` `lop~` `osc~` `phasor~`. A box that passes on what it receives (a receive, `unpack`, ...)
/// into their inlet 0 keeps the lowering it had without the methods.
fn boxed_meths(n: &Node) -> bool {
    matches!(
        n.name.as_str(),
        "hip~" | "lop~" | "osc~" | "phasor~" | "threshold~" | "biquad~" | "slop~" | "noise~"
    )
}

/// The classes whose lowered methods take the box's edge into the left inlet away: an inlet of no float use (a
/// signal input beside them, or none). [`pd_sigmeth_inlets`] re-points a box that sends only their methods
/// ([`only_meths`]) into the carriers alone.
fn moved_meths(n: &Node) -> bool {
    matches!(n.name.as_str(), "biquad~" | "slop~" | "noise~")
}

/// Whether node `src` is a message box every local message of which has one of the selectors `meths`.
/// Each message must also be one the count carrier of role `gen` takes ([`sigmeth_act`]: Pd calls the method, with no
/// "Bad arguments" error); a `$` argument is not known at compile time, so its box is not.
fn only_meths(patch: &Patch, src: usize, meths: &[&str], gen: SigMethRole) -> bool {
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return false;
    };
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return false;
    }
    let called = |l: &Vec<String>| {
        let Some(sel) = l.first().filter(|t| meths.contains(&t.as_str())) else {
            return false;
        };
        if l.iter().any(|t| t.starts_with('$')) {
            return false;
        }
        let arg = |i: usize| match l.get(i) {
            None => MethArg::Missing,
            Some(t) if atom_float(patch.compat, t).is_some() => MethArg::Num,
            Some(_) => MethArg::Sym,
        };
        sigmeth_act(gen, sel, arg).is_some()
    };
    super::msg::split_msg_in(patch.compat, n)
        .is_ok_and(|sp| !sp.local.is_empty() && sp.local.iter().all(called))
}

/// The four numbers of a `threshold~` `set` that Pd applies at load, from message box `src` into its left inlet: the
/// box's one local message is `set` and at least four numbers (A_FLOAT x 4; Pd drops the rest), and only `loadbang`s
/// feed the box. `None` for every other source (its `set` is not lowered).
fn load_thr_set(patch: &Patch, src: usize) -> Option<[f64; 4]> {
    let n = patch.node(NodeId::from_untyped(src))?;
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return None;
    }
    let sp = super::msg::split_msg_in(patch.compat, n).ok()?;
    if sp.local.len() != 1 || !sp.remote.is_empty() {
        return None;
    }
    let m = &sp.local[0];
    if m.first().map(String::as_str) != Some("set") || m.len() < 5 {
        return None;
    }
    let mut v = [0.0; 4];
    for (k, t) in m[1..5].iter().enumerate() {
        v[k] = atom_float(patch.compat, t)?;
    }
    let ins: Vec<&Edge> = patch
        .edges
        .iter()
        .filter(|e| e.dst_node == NodeId::from_untyped(src))
        .collect();
    let all_lb = !ins.is_empty()
        && ins.iter().all(|e| {
            patch
                .node(e.src_node)
                .is_some_and(|s| s.kind == NodeKind::Object && s.name == "loadbang")
        });
    all_lb.then_some(v)
}

/// Whether node `src` is a message box one of whose local messages has the selector `m`.
pub(crate) fn names_meth(patch: &Patch, src: usize, m: &str) -> bool {
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return false;
    };
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return false;
    }
    super::msg::split_msg_in(patch.compat, n).is_ok_and(|sp| {
        sp.local
            .iter()
            .any(|l| l.first().map(|t| t.as_str()) == Some(m))
    })
}

/// Whether node `src` is a control receive (`r` / `receive NAME`) that only the method `m` reaches: one or more boxes
/// are wired into `[s NAME]` boxes, each a message box every local message of which has the selector `m` and which
/// has no `;` part, and nothing else sends to the name (no message box of the patch has a `;` part, no `[s]` takes
/// its name from a message, no other box names it, such as a GUI's send name). Pd then calls `m` on the receive's
/// target each time one of those boxes sends, as a box wired in directly does ([`names_meth`]).
pub(crate) fn receive_only_meth(patch: &Patch, src: usize, m: &str) -> bool {
    receive_send_edges(patch, src).is_some_and(|srcs| {
        !srcs.is_empty()
            && srcs.iter().all(|e| {
                patch
                    .node(e.src_node)
                    .is_some_and(|b| msg_only_meth(patch, b, m))
            })
    })
}

/// The edges into the `[s NAME]` boxes of node `src`, a control receive (`r` / `receive NAME`), when nothing else
/// sends to the name: no message box of the patch has a `;` part, no `[s]` takes its name from a message, no other box
/// names it (such as a GUI's send name). `None` for any other node or name.
fn receive_send_edges(patch: &Patch, src: usize) -> Option<Vec<&Edge>> {
    let r = patch.node(NodeId::from_untyped(src))?;
    let name = match (r.name.as_str(), r.args.as_slice()) {
        ("r" | "receive", [Arg::Sym(s)]) => s.as_str(),
        _ => return None,
    };
    let mut sends = Vec::new();
    for n in &patch.nodes {
        let names = n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
        if n.kind == NodeKind::Placeholder && n.name == "msg" {
            match super::msg::split_msg_in(patch.compat, n) {
                Ok(sp) if sp.remote.is_empty() => continue,
                _ => return None,
            }
        }
        match n.name.as_str() {
            "s" | "send" if n.args.is_empty() => return None,
            "s" | "send" if names => {
                if n.args.len() != 1 {
                    return None;
                }
                sends.push(n.index);
            }
            "r" | "receive" | "s" | "send" => {}
            _ if names => return None,
            _ => {}
        }
    }
    Some(
        patch
            .edges
            .iter()
            .filter(|e| sends.contains(&e.dst_node) && e.dst_inlet == InletIdx::new(0))
            .collect(),
    )
}

/// Whether `b` is a message box with no `;` part, one or more local messages, each of selector `m`.
fn msg_only_meth(patch: &Patch, b: &Node, m: &str) -> bool {
    b.kind == NodeKind::Placeholder
        && b.name == "msg"
        && super::msg::split_msg_in(patch.compat, b).is_ok_and(|sp| {
            sp.remote.is_empty()
                && !sp.local.is_empty()
                && sp
                    .local
                    .iter()
                    .all(|l| l.first().map(|t| t.as_str()) == Some(m))
        })
}

/// Whether `b` is a message box of one number (Pd's float atom), with no `;` part.
fn msg_one_float(b: &Node) -> bool {
    b.kind == NodeKind::Placeholder
        && b.name == "msg"
        && matches!(b.body.as_slice(), [t] if pd_float_text(t).is_some())
}

/// The type inlet `k` of `n` expects when it is a filter coefficient's inlet that has no method for a message of
/// another selector, the name Pd's `inlet_wrong` post gives (src/m_obj.c): `float` for a float inlet
/// (`inlet_new(.., &s_float, ft1)`: `hip~`'s cutoff 1, `sighip_new`, src/d_filter.c; `bp~`'s centre 1 and q 2,
/// `sigbp_new`; `vcf~`'s q 2, `sigvcf_new`, src/d_osc.c), `signal` for `lop~`'s cutoff 1 (a `signalinlet_new` inlet,
/// `siglop_new`).
fn filter_inlet_type(n: &Node, k: InletIdx) -> Option<&'static str> {
    if n.kind != NodeKind::Object {
        return None;
    }
    match (n.name.as_str(), k.index()) {
        ("hip~", 1) | ("bp~", 1 | 2) | ("vcf~", 2) => Some("float"),
        ("lop~", 1) => Some("signal"),
        _ => None,
    }
}

/// The selector of the message box `b` when it sends one message that a float inlet has no method for: no `;` part,
/// one local message, led by a symbol that is not a number, a `$` argument or one of Pd's built-in selectors (`float`,
/// `list`, `bang`, `symbol`, `pointer`, which the inlet reads or reports otherwise).
pub(crate) fn inlet_wrong_selector(patch: &Patch, b: &Node) -> Option<String> {
    if b.kind != NodeKind::Placeholder || b.name != "msg" {
        return None;
    }
    let sp = super::msg::split_msg_in(patch.compat, b).ok()?;
    let [l] = sp.local.as_slice() else {
        return None;
    };
    let sel = l.first()?;
    (sp.remote.is_empty()
        && plain_symbol(sel)
        && pd_float_text(sel).is_none()
        && !sel.contains('$')
        && !matches!(
            sel.as_str(),
            "float" | "list" | "bang" | "symbol" | "pointer"
        ))
    .then(|| sel.clone())
}

/// The selector of the message box `b` when it sends one message led by a symbol word that no inlet of a signal
/// object reads as a number ([`inlet_wrong_selector`]'s selectors, and `symbol`: `[symbol x(`, `[symbol(`).
fn sig_inlet_wrong_selector(patch: &Patch, b: &Node) -> Option<String> {
    inlet_wrong_selector(patch, b).or_else(|| {
        let sp = super::msg::split_msg_in(patch.compat, b).ok()?;
        let [l] = sp.local.as_slice() else {
            return None;
        };
        (sp.remote.is_empty() && l.first().map(String::as_str) == Some("symbol") && l.len() <= 2)
            .then(|| "symbol".to_string())
    })
}

/// The signal binops whose main inlet and right inlet [`pd_sig_inlet_wrong_post`] answers (src/d_arithmetic.c at
/// f009fd8d: each class and its scalar class have only the `dsp` method beside `CLASS_MAINSIGNALIN`'s float).
const PD_WRONG_BINOPS: &[&str] = &["+~", "-~", "*~", "/~", "max~", "min~"];

/// Pd's console line for a message whose selector `sel` inlet `k` of the signal object `n` has no method for, the
/// object's error post when one of the message boxes of [`sig_inlet_wrong_selector`] is wired into it; `None` where
/// the inlet reads the message or another rewrite models it.
/// - A float inlet (`inlet_new(.., &s_float, ..)` or `floatinlet_new`) and a secondary signal inlet
///   (`inlet_new(.., &s_signal, &s_signal)`) answer every such selector with `inlet_wrong` (src/m_obj.c:84-88; from
///   `inlet_symbol`:143-157 and `inlet_anything`:188-205, or `floatinlet_class`'s anything method, :1006-1009):
///   `inlet: expected 'float' but got '<sel>'` (or `'signal'`). Those inlets: a [`pd_scalar_binop`]'s right inlet
///   (`floatinlet_new`, src/d_arithmetic.c:128) and an argument-less [`PD_WRONG_BINOPS`] one's (a signal inlet,
///   :137), `osc~` / `phasor~`'s phase inlet 1 (`inlet_new(.., &s_float, gensym("ft1"))`, src/d_osc.c:80 and 246),
///   and the filter inlets of [`filter_inlet_type`].
/// - The main inlet of `osc~`, `phasor~`, `cos~` and a [`PD_WRONG_BINOPS`] class takes a selector the class has no
///   method for (each has `dsp` and, `osc~` / `phasor~`, `ft1`; none a symbol or list method, src/d_osc.c:127-133,
///   221-225, 280-284) to `pd_defaultanything` (src/m_class.c:298-301, from `pd_defaultsymbol` for a symbol):
///   `<class>: no method for '<sel>'`. So does a filter's (`lop~`, `hip~`, `bp~`, `vcf~`) for a `symbol` message;
///   its methods are [`pd_sigmeth_inlets`]'s.
pub(super) fn pd_sig_inlet_wrong_post(n: &Node, k: InletIdx, sel: &str) -> Option<String> {
    if n.kind != NodeKind::Object || matches!(sel, "dsp" | "signal" | "ft1" | "clear") {
        return None;
    }
    let class = n.name.as_str();
    let binop = PD_WRONG_BINOPS.contains(&class);
    let ty = match (class, k.index()) {
        _ if k == InletIdx::new(1) && pd_scalar_binop(n) => Some("float"),
        _ if k == InletIdx::new(1) && binop => Some("signal"),
        ("osc~" | "phasor~", 1) => Some("float"),
        _ => filter_inlet_type(n, k),
    };
    if let Some(ty) = ty {
        return (sel != ty).then(|| format!("inlet: expected '{ty}' but got '{sel}'"));
    }
    let main = k == InletIdx::new(0)
        && (binop
            || matches!(class, "osc~" | "phasor~" | "cos~")
            || (sel == "symbol" && matches!(class, "lop~" | "hip~" | "bp~" | "vcf~")));
    main.then(|| format!("{class}: no method for '{sel}'"))
}

/// The selector of the messages that reach node `src`, a control receive ([`receive_send_edges`]), when every box
/// wired into its `[s NAME]` boxes is a message box of one message a float inlet has no method for
/// ([`inlet_wrong_selector`]), all of one selector. Pd's `[r NAME]` hands each of them to its outlet unchanged
/// (`receive_anything`, src/x_connective.c), so a float inlet it feeds posts as for a box wired in.
fn receive_inlet_wrong_selector(patch: &Patch, src: usize) -> Option<String> {
    let srcs = receive_send_edges(patch, src)?;
    let mut sels = srcs.iter().map(|e| {
        patch
            .node(e.src_node)
            .and_then(|b| inlet_wrong_selector(patch, b))
    });
    let first = sels.next()??;
    sels.all(|s| s.as_deref() == Some(first.as_str()))
        .then_some(first)
}

/// The edges of a mixed receive's senders that the filter inlet it feeds has no method for, each with the type that
/// inlet expects ([`filter_inlet_type`]) and the sender's selector. A mixed receive is a control receive
/// ([`receive_send_edges`]) that is the only receive of its name, has one edge out, into a filter inlet
/// [`filter_inlet_type`] names, and whose senders mix message boxes of one message that inlet has no method for
/// ([`inlet_wrong_selector`]) with other boxes (e.g. `[set 3(` and `[2000(` into `hip~`'s cutoff). Pd's receive hands
/// each message on unchanged (`receive_anything`, src/x_connective.c): the first kind posts, the rest reach the inlet.
/// The sender's edge into its `[s NAME]` is the one returned, so the other senders keep the receive's edge.
fn mixed_receive_inlet_wrong(patch: &Patch) -> Vec<(Edge, &'static str, String)> {
    let mut hits = Vec::new();
    for r in &patch.nodes {
        let name = match (r.name.as_str(), r.args.as_slice()) {
            ("r" | "receive", [Arg::Sym(s)]) => s.as_str(),
            _ => continue,
        };
        let receives = patch
            .nodes
            .iter()
            .filter(|n| {
                matches!(n.name.as_str(), "r" | "receive")
                    && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
            })
            .count();
        let outs: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == r.index)
            .collect();
        let [out] = outs.as_slice() else {
            continue;
        };
        let Some(ty) = patch
            .node(out.dst_node)
            .and_then(|d| filter_inlet_type(d, out.dst_inlet))
        else {
            continue;
        };
        let Some(srcs) = receive_send_edges(patch, r.index.untyped()) else {
            continue;
        };
        let wrong: Vec<(Edge, String)> = srcs
            .iter()
            .filter_map(|e| {
                let b = patch.node(e.src_node)?;
                inlet_wrong_selector(patch, b)
                    .filter(|sel| sel != ty)
                    .map(|sel| ((*e).clone(), sel))
            })
            .collect();
        if receives == 1 && !wrong.is_empty() && wrong.len() < srcs.len() {
            hits.extend(wrong.into_iter().map(|(e, sel)| (e, ty, sel)));
        }
    }
    hits
}

/// Where a message an inlet-wrong rewrite takes off its edge goes instead: a hidden post of Pd's `inlet_wrong` line
/// (the inlet's type, the message's selector, the node whose canvas holds the post), a hidden post of another console
/// line (the line, the node whose canvas holds it), or straight into a box's inlet.
enum WrongOut {
    Post(&'static str, String, usize),
    Line(String, usize),
    To(usize, InletIdx),
}

/// The senders of a receive name that the filter inlets its receives feed have no method for, in the shapes
/// [`receive_inlet_wrong_selector`] and [`mixed_receive_inlet_wrong`] leave: a receive with another target beside the
/// filter, a second receive of the name, or senders of two or more such selectors and no float. Each name's receives
/// ([`receive_send_edges`], every box naming it a `[s NAME]` / `[r NAME]`) are taken in Pd's bind order, newest-created
/// first (`pd_bind`, src/m_pd.c; [`pd_bind_serial`]), and each receive's edges in their order. Pd's `[r NAME]` hands a
/// message on unchanged (`receive_anything`, src/x_connective.c), so a sender's message reaches each of those edges in
/// turn: a filter inlet ([`filter_inlet_type`]) of another type than its selector posts, every other target takes it.
/// For each sender box of one such message ([`inlet_wrong_selector`]) that some filter edge posts for, its edge into
/// its `[s NAME]` is returned with that sequence: the receives then carry only the other senders' messages.
fn spread_receive_inlet_wrong(patch: &Patch) -> Vec<(Edge, Vec<WrongOut>)> {
    let mut hits = Vec::new();
    let mixed = mixed_receive_inlet_wrong(patch);
    let mut names: Vec<&str> = Vec::new();
    for r in &patch.nodes {
        if let ("r" | "receive", [Arg::Sym(s)]) = (r.name.as_str(), r.args.as_slice()) {
            if !names.contains(&s.as_str()) {
                names.push(s.as_str());
            }
        }
    }
    for name in names {
        let mut receives: Vec<&Node> = patch
            .nodes
            .iter()
            .filter(|n| {
                matches!(n.name.as_str(), "r" | "receive")
                    && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
            })
            .collect();
        receives.sort_by_key(|n| std::cmp::Reverse(pd_bind_serial(patch, n.index.untyped())));
        let Some(srcs) = receive_send_edges(patch, receives[0].index.untyped()) else {
            continue;
        };
        let sels: Vec<Option<String>> = srcs
            .iter()
            .map(|e| {
                patch
                    .node(e.src_node)
                    .and_then(|b| inlet_wrong_selector(patch, b))
            })
            .collect();
        // The shapes the per-edge rewrites take: every sender of one selector (the receives' filter edges post), or
        // one receive of one edge whose senders mix such boxes with others.
        if receive_inlet_wrong_selector(patch, receives[0].index.untyped()).is_some()
            || mixed.iter().any(|(e, _, _)| srcs.contains(&e))
        {
            continue;
        }
        for (e, sel) in srcs.iter().zip(sels) {
            let Some(sel) = sel else {
                continue;
            };
            let mut seq = Vec::new();
            for r in &receives {
                for x in patch.edges.iter().filter(|x| x.src_node == r.index) {
                    let ty = patch
                        .node(x.dst_node)
                        .and_then(|d| filter_inlet_type(d, x.dst_inlet))
                        .filter(|ty| *ty != sel);
                    seq.push(match ty {
                        Some(ty) => WrongOut::Post(ty, sel.clone(), r.index.untyped()),
                        None => WrongOut::To(x.dst_node.untyped(), x.dst_inlet),
                    });
                }
            }
            if seq.iter().any(|o| matches!(o, WrongOut::Post(..))) {
                hits.push(((*e).clone(), seq));
            }
        }
    }
    hits
}

/// libpd / pdlang mode: a message box into a filter coefficient's inlet ([`filter_inlet_type`]) whose message that
/// inlet has no method for ([`inlet_wrong_selector`], e.g. `[set 3(` into `hip~`'s or `lop~`'s cutoff), a control
/// receive only such boxes of one selector send to ([`receive_inlet_wrong_selector`]), or such a box among the
/// senders of a receive name ([`mixed_receive_inlet_wrong`], [`spread_receive_inlet_wrong`]). Pd's inlet answers it
/// with `inlet_wrong` (src/m_obj.c): the error post `inlet: expected '<type>' but got '<sel>'` (`float`, or `signal`
/// for `lop~`), and the coefficient is unchanged. A `signal` selector into `lop~`'s signal inlet is no such message
/// (the inlet hands it to the object, `inlet_anything`) and keeps its edge. The edge (for a receive's sender, the
/// sender's edge into its `[s NAME]`) is re-pointed into a hidden `[t b]` -> `[inlet: expected '<type>' but got
/// '<sel>'(` -> `[print error]`, which posts Pd's console line each time a message arrives; a sender of a name whose
/// receives have other targets gets one edge per target in their place, a post or the target itself. A message box
/// wired straight into another inlet of a signal object that has no method for its message, or into a filter inlet
/// with a `symbol` message ([`sig_inlet_wrong_selector`]; `[symbol foo(` into `osc~`, `[-gain 0.5(` into `[*~ 1]`'s
/// right inlet), is re-pointed the same way into a post of Pd's line for that inlet ([`pd_sig_inlet_wrong_post`]).
/// Every other edge, and hvcc mode, is unchanged.
pub(crate) fn pd_filter_inlet_wrong(patch: &Patch) -> Patch {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return patch.clone();
    }
    let post = |e: &Edge, ty: &'static str, sel: String| {
        let at = e.src_node;
        (e.clone(), vec![WrongOut::Post(ty, sel, at.untyped())])
    };
    let mut hits: Vec<(Edge, Vec<WrongOut>)> = patch
        .edges
        .iter()
        .filter_map(|e| {
            let d = patch.node(e.dst_node)?;
            let s = patch.node(e.src_node)?;
            let filter = filter_inlet_type(d, e.dst_inlet).and_then(|ty| {
                inlet_wrong_selector(patch, s)
                    .or_else(|| receive_inlet_wrong_selector(patch, e.src_node.untyped()))
                    .filter(|sel| sel != ty)
                    .map(|sel| post(e, ty, sel))
            });
            filter.or_else(|| {
                let sel = sig_inlet_wrong_selector(patch, s)?;
                let line = pd_sig_inlet_wrong_post(d, e.dst_inlet, &sel)?;
                Some((e.clone(), vec![WrongOut::Line(line, e.src_node.untyped())]))
            })
        })
        .collect();
    hits.extend(
        mixed_receive_inlet_wrong(patch)
            .into_iter()
            .map(|(e, ty, sel)| post(&e, ty, sel)),
    );
    hits.extend(spread_receive_inlet_wrong(patch));
    if hits.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (e, outs) in hits {
        // The edges out of the source take the old edge's place, so its other targets keep Pd's order.
        let Some(at) = p.edges.iter().position(|x| *x == e) else {
            continue;
        };
        let mut new_edges = Vec::new();
        for o in outs {
            let (line, holder) = match o {
                WrongOut::To(d, k) => {
                    new_edges.push(Edge {
                        src_node: e.src_node,
                        src_outlet: e.src_outlet,
                        dst_node: NodeId::from_untyped(d),
                        dst_inlet: k,
                    });
                    continue;
                }
                WrongOut::Post(ty, sel, holder) => {
                    (format!("inlet: expected '{ty}' but got '{sel}'"), holder)
                }
                WrongOut::Line(line, holder) => (line, holder),
            };
            new_edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
            add_post_line(
                &mut p,
                patch.nesting.get(&NodeId::from_untyped(holder)).cloned(),
                next,
                &line,
            );
            next += 3;
        }
        p.edges.splice(at..=at, new_edges);
    }
    p
}

/// Add a hidden `[t b]` (node `next`) -> `[<body>(` -> `[print error]` chain, which posts Pd's console line
/// `error: <body>` each time a message reaches the `[t b]`, at the canvas place `nest` (none for the root of a flat
/// patch).
fn add_post_line(p: &mut Patch, nest: Option<(u32, usize)>, next: usize, body: &str) {
    let nodes = [
        Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "t".to_string(),
            args: vec![Arg::Sym("b".into())],
            body: vec!["b".to_string()],
        },
        Node {
            index: NodeId::from_untyped(next + 1),
            kind: NodeKind::Placeholder,
            name: "msg".to_string(),
            args: Vec::new(),
            body: body.split(' ').map(str::to_string).collect(),
        },
        Node {
            index: NodeId::from_untyped(next + 2),
            kind: NodeKind::Object,
            name: "print".to_string(),
            args: vec![Arg::Sym("error".into())],
            body: vec!["error".to_string()],
        },
    ];
    for n in nodes {
        if let Some(m) = nest {
            p.nesting.insert(n.index, m);
        }
        p.nodes.push(n);
    }
    let wire = |s: usize, d: usize| Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: OutletIdx::new(0),
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(0),
    };
    p.edges.push(wire(next, next + 1));
    p.edges.push(wire(next + 1, next + 2));
}

/// libpd / pdlang mode: a control receive ([`receive_send_edges`]) into the left inlet of `lop~` / `hip~` / `bp~` /
/// `vcf~`, a signal also into that inlet, whose senders are message boxes each sending only `clear`
/// ([`msg_only_meth`]) or one float ([`msg_one_float`]), of both kinds. Pd calls the filter's `clear` for the first
/// and ignores the float beside the signal (the inlet's scalar, read only while no signal is connected; no console
/// line). The receive's edge into the filter is replaced by one from each `clear` box, which [`pd_sigmeth_inlets`]
/// then wires into the filter's count carrier as a box wired in directly; the float boxes' path ends at the receive's
/// other targets, if any. A `vcf~` with a control edge into its q inlet keeps the edge (it gets no `clear` carrier).
/// Every other edge, and hvcc mode, is unchanged.
pub(crate) fn pd_mixed_clear_receives(patch: &Patch) -> Patch {
    if patch.compat.rules().graph_rules() == GraphRules::Hvcc {
        return patch.clone();
    }
    let ctl_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .is_some_and(|n| !is_signal_obj(n) || ctl_outlet_class(patch, n))
    };
    let mut moved: Vec<(Edge, Vec<Edge>)> = Vec::new();
    for e in &patch.edges {
        let Some(f) = patch.node(e.dst_node) else {
            continue;
        };
        if e.dst_inlet != InletIdx::new(0)
            || f.kind != NodeKind::Object
            || !matches!(f.name.as_str(), "lop~" | "hip~" | "bp~" | "vcf~")
            || (f.name == "vcf~" && vcf_q_ctl(patch, f, &ctl_src))
            || !patch.edges.iter().any(|x| {
                x.dst_node == f.index
                    && x.dst_inlet == InletIdx::new(0)
                    && !super::build_queue::pd_ctl_edge(patch, x)
            })
        {
            continue;
        }
        let Some(srcs) = receive_send_edges(patch, e.src_node.untyped()) else {
            continue;
        };
        let clear: Vec<&Edge> = srcs
            .iter()
            .copied()
            .filter(|s| {
                patch
                    .node(s.src_node)
                    .is_some_and(|b| msg_only_meth(patch, b, "clear"))
            })
            .collect();
        let floats = srcs
            .iter()
            .filter(|s| patch.node(s.src_node).is_some_and(msg_one_float))
            .count();
        if clear.is_empty() || floats == 0 || clear.len() + floats != srcs.len() {
            continue;
        }
        let new = clear
            .iter()
            .map(|s| Edge {
                src_node: s.src_node,
                src_outlet: s.src_outlet,
                dst_node: f.index,
                dst_inlet: InletIdx::new(0),
            })
            .collect();
        moved.push((e.clone(), new));
    }
    if moved.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    for (old, new) in moved {
        p.edges.retain(|x| *x != old);
        for n in new {
            if !p.edges.contains(&n) {
                p.edges.push(n);
            }
        }
    }
    p
}

/// [`names_meth`], or for `clear` a receive only `clear` reaches ([`receive_only_meth`]).
fn names_meth_or_clear(patch: &Patch, src: usize, m: &str) -> bool {
    names_meth(patch, src, m) || (m == "clear" && receive_only_meth(patch, src, m))
}

/// libpd / pdlang mode: the left-inlet methods of [`sigmeth_class`], before the drops of
/// [`drop_plain_inlet_messages_named`], which then see each control edge into the inlet as before (Pd ignores a
/// float there beside a signal; without one a float is the inlet's scalar).
///
/// * A raw filter or `samphold~` with a control edge into inlet 0 from a source that may send one of its methods
///   ([`src_sends`]) gets its carriers (`sig~ 0` with [`SIGMETH_TAG`], one per [`SigMethRole`]), each feeding the
///   filter's inlet `nin + r`, and each such source gets an edge into every carrier: the control plan turns the
///   method into the carriers' values ([`sigmeth_act`]), the kernel the values into its state.
/// * A `bp~` with such a source (`ft1` / `ft2`), with a control edge into its q inlet 2, or with control edges into its
///   centre inlet 1 from sources of numbers ([`plain_float_inlet`]), keeps its centre frequency
///   and q in two carriers (`sig~`s holding its creation fc / q, feeding inlets 3 / 4; `BpFc` / `BpQ`): every control
///   edge into inlet 1 / 2 is re-pointed into the carrier's inlet 0, and each method source gets an edge into each
///   carrier's inlet 1 (Pd's `ft1` / `ft2` are the methods inlets 1 / 2 call). The kernel computes `sigbp_docoef` from
///   the two. A carrier nothing writes is left out (the kernel uses the creation value).
/// * A `vcf~` with such a source (`ft1`) gets an added `[route ft1]` from it into its q inlet 2; an `osc~` / `phasor~`
///   with a message box naming `ft1` ([`boxed_meths`]) one into its phase inlet 1. A `vcf~` whose q inlet 2 then has
///   control edges keeps its q in a carrier (`VcfQ`, its creation q, feeding inlet 4) when [`vcf_q_carried`] holds:
///   every control edge into inlet 2 is re-pointed into the carrier's inlet 0.
/// * A `bp~` / `vcf~` with a message box naming `clear`, or a receive only `clear` reaches ([`receive_only_meth`]),
///   gets a count carrier (`ClearGen`, inlet 5 / 3), into which each such box is wired.
/// * A `hip~` with a message box naming `ft1`, or with control edges into its cutoff inlet 1 from sources of numbers
///   ([`plain_float_inlet`]), keeps its cutoff in a carrier (`HipFc`, the creation cutoff, feeding
///   inlet 2), into whose inlet 0 every control edge into the cutoff inlet 1 is re-pointed and into whose inlet 1 each
///   such box is wired; a `hip~` / `lop~` with a box naming `clear`, or a receive only `clear` reaches, gets a count
///   carrier (`ClearGen`, inlet 3 / 2).
/// * An `fexpr~` with a box of [`fexpr_meth_box`] into its left inlet gets the carriers that box writes (`FxStop`,
///   `FxClear`, then one `FxAct` per distinct other method, past its `nin` inlets), and the box's edge into the inlet
///   is re-pointed into them.
///
/// Every other patch is returned unchanged.
pub(crate) fn pd_sigmeth_inlets(patch: &Patch) -> Patch {
    let ctl_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| !is_signal_obj(n) || ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    let mut p = patch.clone();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut add = |p: &mut Patch, near: usize, name: &str, args: Vec<Arg>, body: Vec<String>| {
        let i = next;
        next += 1;
        p.nodes.push(Node {
            index: NodeId::from_untyped(i),
            kind: NodeKind::Object,
            name: name.to_string(),
            args,
            body,
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(near)).cloned() {
            p.nesting.insert(NodeId::from_untyped(i), m);
        }
        i
    };
    let edge = |s: usize, so: OutletIdx, d: usize, di: usize| Edge {
        src_node: NodeId::from_untyped(s),
        src_outlet: so,
        dst_node: NodeId::from_untyped(d),
        dst_inlet: InletIdx::new(di),
    };
    for n in &patch.nodes {
        let Some((nin, nc, meths)) = sigmeth_class(n) else {
            continue;
        };
        let msrc: Vec<Edge> = patch
            .edges
            .iter()
            .filter(|e| {
                e.dst_node == n.index
                    && e.dst_inlet == InletIdx::new(0)
                    && ctl_src(e.src_node.untyped())
                    && src_sends(patch, e.src_node.untyped(), meths).meth
                    && (!boxed_meths(n)
                        || meths
                            .iter()
                            .any(|m| names_meth_or_clear(patch, e.src_node.untyped(), m)))
            })
            .cloned()
            .collect();
        // `bp~`'s / `vcf~`'s `clear` count carrier (`ClearGen`: `bp~`'s r 2, `vcf~`'s r 0), from each message box naming
        // it; their `ft1` / `ft2` below only from the sources that may send those. The run-time queue drives a `vcf~`'s
        // q cells (`params::q_vcf_target`) only while nothing reaches an inlet past Pd's, so a `vcf~` whose q its
        // carrier does not take ([`vcf_q_ctl`]) keeps its `clear` ignored; a `bp~`'s fc floats then go through its
        // `BpFc` carrier instead of the queue's fc cell (`params::q_bp_target`, the same rule).
        let mut cleared = false;
        let msrc = if matches!(n.name.as_str(), "bp~" | "vcf~") {
            let clear: Vec<&Edge> = msrc
                .iter()
                .filter(|e| names_meth_or_clear(patch, e.src_node.untyped(), "clear"))
                .collect();
            if !clear.is_empty() && !vcf_q_ctl(patch, n, &ctl_src) {
                cleared = true;
                let c = add(
                    &mut p,
                    n.index.untyped(),
                    "sig~",
                    vec![Arg::Num(0.0)],
                    vec![SIGMETH_TAG.to_string()],
                );
                // `ClearGen` is `bp~`'s carrier r 2, `vcf~`'s r 0.
                let r = if n.name == "bp~" { 2 } else { 0 };
                p.edges
                    .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + r));
                for e in clear {
                    p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                }
            }
            let ft = &meths[..meths.len() - 1];
            msrc.into_iter()
                .filter(|e| {
                    src_sends(patch, e.src_node.untyped(), ft).meth
                        && !receive_only_meth(patch, e.src_node.untyped(), "clear")
                })
                .collect()
        } else {
            msrc
        };
        match n.name.as_str() {
            "bp~" => {
                let ctl_in = |k: usize| {
                    patch.edges.iter().any(|e| {
                        e.dst_node == n.index
                            && e.dst_inlet == InletIdx::new(k)
                            && ctl_src(e.src_node.untyped())
                    })
                };
                // A loadbang-time or run-time float into the centre inlet 1 gets its carrier too.
                let fc_in = plain_float_inlet(patch, n.index.untyped(), 1, &ctl_src);
                if msrc.is_empty() && !fc_in && !ctl_in(2) && !cleared {
                    continue;
                }
                let num = |j: usize| match n.args.get(j) {
                    None => Some(0.0),
                    Some(a) => a.as_num(),
                };
                let (Some(fc), Some(q)) = (num(0), num(1)) else {
                    continue;
                };
                for (k, v) in [(1usize, fc), (2usize, q)] {
                    if !ctl_in(k) && msrc.is_empty() {
                        continue;
                    }
                    let c = add(
                        &mut p,
                        n.index.untyped(),
                        "sig~",
                        vec![Arg::Num(v)],
                        vec![SIGMETH_TAG.to_string()],
                    );
                    let moved: Vec<Edge> = p
                        .edges
                        .iter()
                        .filter(|e| {
                            e.dst_node == n.index
                                && e.dst_inlet == InletIdx::new(k)
                                && ctl_src(e.src_node.untyped())
                        })
                        .cloned()
                        .collect();
                    p.edges.retain(|e| {
                        !(e.dst_node == n.index
                            && e.dst_inlet == InletIdx::new(k)
                            && ctl_src(e.src_node.untyped()))
                    });
                    for e in moved {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                    }
                    p.edges
                        .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + k - 1));
                    // The left inlet's method sources reach the carrier's method inlet 1 (`BpFc` / `BpQ`).
                    for e in &msrc {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 1));
                    }
                }
            }
            "vcf~" | "osc~" | "phasor~" => {
                // `ft1` is the method the float inlet calls: vcf~'s q inlet 2, osc~'s / phasor~'s phase inlet 1.
                let into = if n.name == "vcf~" { 2 } else { 1 };
                if !msrc.is_empty() {
                    let r = add(
                        &mut p,
                        n.index.untyped(),
                        "route",
                        vec![Arg::Sym("ft1".into())],
                        Vec::new(),
                    );
                    for e in &msrc {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, r, 0));
                    }
                    p.edges
                        .push(edge(r, OutletIdx::new(0), n.index.untyped(), into));
                }
                // A `vcf~`'s q inlet 2 with control edges (the `[route ft1]` above among them) keeps its q in a
                // carrier (`VcfQ`, a `sig~` holding the creation q, feeding inlet 4); every control edge into inlet 2
                // is re-pointed into the carrier's inlet 0, and the kernel clamps the carrier's value as `sigvcf_ft1`
                // (src/d_osc.c) clamps each q ([`vcf_q_carried`]: otherwise the edges stay).
                if let Some(q) = vcf_q_carried(patch, n, &ctl_src) {
                    let into_q = |p: &Patch, e: &Edge| {
                        e.dst_node == n.index
                            && e.dst_inlet == InletIdx::new(2)
                            && p.node(e.src_node)
                                .is_some_and(|s| !is_signal_obj(s) || ctl_outlet_class(p, s))
                    };
                    let moved: Vec<Edge> =
                        p.edges.iter().filter(|e| into_q(&p, e)).cloned().collect();
                    if !moved.is_empty() {
                        let c = add(
                            &mut p,
                            n.index.untyped(),
                            "sig~",
                            vec![Arg::Num(q)],
                            vec![SIGMETH_TAG.to_string()],
                        );
                        let keep: Vec<bool> = p.edges.iter().map(|e| !into_q(&p, e)).collect();
                        let mut k = keep.iter();
                        p.edges.retain(|_| *k.next().expect("one flag per edge"));
                        for e in moved {
                            p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                        }
                        p.edges
                            .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + 1));
                    }
                }
            }
            "threshold~" => {
                // `ft1` is the method its right inlet calls (`inlet_new(.., &s_float, gensym("ft1"))`): an added
                // `[route ft1]` from each box naming it into inlet 1.
                let ft1: Vec<&Edge> = msrc
                    .iter()
                    .filter(|e| names_meth(patch, e.src_node.untyped(), "ft1"))
                    .collect();
                if !ft1.is_empty() {
                    let r = add(
                        &mut p,
                        n.index.untyped(),
                        "route",
                        vec![Arg::Sym("ft1".into())],
                        Vec::new(),
                    );
                    for e in &ft1 {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, r, 0));
                    }
                    p.edges
                        .push(edge(r, OutletIdx::new(0), n.index.untyped(), 1));
                }
                // A `set` at load (one box, [`load_thr_set`]) runs `threshold_tilde_set` before the first DSP tick,
                // as the creation arguments do: it becomes them, and its edge goes.
                let set: Vec<&Edge> = msrc
                    .iter()
                    .filter(|e| names_meth(patch, e.src_node.untyped(), "set"))
                    .collect();
                let srcs: HashSet<usize> = set.iter().map(|e| e.src_node.untyped()).collect();
                if srcs.len() == 1 {
                    let s = set[0].src_node;
                    if let Some(v) = load_thr_set(patch, s.untyped()) {
                        if let Some(t) = p.nodes.iter_mut().find(|x| x.index == n.index) {
                            t.args = v.iter().map(|x| Arg::Num(*x)).collect();
                        }
                        p.edges.retain(|e| {
                            !(e.src_node == s
                                && e.dst_node == n.index
                                && e.dst_inlet == InletIdx::new(0))
                        });
                    }
                }
            }
            "hip~" => {
                // Each method only for the sources that may send it.
                let sends = |m: &str| -> Vec<&Edge> {
                    msrc.iter()
                        .filter(|e| names_meth_or_clear(patch, e.src_node.untyped(), m))
                        .collect()
                };
                let ft1 = sends("ft1");
                let fc = match n.args.first() {
                    None => Some(0.0),
                    Some(a) => a.as_num(),
                };
                // A loadbang-time or run-time float into the cutoff inlet 1 gets the carrier too.
                let ctl1 = plain_float_inlet(patch, n.index.untyped(), 1, &ctl_src);
                if let (true, Some(fc)) = (!ft1.is_empty() || ctl1, fc) {
                    // `HipFc` into inlet 2: every control edge into the cutoff inlet 1 re-pointed into its inlet 0,
                    // each `ft1` source into its inlet 1.
                    let c = add(
                        &mut p,
                        n.index.untyped(),
                        "sig~",
                        vec![Arg::Num(fc)],
                        vec![SIGMETH_TAG.to_string()],
                    );
                    let into1 = |e: &Edge| {
                        e.dst_node == n.index
                            && e.dst_inlet == InletIdx::new(1)
                            && ctl_src(e.src_node.untyped())
                    };
                    let moved: Vec<Edge> = p.edges.iter().filter(|e| into1(e)).cloned().collect();
                    p.edges.retain(|e| !into1(e));
                    for e in moved {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                    }
                    p.edges
                        .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin));
                    for e in &ft1 {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 1));
                    }
                }
                // `ClearGen` into inlet 3.
                let clear = sends("clear");
                if !clear.is_empty() {
                    let c = add(
                        &mut p,
                        n.index.untyped(),
                        "sig~",
                        vec![Arg::Num(0.0)],
                        vec![SIGMETH_TAG.to_string()],
                    );
                    p.edges
                        .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + 1));
                    for e in &clear {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                    }
                }
            }
            "fexpr~" => {
                // Only the boxes of [`fexpr_meth_box`], each re-pointed from the left inlet into the carrier its
                // method writes: `FxStop` (inlet `nin`) for `stop` / `start`, `FxClear` (inlet `nin + 1`) for
                // `clear`, and one `FxAct` (inlet `nin + 2 + k`) per distinct other method, k in the order of the
                // boxes' first edges. A bare `set` (Pd returns at once) loses its edge and writes nothing.
                let boxes: Vec<(&Edge, FexprMeth)> = patch
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
                    .filter_map(|e| Some((e, fexpr_meth_box(patch.node(e.src_node)?, n)?)))
                    .collect();
                let mut acts: Vec<&FexprMeth> = Vec::new();
                for (_, m) in &boxes {
                    if fexpr_act(m) && !acts.contains(&m) {
                        acts.push(m);
                    }
                }
                let groups: Vec<(usize, Vec<&Edge>)> = [
                    (0, vec![FexprMeth::Stop, FexprMeth::Start]),
                    (1, vec![FexprMeth::Clear]),
                ]
                .into_iter()
                .chain(
                    acts.iter()
                        .enumerate()
                        .map(|(k, m)| (2 + k, vec![(*m).clone()])),
                )
                .map(|(r, ms)| {
                    let from = boxes
                        .iter()
                        .filter(|(_, m)| ms.contains(m))
                        .map(|(e, _)| *e)
                        .collect();
                    (r, from)
                })
                .collect();
                for (r, from) in groups {
                    if from.is_empty() {
                        continue;
                    }
                    let c = add(
                        &mut p,
                        n.index.untyped(),
                        "sig~",
                        vec![Arg::Num(0.0)],
                        vec![SIGMETH_TAG.to_string()],
                    );
                    p.edges
                        .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + r));
                    for e in from {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                    }
                }
                p.edges.retain(|f| !boxes.iter().any(|(e, _)| *e == f));
            }
            _ => {
                if msrc.is_empty() {
                    continue;
                }
                for r in 0..nc {
                    let c = add(
                        &mut p,
                        n.index.untyped(),
                        "sig~",
                        vec![Arg::Num(0.0)],
                        vec![SIGMETH_TAG.to_string()],
                    );
                    p.edges
                        .push(edge(c, OutletIdx::new(0), n.index.untyped(), nin + r));
                    for e in &msrc {
                        p.edges.push(edge(e.src_node.untyped(), e.src_outlet, c, 0));
                    }
                }
                // The count carrier's role (`sigmeth_role` of carrier 0).
                let gen = match n.name.as_str() {
                    "biquad~" => Some(SigMethRole::BqGen),
                    "slop~" => Some(SigMethRole::SlopGen),
                    "noise~" => Some(SigMethRole::SeedGen),
                    _ => None,
                };
                if let Some(gen) = gen.filter(|_| moved_meths(n)) {
                    // A box that sends only the methods, each called, now reaches the carriers alone.
                    for e in msrc
                        .iter()
                        .filter(|e| only_meths(patch, e.src_node.untyped(), meths, gen))
                    {
                        if let Some(k) = p.edges.iter().position(|f| f == e) {
                            p.edges.remove(k);
                        }
                    }
                }
            }
        }
    }
    p
}

/// The number of inlets of a Pd raw filter (`rpole~` `rzero~` `rzero_rev~`: 2;
/// `cpole~` `czero~` `czero_rev~`: 4), each a signal inlet with a scalar in Pd 0.56-5 (d_filter.c: inlet 0
/// `CLASS_MAINSIGNALIN`, the others `inlet_new(.., &s_signal, &s_signal)`).
fn pd_scalar_filter(n: &Node) -> Option<usize> {
    if n.kind != NodeKind::Object {
        return None;
    }
    match n.name.as_str() {
        "rpole~" | "rzero~" | "rzero_rev~" => Some(2),
        "cpole~" | "czero~" | "czero_rev~" => Some(4),
        _ => None,
    }
}

/// Pd's initial scalar of inlet `k` of a raw filter: the A_DEFFLOAT creation args
/// (`rpole~ a`: inlet 1; `cpole~ re im`: inlets 2 / 3; default 0) rounded once to a t_float, 0 for every other
/// inlet (`x_f`). `None` for a non-number arg (its resolve error stands).
fn pd_filter_scalar(n: &Node, k: usize) -> Option<f64> {
    let j = match (pd_scalar_filter(n), k) {
        (Some(2), 1) => 0,
        (Some(4), 2) | (Some(4), 3) => k - 2,
        _ => return Some(0.0),
    };
    match n.args.get(j) {
        None => Some(0.0),
        Some(a) => a.as_num().map(|v| v as f32 as f64),
    }
}

/// A `~` object whose outlets carry messages, not a signal: `snapshot~` / `threshold~` / `env~`, and in libpd / pdlang
/// mode `vsnapshot~` (hvcc mode lowers none).
pub(super) fn ctl_outlet_class(patch: &Patch, n: &Node) -> bool {
    matches!(n.name.as_str(), "snapshot~" | "threshold~" | "env~")
        || (patch.compat.rules().class_model() == ClassModel::Pd && n.name == "vsnapshot~")
}

/// libpd / pdlang mode only: a control message into an inlet of `rpole~` `rzero~`
/// `rzero_rev~` `cpole~` `czero~` `czero_rev~` sets that inlet's Pd scalar, which the filter reads while the
/// inlet has no signal connection. So:
/// * an inlet fed ONLY by control edges gets a message-driven `sig~ <scalar>` (the scalar's initial value,
///   [`pd_filter_scalar`]) whose signal outlet feeds it, and its control edges are re-pointed into the `sig~`
///   (appended in edge order, as [`insert_binop_vars`]); the static plan and the run-time queue drive that
///   `sig~` as any other;
/// * an inlet that also has a signal connection ignores the float in Pd (probes s2 / s3, no console line):
///   its control edges are dropped (with the message chain that only fed them), with one warning per object.
///
/// Every other object, and hvcc mode, is unchanged.
fn pd_filter_scalar_inlets(patch: &Patch) -> (Patch, Vec<Warning>) {
    let ctl_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| !is_signal_obj(n) || ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    // (filter node, inlet, the sig~'s initial value) and the dropped control edges' filter nodes.
    let mut todo: Vec<(usize, InletIdx, f64)> = Vec::new();
    let mut dropped: Vec<(usize, InletIdx)> = Vec::new();
    for n in &patch.nodes {
        let Some(nin) = pd_scalar_filter(n) else {
            continue;
        };
        for k in (0..nin).map(InletIdx::new) {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == k)
                .collect();
            if !ins.iter().any(|e| ctl_src(e.src_node.untyped())) {
                continue;
            }
            if ins.iter().any(|e| !ctl_src(e.src_node.untyped())) {
                dropped.push((n.index.untyped(), k));
                continue;
            }
            match pd_filter_scalar(n, k.index()) {
                Some(v) => todo.push((n.index.untyped(), k, v)),
                None => continue,
            }
        }
    }
    if todo.is_empty() && dropped.is_empty() {
        return (patch.clone(), Vec::new());
    }
    let mut warns = Vec::new();
    let mut seen = HashSet::new();
    for (d, k) in &dropped {
        let n = patch
            .node(NodeId::from_untyped(*d))
            .expect("filter node exists");
        // A method into inlet 0 is lowered (its carriers, `pd_sigmeth_inlets`): only what Pd ignores is warned about.
        let Some(what) = ignored_sends(patch, n, *k, &ctl_src) else {
            continue;
        };
        if !seen.insert(*d) {
            continue;
        }
        warns.push(Warning::of(super::warn::IGNORED_SIGNAL_MESSAGE, cerr::<Diag>(n,
                &format!(
                    "{} into signal inlet {} of `{}` is ignored (as in Pd: the inlet has a signal connection, \
                     which replaces its scalar)",
                    what, k, n.name
                ),
            ),
        ));
    }
    let mut p = patch.clone();
    let is_dropped = |e: &Edge| {
        dropped.contains(&(e.dst_node.untyped(), e.dst_inlet)) && ctl_src(e.src_node.untyped())
    };
    let mut dead: Vec<usize> = patch
        .edges
        .iter()
        .filter(|e| is_dropped(e))
        .map(|e| e.src_node.untyped())
        .collect();
    p.edges.retain(|e| !is_dropped(e));
    dead.sort_unstable();
    dead.dedup();
    let first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (next, (filt, inlet, v)) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(v)],
            body: Vec::new(),
        });
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(filt) && e.dst_inlet == inlet)
            .cloned()
            .collect();
        p.edges
            .retain(|e| !(e.dst_node == NodeId::from_untyped(filt) && e.dst_inlet == inlet));
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(filt),
            dst_inlet: inlet,
        });
        for e in moved {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(filt)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    remove_dead_msgs(&mut p, dead);
    (p, warns)
}

/// A signal inlet of `vd~` / `delread4~` / `vcf~` / `samphold~` / `bp~` that has a scalar in Pd 0.56-5, which a float
/// sets (`inlet_float`, `iu_floatsignalvalue`) and the DSP chain reads while no signal is connected to the inlet:
/// inlet 0 of each (`CLASS_MAINSIGNALIN`), `vcf~`'s centre-frequency inlet 1 (`src/d_osc.c:311`) and `samphold~`'s
/// control-signal inlet 1 (`src/d_filter.c:515`), both `inlet_new(.., &s_signal, &s_signal)`. `bp~`'s inlets 1-2 and
/// `vcf~`'s inlet 2 are float inlets, not signal ones. Each such scalar starts at 0 (`vcf~`'s creation argument is its
/// q, not inlet 1's value). The unary classes of [`pd_unary_sigscalar`] have such a scalar on inlet 0 too, and `dac~`
/// on every inlet (`dac_new`, `src/d_dac.c`, adds its inlets 1.. with `inlet_new(.., &s_signal, &s_signal)`).
fn pd_sigscalar_inlet(n: &Node, inlet: InletIdx) -> bool {
    n.kind == NodeKind::Object
        && match n.name.as_str() {
            "vd~" | "delread4~" | "bp~" => inlet == InletIdx::new(0),
            "vcf~" | "samphold~" => inlet <= InletIdx::new(1),
            "dac~" => true,
            _ => inlet == InletIdx::new(0) && pd_unary_sigscalar(n),
        }
}

/// libpd / pdlang mode, a `lop~`: the initial scalar of its cutoff inlet 1, the creation cutoff (A_DEFFLOAT, 0 when
/// absent) rounded once to a t_float. `None` for another node, hvcc mode or a non-number argument (its resolve error
/// stands).
fn pd_lop_cutoff_scalar(patch: &Patch, n: &Node) -> Option<f64> {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || n.kind != NodeKind::Object
        || n.name != "lop~"
    {
        return None;
    }
    match n.args.first() {
        None => Some(0.0),
        Some(a) => a.as_num().map(|v| v as f32 as f64),
    }
}

/// libpd / pdlang mode: whether control edge `e` into `osc~` / `phasor~` node `d` is a float into the frequency inlet
/// 0 while a signal is connected there. The inlet is `CLASS_MAINSIGNALIN` (`src/d_osc.c`): a float sets its scalar,
/// which the DSP reads only while no signal is connected, so Pd ignores it (no console post). A source that may also
/// send `ft1` (the phase method) or another word keeps its edge.
fn pd_osc_freq_float(patch: &Patch, d: &Node, e: &Edge, ctl_src: &dyn Fn(usize) -> bool) -> bool {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        || d.kind != NodeKind::Object
        || !matches!(d.name.as_str(), "osc~" | "phasor~")
        || e.dst_inlet != InletIdx::new(0)
        || !ctl_src(e.src_node.untyped())
    {
        return false;
    }
    let sig_in = patch.edges.iter().any(|f| {
        f.dst_node == d.index && f.dst_inlet == InletIdx::new(0) && !ctl_src(f.src_node.untyped())
    });
    let s = src_sends(patch, e.src_node.untyped(), &["ft1"]);
    sig_in && s.float && !s.meth && s.other.is_none()
}

/// The argument a libpd / pdlang-mode argument-less `log~` takes when [`insert_binop_vars`] gives its message-only left
/// inlet a message-driven `sig~` while a signal is connected to its right inlet: Pd's `log_tilde_perform_reversescalar`
/// (a scalar value over a signal base), which `pdlang-codegen`'s `resolve_log` (spelling the same text) reads apart
/// from a user's own `sig~` into that inlet (a vector, `log_tilde_perform`). A symbol no box can spell.
pub(crate) const PD_LOG_MSG_VALUE: &str = "@pd log~ msgvalue";

/// An argument-less `log~` in libpd / pdlang mode (`log_tilde_class`, `CLASS_NOPROMOTELEFT`): a float into its left
/// inlet sets the main inlet's scalar `x_f` (0 at creation), which Pd's DSP reads as a one-sample scalar while no
/// signal is connected (`src/d_ugen.c`), the value of `log_tilde_perform_reversescalar` over a signal base or of
/// `log_tilde_perform_scalar` over the right inlet's scalar.
fn pd_log_noarg(patch: &Patch, n: &Node) -> bool {
    patch.compat.rules().class_model() == ClassModel::Pd
        && n.kind == NodeKind::Object
        && n.name == "log~"
        && n.args.is_empty()
}

/// Whether control node `src` is a message box one of whose messages is a list of two or more atoms (`8 4`,
/// `list 8 4`): Pd's `obj_list` (`src/m_obj.c`) spreads such a list over the receiving box's inlets, the first atom to
/// inlet 0, where a message-driven `sig~` would take only that atom.
pub(crate) fn msg_sends_multi_list(patch: &Patch, src: usize) -> bool {
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return false;
    };
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return false;
    }
    let Ok(sp) = super::msg::split_msg_in(patch.compat, n) else {
        return false;
    };
    sp.local.iter().any(|m| {
        let atoms = match m.first().map(String::as_str) {
            Some("list") => &m[1..],
            _ => &m[..],
        };
        atoms.len() >= 2
            && (atom_float(patch.compat, &atoms[0]).is_some() || atoms[0].starts_with('$'))
    })
}

/// Whether `e` goes into inlet 0 of a [`pd_unary_sigscalar`] class from a control source that sends no float (a method
/// box: `tabread~`'s `set`, `hip~`'s `clear`, ...): such an edge never sets the inlet's scalar.
fn unary_meth_edge(patch: &Patch, e: &Edge) -> bool {
    e.dst_inlet == InletIdx::new(0)
        && patch.node(e.dst_node).is_some_and(|d| {
            d.kind == NodeKind::Object
                && pd_unary_sigscalar(d)
                && !unary_float_src(patch, d, e.src_node.untyped())
        })
        && patch
            .node(e.src_node)
            .is_some_and(|s| !is_signal_obj(s) || ctl_outlet_class(patch, s))
}

/// Whether control node `src` sets the scalar of [`pd_unary_sigscalar`] class `d`'s inlet 0: it may send a float, and
/// it may not send a method of `d`'s inlet 0 that pdlang lowers apart or refuses: `set` of `tabread~` / `tabread4~` /
/// `throw~` (a load-time `set` of a `throw~` is its name, [`sigset::pd_sig_bus_messages`]), `clear` of `delwrite~`,
/// and for `biquad~` a list (its coefficients, `sigbiquad_list`) (a box that may send both, a receive say, keeps the
/// class's own lowering or refusal of a message into it). `s~` / `send~` has no `set` (`sigsend_setup`,
/// `src/d_global.c`): a box sending only `set` there is Pd's post ([`sigset::pd_sig_bus_messages`]).
fn unary_float_src(patch: &Patch, d: &Node, src: usize) -> bool {
    let meths: &[&str] = match d.name.as_str() {
        "tabread~" | "tabread4~" | "throw~" => &["set"],
        "delwrite~" => &["clear"],
        _ => &[],
    };
    let s = src_sends(patch, src, meths);
    s.float
        && !(!meths.is_empty() && s.meth)
        && !(d.name == "biquad~" && src_sends_list(patch, src))
}

/// Whether control node `src` may send a list (`biquad~`'s coefficients): anything but a message box whose messages
/// are each one number or `float` and one number. A bang is an empty list (`pd_defaultbang`), so every object (a
/// `loadbang`, a `metro`, ...) and an empty message may send one.
fn src_sends_list(patch: &Patch, src: usize) -> bool {
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return true;
    };
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return true;
    }
    let Ok(sp) = super::msg::split_msg_in(patch.compat, n) else {
        return true;
    };
    !sp.local.iter().all(|m| match m.as_slice() {
        [t] => atom_float(patch.compat, t).is_some(),
        [f, t] => f == "float" && atom_float(patch.compat, t).is_some(),
        _ => false,
    })
}

/// The objects whose inlet 0 is `CLASS_MAINSIGNALIN` in Pd 0.56-5 and promoted to a signal there (`src/d_ugen.c`
/// `ugen_doit`: a float sets the inlet's scalar, which the DSP chain copies into the inlet's signal while no signal
/// is connected), and which pdlang otherwise lowers with a signal on that inlet only: `src/d_math.c`'s `rsqrt~`
/// `sqrt~` `wrap~` `mtof~` `ftom~` `dbtorms~` `rmstodb~` `dbtopow~` `powtodb~` `exp~` `abs~`, `src/d_osc.c`'s `cos~`,
/// `src/d_array.c`'s `tabread~` / `tabread4~` (the index), `src/d_filter.c`'s `hip~` / `lop~` / `biquad~` (the
/// input), `src/d_ctl.c`'s `env~`, the sinks `dac~` (`src/d_dac.c`), `s~` / `send~` / `throw~` (`src/d_global.c`) and
/// `delwrite~` (`src/d_delay.c`), and a `log~` with a creation argument (`scalarlog_tilde_class`, the scalar base).
/// An argument-less `log~` (`log_tilde_class`) is `CLASS_NOPROMOTELEFT`: Pd does not promote its left scalar, which
/// takes `log_tilde_perform_reversescalar`, so it is not one ([`pd_log_noarg`]).
fn pd_unary_sigscalar(n: &Node) -> bool {
    if n.kind != NodeKind::Object {
        return false;
    }
    if n.name == "log~" {
        return !n.args.is_empty();
    }
    matches!(
        n.name.as_str(),
        "env~"
            | "rsqrt~"
            | "sqrt~"
            | "wrap~"
            | "mtof~"
            | "ftom~"
            | "dbtorms~"
            | "rmstodb~"
            | "dbtopow~"
            | "powtodb~"
            | "exp~"
            | "abs~"
            | "cos~"
            | "tabread~"
            | "tabread4~"
            | "hip~"
            | "lop~"
            | "biquad~"
            | "dac~"
            | "s~"
            | "send~"
            | "throw~"
            | "delwrite~"
    )
}

/// hvcc mode: whether `inlet` is the index inlet (inlet 0) of `tabread~` / `tabread4~`. hvcc's abstractions
/// (`hvcc/interpreters/pd2hv/libs/pd/tabread~.pd`, `tabread4~.pd`) feed their `[inlet~]` to `min~` (the index
/// signal) and to a `__switchcase set` whose no-match outlet is unconnected: a float there goes nowhere, and the
/// reader reads the inlet's signal (the zero buffer while none is connected, so table point 0). A source that may
/// also send `set` keeps its edge ([`unary_float_src`]): `set` re-targets the table.
fn hv_reader_index(patch: &Patch, d: &Node, inlet: InletIdx) -> bool {
    patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc
        && inlet == InletIdx::new(0)
        && d.kind == NodeKind::Object
        && matches!(d.name.as_str(), "tabread~" | "tabread4~")
}

/// hvcc's drop (hvcc mode for env~ / bp~ / samphold~ / vcf~ / vd~ / delread4~, the six raw filters and a float into
/// `tabread~` / `tabread4~`'s index ([`hv_reader_index`]); a pd mode keeps a float into a [`pd_sigscalar_inlet`] with
/// no signal connection, and drops it beside a signal): see [`drop_plain_inlet_messages`].
fn drop_plain_inlet_messages_hvcc(patch: &Patch) -> (Patch, Vec<Warning>) {
    let ctl_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| !is_signal_obj(n) || ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    // libpd / pdlang mode: a float into a signal inlet of `vd~` / `delread4~` / `vcf~` / `samphold~` / `bp~` (and into
    // inlet 0 of the unary classes, [`pd_unary_sigscalar`]) sets that
    // inlet's scalar ([`pd_sigscalar_inlet`]), which `insert_binop_vars` turns into a message-driven `sig~`; only hvcc
    // ignores it. An inlet that also has a signal connection ignores the float in Pd (as for the raw filters), so that
    // one stays a drop.
    let pd_scalar = |d: &Node, inlet: InletIdx| {
        patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
            && pd_sigscalar_inlet(d, inlet)
            && !patch.edges.iter().any(|f| {
                f.dst_node == d.index && f.dst_inlet == inlet && !ctl_src(f.src_node.untyped())
            })
    };
    let into_plain = |e: &Edge| {
        patch
            .node(e.dst_node)
            .map(|d| {
                // A unary class's inlet 0 beside a signal: a float is ignored (dropped here); a method is lowered
                // elsewhere (`tabread~`'s `set`) or by its carriers (`hip~` / `lop~`), and anything else stays
                // refused.
                // (A list into `biquad~` sets its coefficients: such a source keeps its edge, refused as before.)
                let unary = e.dst_inlet >= InletIdx::new(plain_signal_inlets(d))
                    && patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
                    && pd_sigscalar_inlet(d, e.dst_inlet)
                    && !(d.name == "biquad~" && src_sends_list(patch, e.src_node.untyped()));
                let float = unary_float_src(patch, d, e.src_node.untyped());
                let carried = unary
                    && sigmeth_class(d).is_some_and(|(_, _, ms)| {
                        ms.iter()
                            .any(|m| names_meth(patch, e.src_node.untyped(), m))
                    });
                ((e.dst_inlet < InletIdx::new(plain_signal_inlets(d))
                    || (unary && (carried || float))
                    || (hv_reader_index(patch, d, e.dst_inlet) && float))
                    && (!pd_scalar(d, e.dst_inlet) || carried))
                    || pd_osc_freq_float(patch, d, e, &ctl_src)
            })
            .unwrap_or(false)
            && ctl_src(e.src_node.untyped())
    };
    if !patch.edges.iter().any(into_plain) {
        return (patch.clone(), Vec::new());
    }
    let mut warns = Vec::new();
    let mut seen = HashSet::new();
    for e in patch.edges.iter().filter(|e| into_plain(e)) {
        let d = patch.node(e.dst_node).expect("edge target exists");
        // libpd / pdlang mode: a lowered method into inlet 0 has its route / carriers (`pd_sigmeth_inlets`); only
        // what is left ignored is warned about.
        let ignored = if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            match ignored_sends(patch, d, e.dst_inlet, &ctl_src) {
                Some(w) => Some(w),
                None => continue,
            }
        } else {
            None
        };
        if !seen.insert(e.dst_node) {
            continue;
        }
        let text = if matches!(
            d.name.as_str(),
            "rzero~" | "rzero_rev~" | "czero~" | "czero_rev~"
        ) {
            format!(
                "[{}] accepts only signal input. Arguments and control connections are ignored.",
                d.name
            )
        } else if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            // Pd sets the inlet's scalar, which its DSP reads as a constant signal while no signal is connected to
            // the inlet (src/d_ugen.c `ugen_doit`, `dsp_add_scalarcopy`).
            let sig_in = patch.edges.iter().any(|f| {
                f.dst_node == d.index
                    && f.dst_inlet == e.dst_inlet
                    && !ctl_src(f.src_node.untyped())
            });
            let what = ignored.unwrap_or_default();
            if sig_in && what == "a float" {
                format!(
                    "a float into signal inlet {} of `{}` is ignored, as in Pd: a float there sets the inlet's \
                     scalar, which Pd reads only while no signal is connected to the inlet",
                    e.dst_inlet, d.name
                )
            } else if sig_in {
                format!(
                    "{} into signal inlet {} of `{}` is not lowered and is ignored",
                    what, e.dst_inlet, d.name
                )
            } else {
                format!(
                    "a control message into signal inlet {} of `{}` is not lowered and is ignored, although Pd \
                     reads a float there as the inlet's constant signal while no signal is connected to it \
                     (src/d_ugen.c `ugen_doit`)",
                    e.dst_inlet, d.name
                )
            }
        } else if hv_reader_index(patch, d, e.dst_inlet) {
            format!(
                "a float into the index inlet of `{}` is ignored, as hvcc ignores it: the reader reads the inlet's \
                 signal, so with no signal connected it reads table point 0",
                d.name
            )
        } else {
            format!(
                "a control message into signal inlet {} of `{}` is ignored (hvcc: the inlet is a plain \
                 [inlet~]; the inner object reads its signal, zero when none is connected)",
                e.dst_inlet, d.name
            )
        };
        warns.push(Warning::of(
            super::warn::IGNORED_SIGNAL_MESSAGE,
            cerr::<Diag>(d, &text),
        ));
    }
    let pure = |n: &Node| n.kind == NodeKind::Placeholder && n.name == "msg";
    let mut p = patch.clone();
    p.edges.retain(|e| !into_plain(e));
    let mut lost: Vec<usize> = patch
        .edges
        .iter()
        .filter(|e| into_plain(e))
        .map(|e| e.src_node.untyped())
        .collect();
    while let Some(i) = lost.pop() {
        let Some(n) = p.node(NodeId::from_untyped(i)).cloned() else {
            continue;
        };
        if !pure(&n)
            || p.edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(i))
        {
            continue;
        }
        lost.extend(
            p.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(i))
                .map(|e| e.src_node.untyped()),
        );
        p.edges.retain(|e| e.dst_node != NodeId::from_untyped(i));
        p.nodes.retain(|x| x.index != NodeId::from_untyped(i));
    }
    // A zero-buffer inlet left with no (signal) edge gets a `sig~ 0`, in inlet order.
    let mut zero_ins: Vec<(usize, InletIdx)> = patch
        .edges
        .iter()
        .filter(|e| into_plain(e))
        .filter(|e| {
            patch
                .node(e.dst_node)
                .map(zero_buffer_inlet)
                .unwrap_or(false)
        })
        .map(|e| (e.dst_node.untyped(), e.dst_inlet))
        .collect();
    zero_ins.sort_unstable();
    zero_ins.dedup();
    zero_ins.retain(|(d, k)| {
        !p.edges
            .iter()
            .any(|e| e.dst_node == NodeId::from_untyped(*d) && e.dst_inlet == (*k))
    });
    // Past every index of the INPUT patch (a removed message box's index is never reused).
    let first = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (next, (d, k)) in (first..).zip(zero_ins) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(d),
            dst_inlet: k,
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(d)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    (p, warns)
}

/// pd2hv's `PdBinopObject.validate_configuration` for the cyclone COMPARISON binops
/// (`>~` `greaterthan~` ... `notequals~`): an inlet fed ONLY by control connections gets an
/// inserted `var 0` (= `sig~ 0`), every control connection into that inlet re-pointed at its
/// inlet 0 and the var wired into the binop's inlet — the left inlet always, the right inlet
/// only when the binop has no creation arg (with an arg it is the `k` of the `_k` form). The new
/// `sig~` takes the next free node index (pd2hv `add_object` appends it) and its binop's nesting.
/// An inlet with NO connection is left alone (pdlang still refuses it), as is every vanilla
/// binop (`*~` ...). A patch without such an inlet is returned unchanged.
pub fn insert_cyclone_cmp_vars(patch: &Patch) -> Patch {
    // A `snapshot~` / `threshold~` / `env~` outlet is a CONTROL outlet (`-->` in pd2hv).
    // so is a pd-mode `tabplay~`'s right (done) outlet.
    let sig_src = |e: &Edge| {
        patch
            .node(e.src_node)
            .map(|n| {
                is_signal_obj(n)
                    && !ctl_outlet_class(patch, n)
                    && !(patch.compat.rules().graph_rules() == GraphRules::Pd
                        && super::pd_ctl_outlet(n, e.src_outlet))
            })
            .unwrap_or(false)
    };
    let mut todo: Vec<(usize, usize)> = Vec::new();
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || !crate::cyclone_classes::is_cyclone_comparison(&n.name) {
            continue;
        }
        for inlet in 0..2 {
            if inlet == 1 && !n.args.is_empty() {
                continue;
            }
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(inlet))
                .collect();
            if !ins.is_empty() && ins.iter().all(|e| !sig_src(e)) {
                todo.push((n.index.untyped(), inlet));
            }
        }
    }
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut dead: Vec<usize> = Vec::new();
    for (next, (binop, inlet)) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        // sVarf_onMessage ignores a message whose element 0 is not a float,
        // so a `symbol x` / `set 3` message box into the var does nothing: its edge is dropped (and the box, if it
        // fed nothing else, below). Every other control edge is re-pointed in place, in its order.
        let mut kept: Vec<Edge> = Vec::with_capacity(p.edges.len());
        for mut e in std::mem::take(&mut p.edges) {
            if e.dst_node == NodeId::from_untyped(binop) && e.dst_inlet == InletIdx::new(inlet) {
                if patch
                    .node(e.src_node)
                    .is_some_and(|s| symbol_led_msg_in(patch.compat, s))
                {
                    dead.push(e.src_node.untyped());
                    continue;
                }
                e.dst_node = NodeId::from_untyped(next);
                e.dst_inlet = InletIdx::new(0);
            }
            kept.push(e);
        }
        p.edges = kept;
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(binop),
            dst_inlet: InletIdx::new(inlet),
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(binop)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    remove_dead_msgs(&mut p, dead);
    p
}

/// Remove the message boxes whose only job was feeding an edge that was dropped (a `symbol x` /
/// `set 3` box into a binop var), and, transitively, the message boxes that fed only those. A box that still feeds
/// anything else, and every non-message node, stays.
fn remove_dead_msgs(p: &mut Patch, mut dead: Vec<usize>) {
    while let Some(i) = dead.pop() {
        let pure = p
            .node(NodeId::from_untyped(i))
            .map(|n| n.kind == NodeKind::Placeholder && n.name == "msg")
            .unwrap_or(false);
        if !pure
            || p.edges
                .iter()
                .any(|e| e.src_node == NodeId::from_untyped(i))
        {
            continue;
        }
        dead.extend(
            p.edges
                .iter()
                .filter(|e| e.dst_node == NodeId::from_untyped(i))
                .map(|e| e.src_node.untyped()),
        );
        p.edges.retain(|e| e.dst_node != NodeId::from_untyped(i));
        p.nodes.retain(|x| x.index != NodeId::from_untyped(i));
    }
}

/// The VANILLA signal binops pd2hv's `PdBinopObject` covers
/// (`+~ -~ *~ /~ max~ min~ pow~`; the cyclone comparisons keep their own
/// [`insert_cyclone_cmp_vars`]).
pub(crate) const VANILLA_SIG_BINOPS: [&str; 7] = ["+~", "-~", "*~", "/~", "max~", "min~", "pow~"];

/// libpd / pdlang mode: the sub-canvases whose `block~` reblocks them into a region (`lower/unit/region.rs`
/// `is_region_block`: arguments other than none, `64`, overlap 1, no resampling and no offset, and not a block below one
/// tick, a power of two below 64). Empty in hvcc mode.
fn region_canvases(patch: &Patch) -> std::collections::BTreeSet<usize> {
    if patch.compat.rules().graph_rules() == GraphRules::Hvcc {
        return Default::default();
    }
    let reblocks = |n: &Node| {
        let num = |i: usize, ok: &[f64]| match n.args.get(i) {
            None => true,
            Some(Arg::Num(v)) => ok.contains(v),
            Some(Arg::Sym(_)) => false,
        };
        let plain = n.args.len() <= 4
            && num(0, &[0.0, 64.0])
            && num(1, &[0.0, 1.0])
            && num(2, &[0.0, 1.0])
            && num(3, &[0.0]);
        let below_tick = matches!(n.args.first(), Some(Arg::Num(v)) if *v >= 1.0 && *v < 64.0);
        !plain && !below_tick
    };
    patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && n.name == "block~"
                && n.index >= NodeId::from_untyped(crate::pdparse::SUB_BASE)
        })
        .filter(|n| reblocks(n))
        .map(|n| n.index.untyped() / crate::pdparse::SUB_BASE)
        .collect()
}

/// The next free node index of canvas `canvas` in `p` (one past its highest); `first`, the next index past the whole
/// patch that the other inserted nodes take, is moved past it.
fn next_in_canvas(p: &Patch, canvas: usize, first: &mut usize) -> usize {
    let base = canvas * crate::pdparse::SUB_BASE;
    let next = p
        .nodes
        .iter()
        .filter(|n| n.index.untyped() / crate::pdparse::SUB_BASE == canvas)
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(base);
    *first = (*first).max(next + 1);
    next
}

/// libpd / pdlang mode: the number of inlets of a `CLASS_MAINSIGNALIN` class over which Pd's `obj_list` spreads a list
/// into its left inlet, for the classes [`spread_main_lists`] rewrites: a vanilla signal binop and `log~` (two), `dac~`
/// (one per channel, two when it has no argument). None for any other node.
fn main_list_inlets(n: &Node) -> Option<usize> {
    if n.kind != NodeKind::Object {
        return None;
    }
    match n.name.as_str() {
        "dac~" => Some(if n.args.is_empty() { 2 } else { n.args.len() }),
        "log~" => Some(2),
        s if VANILLA_SIG_BINOPS.contains(&s) => Some(2),
        _ => None,
    }
}

/// Whether control node `src` sends lists of two or more numbers that `unpack` spreads as Pd's `obj_list` does: a
/// message box [`msg_sends_multi_list`] holds whose every message is a list of numbers or dollar arguments (`0.25 0.5`,
/// `list $1 2`, `7`), or a `pack` of two or more float arguments (`pack f 0.5`). A box that may also send a method or a
/// symbol atom (`set 3`, `1 foo`, `pack f s`; in the pd modes `2 inf`) is left as it is.
pub(super) fn numeric_list_msg(patch: &Patch, src: usize) -> bool {
    let Some(n) = patch.node(NodeId::from_untyped(src)) else {
        return false;
    };
    if n.kind == NodeKind::Object && n.name == "pack" {
        return n.args.len() >= 2
            && n.args.iter().all(|a| match a {
                Arg::Num(_) => true,
                Arg::Sym(s) => s == "f" || s == "float",
            });
    }
    if !msg_sends_multi_list(patch, src) {
        return false;
    }
    let Ok(sp) = super::msg::split_msg_in(patch.compat, n) else {
        return false;
    };
    sp.local.iter().all(|m| {
        let atoms = match m.first().map(String::as_str) {
            Some("list") => &m[1..],
            _ => &m[..],
        };
        !atoms.is_empty()
            && atoms.iter().all(|t| {
                atom_float(patch.compat, t).is_some()
                    || (t.starts_with('$') && t[1..].parse::<usize>().is_ok())
            })
    })
}

/// libpd / pdlang mode: a message box that sends a list of two or more atoms ([`numeric_list_msg`]) into the left
/// inlet of a vanilla signal binop, `dac~` or `log~` with no signal on that inlet gets a hidden `unpack f f ...` (one
/// `f` per inlet of the box, [`main_list_inlets`]) in its edge's place. Pd's `pd_defaultlist` hands such a list to
/// `obj_list` (`src/m_obj.c`), which sends atoms 2.. to the inlets 1.. in order and then atom 1 to the left inlet, the
/// atoms past the last inlet dropped; the `unpack` sends the same floats (right to left, the left inlet last), each an
/// inlet's own float, which [`insert_binop_vars`] lowers as that inlet's scalar or argument. A float into a signal
/// inlet with a signal connected sets a scalar Pd does not read, so no `unpack` outlet goes there. A patch with no such
/// edge, or an hvcc-mode one, is returned unchanged.
pub(crate) fn spread_main_lists(patch: &Patch) -> Patch {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return patch.clone();
    }
    let sig_into = |dst: usize, inlet: InletIdx| {
        patch.edges.iter().any(|e| {
            e.dst_node == NodeId::from_untyped(dst)
                && e.dst_inlet == inlet
                && patch
                    .node(e.src_node)
                    .is_some_and(|s| is_signal_obj(s) && !ctl_outlet_class(patch, s))
        })
    };
    // (edge position, inlet count)
    let todo: Vec<(usize, usize)> = patch
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.dst_inlet == InletIdx::new(0) && numeric_list_msg(patch, e.src_node.untyped())
        })
        .filter_map(|(i, e)| {
            let k = main_list_inlets(patch.node(e.dst_node)?)?;
            (!sig_into(e.dst_node.untyped(), InletIdx::new(0))).then_some((i, k))
        })
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let per_canvas = !patch.canvases.is_empty();
    let regions = region_canvases(patch);
    for (pos, k) in todo {
        let e = patch.edges[pos].clone();
        let canvas = e.dst_node.untyped() / crate::pdparse::SUB_BASE;
        let next = if (per_canvas && canvas == 0) || regions.contains(&canvas) {
            next_in_canvas(&p, canvas, &mut first)
        } else {
            first += 1;
            first - 1
        };
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "unpack".to_string(),
            args: vec![Arg::Sym("f".to_string()); k],
            body: Vec::new(),
        });
        if let Some(m) = patch.nesting.get(&e.dst_node).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        // The message box's edge keeps its place in the fan-out, now into the `unpack`.
        p.edges[pos].dst_node = NodeId::from_untyped(next);
        for inlet in 0..k {
            if inlet > 0 && sig_into(e.dst_node.untyped(), InletIdx::new(inlet)) {
                continue;
            }
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(next),
                src_outlet: OutletIdx::new(inlet),
                dst_node: e.dst_node,
                dst_inlet: InletIdx::new(inlet),
            });
        }
    }
    p
}

/// pd2hv's control -> signal conversion at a VANILLA signal binop's
/// inlet, BEFORE the control layer and the signal walk see the patch:
/// * LEFT inlet fed ONLY by control connections -> a `var 0` (pdlang's message-driven `sig~ 0`, the same
///   heavy `var`) whose signal outlet feeds the left inlet;
/// * RIGHT inlet of a binop WITHOUT a creation arg, fed only by control -> the same `var 0`;
/// * RIGHT inlet of a binop WITH a numeric creation arg, fed only by control (hv2ir's `fc`:
///   `__var~f` k = the arg + `__varread~f` into inlet 1 of the two-signal op) -> a `sig~ <arg>` into the
///   right inlet and the arg removed from the binop (it becomes the two-signal `ff` op) — only when the
///   left inlet carries a signal (else the shape is left as it was);
/// * the re-pointed control connections are APPENDED to the edge list (pd2hv appends the new connection
///   and removes the old one): that is the order hvcc's receivers fan out in (hvcc_gen_C.txt:
///   HeavyTest's `r Osc1` calls `s Send1` before the var).
///
/// An inlet with a mixed signal + control feed, an unconnected inlet, a non-numeric arg: unchanged (their
/// earlier diagnostics stand). A patch with no such inlet is returned unchanged (byte-identical).
///
/// libpd / pdlang mode: a message box's list into the left inlet of a binop, `dac~` or `log~` is first spread over the
/// box's inlets ([`spread_main_lists`]), so each inlet takes its own float here.
pub fn insert_binop_vars(patch: &Patch) -> Patch {
    let spread = spread_main_lists(patch);
    let patch = &spread;
    // For `-~` `/~` `max~` `min~`, pd2hv's k is 0.0 when the first argument
    // is not a number (with its warning, [`binop_arg_warnings`]) and when there is no argument; with nothing on
    // the right inlet that is hv2ir's `f_` with `__var_k~f` 0 (L25): exactly `<op> 0`.
    let defaulted;
    let patch = if patch.nodes.iter().any(|n| bf5_zero_arg(patch, n)) {
        let mut p = patch.clone();
        for n in p.nodes.iter_mut() {
            if bf5_zero_arg(patch, n) {
                if n.args.is_empty() {
                    n.args.push(Arg::Num(0.0));
                } else {
                    n.args[0] = Arg::Num(0.0);
                }
            }
        }
        defaulted = p;
        &defaulted
    } else {
        patch
    };
    let sig_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| is_signal_obj(n) && !ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    // (binop node, inlet, the var's init value, clear the binop's arg)
    let mut todo: Vec<(usize, usize, f64, bool)> = Vec::new();
    // pd2hv's k of an arg-less binop is 0.0: an arg-less `+~` / `-~` with NOTHING
    // on its right inlet is hv2ir's `f_` identity (k = 0, lines 101-126: one left connection
    // passes through, several become `__add~f(c0, rest)`), i.e. exactly `+~ 0` / `-~ 0`.
    let mut zero_k: Vec<usize> = Vec::new();
    // Argument-less `log~`s whose left var makes them Pd's reverse scalar form ([`PD_LOG_MSG_VALUE`]).
    let mut log_rev: Vec<usize> = Vec::new();
    for n in &patch.nodes {
        // and the six cyclone comparisons (the same `PdBinopObject`); their control-only
        // inlets without a creation arg were already converted by `insert_cyclone_cmp_vars`.
        let cmp = crate::cyclone_classes::is_cyclone_comparison(&n.name);
        // libpd / pdlang mode: the FFT-family block units (lower/unit.rs) take a float on a signal inlet as a
        // constant signal (Pd's `inlet_float` on a signal inlet: the main inlet 0, and the `inlet_new(.., &s_signal,
        // &s_signal)` inlet 1), the same message-driven `sig~` as a binop's.
        let unit = patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
            && matches!(
                n.name.as_str(),
                "fft~" | "ifft~" | "rfft~" | "rifft~" | "framp~" | "vd~" | "delread4~"
            );
        // libpd / pdlang mode: `vcf~` / `samphold~` / `bp~` and the unary classes ([`pd_unary_sigscalar`]) take a
        // float on a signal inlet as that inlet's scalar ([`pd_sigscalar_inlet`]), a message-driven `sig~` that starts
        // at 0 whatever the creation arguments; so does an argument-less `log~`'s left inlet ([`pd_log_noarg`]).
        let sigscalar = patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
            && n.kind == NodeKind::Object
            && (matches!(n.name.as_str(), "vcf~" | "samphold~" | "bp~")
                || pd_unary_sigscalar(n)
                || pd_log_noarg(patch, n));
        let unit = unit || sigscalar;
        // libpd / pdlang mode: `lop~`'s cutoff inlet 1 is a signal inlet with a scalar that starts at the creation
        // cutoff (`signalinlet_new(&x->x_obj, f)`, `siglop_new`, src/d_filter.c), which a float sets
        // ([`pd_lop_cutoff_scalar`]): an inlet 1 fed only by sources of numbers gets a message-driven `sig~ <cutoff>`.
        if let Some(fc) = pd_lop_cutoff_scalar(patch, n) {
            let right: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
                .collect();
            // A source that may send a word (`[symbol x(`, `[bang(`: Pd's `inlet_wrong` post) keeps the edges.
            if !right.is_empty()
                && right.iter().all(|e| {
                    !sig_src(e.src_node.untyped())
                        && src_sends(patch, e.src_node.untyped(), &[]).other.is_none()
                })
            {
                todo.push((n.index.untyped(), 1, fc, false));
            }
        }
        if n.kind != NodeKind::Object
            || !(VANILLA_SIG_BINOPS.contains(&n.name.as_str()) || cmp || unit)
        {
            continue;
        }
        let ins = |inlet: InletIdx| -> Vec<&Edge> {
            patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
                .collect()
        };
        let ctl_only =
            |es: &[&Edge]| !es.is_empty() && es.iter().all(|e| !sig_src(e.src_node.untyped()));
        let left = ins(InletIdx::new(0));
        // A unary class's scalar needs a source that may send a float ([`unary_meth_edge`] for the others).
        // A list of two or more atoms into a `log~`'s left inlet that [`spread_main_lists`] leaves (a box that may send
        // a symbol atom, a signal on the left inlet) keeps its edge, refused by the control plan by name.
        let left_ctl = ctl_only(&left)
            && (!pd_unary_sigscalar(n) || left.iter().any(|e| !unary_meth_edge(patch, e)))
            && !(n.name == "log~"
                && left
                    .iter()
                    .any(|e| msg_sends_multi_list(patch, e.src_node.untyped())));
        // pd2hv inserts the `var 0` into a LEFT inlet with NO connection
        // too (`len(conns_left) == 0`): the left operand is 0 (`-~` `/~` `max~` `min~` only).
        // and the six cyclone comparisons.
        let left_none = left.is_empty() && is_bf5_binop(&n.name);
        if left_ctl || left_none {
            todo.push((n.index.untyped(), 0, 0.0, false));
        }
        let right = ins(InletIdx::new(1));
        if right.is_empty()
            && n.args.is_empty()
            && matches!(n.name.as_str(), "+~" | "-~")
            && !left.is_empty()
            && (left_ctl || left.iter().all(|e| sig_src(e.src_node.untyped())))
        {
            zero_k.push(n.index.untyped());
        }
        if sigscalar {
            if ctl_only(&right) && pd_sigscalar_inlet(n, InletIdx::new(1)) {
                todo.push((n.index.untyped(), 1, 0.0, false));
            }
            // `dac~ 1 2 3`'s inlets 2.. are signal inlets with a scalar too.
            if n.name == "dac~" {
                let mut more: Vec<usize> = patch
                    .edges
                    .iter()
                    .filter(|e| e.dst_node == n.index && e.dst_inlet >= InletIdx::new(2))
                    .map(|e| e.dst_inlet.index())
                    .collect();
                more.sort_unstable();
                more.dedup();
                for inlet in more {
                    if ctl_only(&ins(InletIdx::new(inlet))) {
                        todo.push((n.index.untyped(), inlet, 0.0, false));
                    }
                }
            }
            if left_ctl
                && pd_log_noarg(patch, n)
                && right.iter().any(|e| sig_src(e.src_node.untyped()))
            {
                log_rev.push(n.index.untyped());
            }
        } else if ctl_only(&right) {
            if n.args.is_empty() {
                todo.push((n.index.untyped(), 1, 0.0, false));
            } else if (n.args.len() == 1 || cmp) && !unit {
                // A comparison reads only obj_args[0] (an extra argument
                // is ignored, batch 19 lt14), and an unconnected left inlet is pd2hv's `var 0`, a signal.
                let left_sig = left_ctl
                    || left_none
                    || (!left.is_empty() && left.iter().all(|e| sig_src(e.src_node.untyped())));
                if let (Some(k), true) = (n.args[0].as_num(), left_sig) {
                    todo.push((n.index.untyped(), 1, k, true));
                }
            }
        }
    }
    if todo.is_empty() && zero_k.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    for b in &zero_k {
        if let Some(n) = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(*b))
        {
            n.args = vec![Arg::Num(0.0)];
        }
    }
    let mut first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    // libpd / pdlang mode with sub-patches: a node's index names its canvas (`SUB_BASE` per canvas), so the var of a
    // root-canvas binop takes the next free root index, not one past the highest index of the whole patch (that is the
    // last sub-patch's range, which would put the var, and so its binop's signal input, in that sub-patch's sort). The
    // vars of a sub-patch's binops keep the numbering the models of the sub-patch tree (`hv_snap_order`) are written
    // against.
    // A binop inside a reblocked canvas (a region) takes that canvas's next free index too: the region's members and
    // the owner of its inner graph are read from the index, and its run reads the var's value cell.
    let per_canvas = patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
        && !patch.canvases.is_empty();
    let regions = region_canvases(patch);
    let mut dead: Vec<usize> = Vec::new();
    for (binop, inlet, k, clear) in todo {
        let canvas = binop / crate::pdparse::SUB_BASE;
        let next = if (per_canvas && canvas == 0) || regions.contains(&canvas) {
            next_in_canvas(&p, canvas, &mut first)
        } else {
            first += 1;
            first - 1
        };
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(k)],
            body: Vec::new(),
        });
        if clear {
            if let Some(b) = p
                .nodes
                .iter_mut()
                .find(|n| n.index == NodeId::from_untyped(binop))
            {
                b.args.clear();
            }
        }
        // The var -> inlet connection first, then every re-pointed control connection, all
        // appended (in the inlet's connection order); the old ones removed.
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| {
                e.dst_node == NodeId::from_untyped(binop) && e.dst_inlet == InletIdx::new(inlet)
            })
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(binop) && e.dst_inlet == InletIdx::new(inlet))
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(binop),
            dst_inlet: InletIdx::new(inlet),
        });
        let bf2 = patch
            .node(NodeId::from_untyped(binop))
            .map(|b| is_bf5_binop(&b.name))
            .unwrap_or(false);
        for e in moved {
            // sVarf_onMessage ignores a message whose element 0 is not a
            // float, so a `symbol x` / `set 3` message box into the var does nothing: its edge is dropped (and
            // the box, if it fed nothing else, below).
            if bf2
                && patch
                    .node(e.src_node)
                    .is_some_and(|s| symbol_led_msg_in(patch.compat, s))
            {
                dead.push(e.src_node.untyped());
                continue;
            }
            // A unary class's method source stays on its inlet 0 (`tabread~`'s `set`), or goes when its carriers
            // take the method (`hip~` / `lop~`).
            if inlet == 0 && unary_meth_edge(&p, &e) {
                let carried = p
                    .node(NodeId::from_untyped(binop))
                    .is_some_and(|b| sigmeth_class(b).is_some());
                if !carried {
                    p.edges.push(e);
                }
                continue;
            }
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(binop)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        // The `sig~` in front of the main inlet of a class whose place in Pd's DSP chain shows in its output (the
        // order of `env~`'s control output among other such outlets, a bus or delay line read before or after it is
        // written) is no Pd object: Pd's class holds the float as its inlet's scalar, so the class is a source of the
        // sort at its own place. The pd-mode DSP-order models drop the nodes this list marks.
        if inlet == 0
            && patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd
            && patch.node(NodeId::from_untyped(binop)).is_some_and(|b| {
                matches!(
                    b.name.as_str(),
                    "env~" | "s~" | "send~" | "throw~" | "delwrite~" | "vd~" | "delread4~"
                )
            })
        {
            p.tabosc_scalar_sigs.push(NodeId::from_untyped(next));
        }
    }
    for b in &log_rev {
        if let Some(n) = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(*b))
        {
            n.args = vec![Arg::Sym(PD_LOG_MSG_VALUE.to_string())];
        }
    }
    remove_dead_msgs(&mut p, dead);
    p
}

/// A `clip~` whose CONTROL inlets 1 (lower) / 2 (upper) take message edges. In libpd / pdlang mode each such inlet gets a
/// message-driven `sig~` ([`pd_clip_cells`]) and the `clip~` stays, lowered as Pd's `CLIP_DO`, which takes its bounds in
/// either order. In hvcc mode it is
/// hvcc's libs/pd/clip~.pd taken literally:
/// `inlet~ -> [min~ $2] -> [max~ $1] -> outlet~`, inlet 1 into the RIGHT inlet of the `max~`, inlet 2 into the right inlet of the
/// `min~`, `$1` = lower (default 0), `$2` = upper (default 1). Each of the two binops then has a creation argument AND control
/// messages in its right inlet (hv2ir's `fc`), which [`insert_binop_vars`] (run next) turns into a message-driven `sig~ <arg>`
/// feeding the right inlet, exactly as it does for a user-written `min~ 1` / `max~ 0`. The `max~` keeps the clip~'s node index
/// (its outlet carries the clip~'s edges), the `min~` is appended. Only the shape hvcc builds and the queue can drive is rewritten:
/// signal edges only into inlet 0 (at least one), control edges only into inlets 1 / 2, numeric or absent creation arguments;
/// anything else (a `clip~` with no control edge, a signal into inlet 1 / 2, a control edge into inlet 0, a symbol argument) is
/// returned unchanged and keeps its diagnostics. A patch with no such `clip~` is returned unchanged.
pub fn expand_clip_controls(patch: &Patch) -> Patch {
    let sig_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| is_signal_obj(n) && !ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    let mut todo: Vec<(usize, f64, f64)> = Vec::new();
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || n.name != "clip~" {
            continue;
        }
        let into = |inlet: InletIdx| -> Vec<&Edge> {
            patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == inlet)
                .collect()
        };
        let (i0, i1, i2) = (
            into(InletIdx::new(0)),
            into(InletIdx::new(1)),
            into(InletIdx::new(2)),
        );
        let any_other = patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet > InletIdx::new(2));
        let arg = |k: usize, d: f64| -> Option<f64> {
            match n.args.get(k) {
                None => Some(d),
                Some(a) => a.as_num().filter(|v| v.is_finite()),
            }
        };
        // Vanilla Pd's missing upper bound is 0 (`clip_new`'s `A_DEFFLOAT`), hvcc's abstraction's is 1.
        let hi_default = if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
            0.0
        } else {
            1.0
        };
        let (Some(lo), Some(hi)) = (arg(0, 0.0), arg(1, hi_default)) else {
            continue;
        };
        if any_other
            || (i1.is_empty() && i2.is_empty())
            || i0.is_empty()
            || !i0.iter().all(|e| sig_src(e.src_node.untyped()))
            || !i1
                .iter()
                .chain(i2.iter())
                .all(|e| !sig_src(e.src_node.untyped()))
        {
            continue;
        }
        todo.push((n.index.untyped(), lo, hi));
    }
    if todo.is_empty() {
        return patch.clone();
    }
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Pd {
        return pd_clip_cells(patch, &todo);
    }
    let mut p = patch.clone();
    // The `min~` of a `clip~` inside a reblocked canvas (a region) is a member of that canvas: it takes the canvas's
    // next free index. Every other one is appended past the highest index of the patch.
    let regions = region_canvases(patch);
    let mut first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (clip, lo, hi) in todo {
        let canvas = clip / crate::pdparse::SUB_BASE;
        let min_idx = if regions.contains(&canvas) {
            next_in_canvas(&p, canvas, &mut first)
        } else {
            first += 1;
            first - 1
        };
        // The clip~ box becomes the `max~ $1` (its outlet edges stay as they are); the `min~ $2` is new.
        if let Some(n) = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(clip))
        {
            n.name = "max~".to_string();
            n.args = vec![Arg::Num(lo)];
        }
        p.nodes.push(Node {
            index: NodeId::from_untyped(min_idx),
            kind: NodeKind::Object,
            name: "min~".to_string(),
            args: vec![Arg::Num(hi)],
            body: Vec::new(),
        });
        for e in p.edges.iter_mut() {
            if e.dst_node == NodeId::from_untyped(clip) {
                match e.dst_inlet.index() {
                    // inlet~ -> min~ left
                    0 => e.dst_node = NodeId::from_untyped(min_idx),
                    // the upper threshold -> min~ right
                    2 => {
                        e.dst_node = NodeId::from_untyped(min_idx);
                        e.dst_inlet = InletIdx::new(1);
                    }
                    // the lower threshold -> max~ right (the clip~ node itself)
                    _ => {}
                }
            }
        }
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(min_idx),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(clip),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(clip)).cloned() {
            p.nesting.insert(NodeId::from_untyped(min_idx), m);
        }
    }
    p
}

/// The argument [`pd_clip_cells`] gives a `clip~` bound that a `sig~` carries; codegen's `resolve.rs` spells the same
/// text (`PD_CLIP_CELL`) and reads the bound from that inlet. A symbol no box can spell.
pub(crate) const PD_CLIP_CELL: &str = "@pd clip~ cell";

/// libpd / pdlang mode, the `clip~`s [`expand_clip_controls`] selected (`(node, lower, upper)`, Pd's defaults 0 / 0): each
/// bound inlet that takes control edges gets a message-driven `sig~ <bound>` (the queue writes the floats into its value
/// cell, read at the block start as Pd's `clip_perform` reads `x_lo` / `x_hi`), wired into that inlet, its control edges
/// re-pointed into the `sig~` in edge order (a symbol-led message box is dropped, as [`insert_binop_vars`] drops it for
/// a binop's var), and the bound's argument becomes [`PD_CLIP_CELL`]. The `clip~` keeps its box, so the codegen lowers
/// Pd's `CLIP_DO` with the cells as its bounds, in either order. A `sig~` takes the index [`insert_binop_vars`] would
/// give a var of a binop in the same canvas.
fn pd_clip_cells(patch: &Patch, todo: &[(usize, f64, f64)]) -> Patch {
    let mut p = patch.clone();
    let per_canvas = !patch.canvases.is_empty();
    let regions = region_canvases(patch);
    let mut first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut dead: Vec<usize> = Vec::new();
    for &(clip, lo, hi) in todo {
        let canvas = clip / crate::pdparse::SUB_BASE;
        for (inlet, v) in [(1usize, lo), (2usize, hi)] {
            let moved: Vec<Edge> = p
                .edges
                .iter()
                .filter(|e| {
                    e.dst_node == NodeId::from_untyped(clip) && e.dst_inlet == InletIdx::new(inlet)
                })
                .cloned()
                .collect();
            if moved.is_empty() {
                continue;
            }
            let var = if (per_canvas && canvas == 0) || regions.contains(&canvas) {
                next_in_canvas(&p, canvas, &mut first)
            } else {
                first += 1;
                first - 1
            };
            p.nodes.push(Node {
                index: NodeId::from_untyped(var),
                kind: NodeKind::Object,
                name: "sig~".to_string(),
                args: vec![Arg::Num(v)],
                body: Vec::new(),
            });
            if let Some(n) = p
                .nodes
                .iter_mut()
                .find(|n| n.index == NodeId::from_untyped(clip))
            {
                while n.args.len() < inlet {
                    n.args.push(Arg::Num(0.0));
                }
                n.args[inlet - 1] = Arg::Sym(PD_CLIP_CELL.to_string());
            }
            p.edges.retain(|e| {
                !(e.dst_node == NodeId::from_untyped(clip) && e.dst_inlet == InletIdx::new(inlet))
            });
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(var),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(clip),
                dst_inlet: InletIdx::new(inlet),
            });
            for e in moved {
                if patch
                    .node(e.src_node)
                    .is_some_and(|s| symbol_led_msg_in(patch.compat, s))
                {
                    dead.push(e.src_node.untyped());
                    continue;
                }
                p.edges.push(Edge {
                    src_node: e.src_node,
                    src_outlet: e.src_outlet,
                    dst_node: NodeId::from_untyped(var),
                    dst_inlet: InletIdx::new(0),
                });
            }
            if let Some(m) = patch.nesting.get(&NodeId::from_untyped(clip)).cloned() {
                p.nesting.insert(NodeId::from_untyped(var), m);
            }
        }
    }
    remove_dead_msgs(&mut p, dead);
    p
}

/// A `lop~` (TralfamadorianDelay's `r Orbit1Length -> lop~ 0.6`) is a `PdLibSignalGraph`, whose `validate_configuration`
/// adds a `var 0` in front of
/// its inlet 0 when that inlet has CONTROL connections and no signal connection, and re-points the control connections
/// to the var (appended, in the inlet's connection order). pdlang's message-driven `sig~ 0` is that var, so the rewrite is the
/// one [`insert_binop_vars`] does for a signal binop's left inlet: the `sig~ 0` takes the control edges, a signal edge `sig~ ->
/// lop~` replaces them. Only `lop~` is rewritten (its creation cutoff and inlet 1 are untouched; `hip~` and the other
/// `PdLibSignalGraph`s keep their earlier diagnostics until a row proves them); an inlet 0 with any signal edge, or none, is
/// left as it was. A patch with no such `lop~` is returned unchanged.
pub fn expand_lop_controls(patch: &Patch) -> Patch {
    let sig_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| is_signal_obj(n) && !ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    let todo: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "lop~")
        .filter(|n| {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
                .collect();
            !ins.is_empty() && ins.iter().all(|e| !sig_src(e.src_node.untyped()))
        })
        .map(|n| n.index.untyped())
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let first = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (next, lop) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(lop) && e.dst_inlet == InletIdx::new(0))
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(lop) && e.dst_inlet == InletIdx::new(0))
        });
        // HP21: the var -> inlet connection first, then every re-pointed control connection, all appended.
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(lop),
            dst_inlet: InletIdx::new(0),
        });
        for e in moved {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(lop)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        // The `sig~ 0` is no Pd object: Pd's `lop~` holds the float as its inlet's scalar (`CLASS_MAINSIGNALIN`), so
        // the `lop~` is a source of Pd's DSP sort at its own place. The pd-mode DSP-order models drop the nodes this
        // list marks (`codegen` lower/delay.rs, read through `tabosc_scalar_sigs` in pd modes only).
        p.tabosc_scalar_sigs.push(NodeId::from_untyped(next));
    }
    p
}

/// libpd / pdlang mode: a `clip~` whose main (signal) inlet 0 takes message edges only. Pd's `clip~` is
/// `CLASS_MAINSIGNALIN`, so a float sent to inlet 0 is that inlet's scalar, which Pd copies into a full vector every tick
/// (`d_ugen.c` `dsp_add_scalarcopy`): exactly the output of a `sig~` holding the float. The rewrite is the one
/// [`expand_lop_controls`] makes for `lop~`: a message-driven `sig~ 0` takes the control edges and feeds the inlet, which
/// the queue already drives. It runs before [`expand_clip_controls`], so control edges into inlets 1 / 2 then compose with
/// it (a signal into inlet 0, control into the bounds). Only a `clip~` of the top-level canvas is rewritten: hvcc mode,
/// an inlet 0 with a signal edge, a message box that is not a single float (a `bang` or a symbol is a Pd error at
/// `clip~`), a `clip~` in a sub-patch or a `block~` region, and every other signal-only class keep their diagnostics; a
/// patch with no such `clip~` is returned unchanged.
pub fn expand_clip_main_controls(patch: &Patch) -> Patch {
    if patch.compat.rules().signal_inlet_rule() == SignalInletRule::Hvcc {
        return patch.clone();
    }
    let sig_src = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|n| is_signal_obj(n) && !ctl_outlet_class(patch, n))
            .unwrap_or(false)
    };
    let todo: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "clip~")
        // The top-level canvas only: a `clip~` in a sub-patch or a `block~` region keeps its refusal.
        .filter(|n| n.index < NodeId::from_untyped(crate::pdparse::SUB_BASE))
        .filter(|n| {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
                .collect();
            // A message box that is not one float (a `bang`, a symbol, a list) is a Pd error at `clip~` ("no method for
            // ..."), which a `sig~` would swallow: it keeps the refusal.
            let float_only = |i: usize| match patch.node(NodeId::from_untyped(i)) {
                Some(s) if s.kind == NodeKind::Placeholder && s.name == "msg" => {
                    s.body.len() == 1 && atom_float(patch.compat, &s.body[0]).is_some()
                }
                _ => true,
            };
            !ins.is_empty()
                && ins
                    .iter()
                    .all(|e| !sig_src(e.src_node.untyped()) && float_only(e.src_node.untyped()))
        })
        .map(|n| n.index.untyped())
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    // The new box belongs to the top-level canvas, like the `clip~` it feeds.
    let first = p
        .nodes
        .iter()
        .filter(|n| n.index < NodeId::from_untyped(crate::pdparse::SUB_BASE))
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (next, clip) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(clip) && e.dst_inlet == InletIdx::new(0))
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(clip) && e.dst_inlet == InletIdx::new(0))
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(clip),
            dst_inlet: InletIdx::new(0),
        });
        for e in moved {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(clip)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    p
}

/// The signal binops whose unconnected-inlet, non-number-argument and symbol-message
/// forms pdlang lowers as pd2hv does.
/// They are the six cyclone comparisons ([`is_bf5_binop`]), `+~` and `*~` (the
/// same `PdBinopObject` and the same hv2ir `ff` / `fc` / `f_` forms; `*~` with k = 0 is hv2ir's removed object),
/// and `pow~`, the last vanilla binop (the same `PdBinopObject`, the same
/// `ff` / `fc` / `f_` forms, never an identity: `pow~ 1` is a real pow; never removed for k = 0: that is `*~` only) through
/// [`is_bf5_binop`].
pub(crate) const BF5_SIG_BINOPS: [&str; 7] = ["+~", "-~", "*~", "/~", "max~", "min~", "pow~"];

/// A signal binop that gets pd2hv's unconnected-left var,
/// its k = 0 default, its symbol-message drop and the `fc` form: the four of [`BF5_SIG_BINOPS`] and the six cyclone
/// comparisons (`lessthan~` ... and their `<~` / `cyclone/` spellings), which are the same pd2hv `PdBinopObject`.
pub(crate) fn is_bf5_binop(name: &str) -> bool {
    BF5_SIG_BINOPS.contains(&name) || crate::cyclone_classes::is_cyclone_comparison(name)
}

/// A message box with ONE message whose element 0 is a symbol word (`symbol x`,
/// `set 3`, `foo`; not a number, `bang`, `stop` or a `$N`), in hvcc mode's reading of a number.
#[cfg(test)]
pub(crate) fn symbol_led_msg(n: &Node) -> bool {
    symbol_led_msg_in(crate::pdparse::CompatMode::Hvcc, n)
}

/// A message box with ONE message whose element 0 is a symbol word (`symbol x`, `set 3`, `foo`; not a number as
/// `compat` reads it, `bang`, `stop` or a `$N`): hvcc's sVarf ignores it, and Pd's float inlet drops it (in the pd
/// modes `inf` is such a word). In the pd modes a one-float list (`list 0.5`) is no such message: Pd's `inlet_list`
/// and `pd_defaultlist` (src/m_obj.c at f009fd8d) hand it to the inlet as its float.
pub(crate) fn symbol_led_msg_in(compat: crate::pdparse::CompatMode, n: &Node) -> bool {
    if n.kind != NodeKind::Placeholder || n.name != "msg" {
        return false;
    }
    if compat.rules().message_rules() == MessageRules::Pd
        && matches!(n.body.as_slice(), [l, v] if l == "list" && atom_float(compat, v).is_some())
    {
        return false;
    }
    if n.body.iter().any(|t| t.contains(',') || t.contains(';')) {
        return false;
    }
    match n.body.first() {
        Some(t) => {
            atom_float(compat, t).is_none()
                && !matches!(t.as_str(), "bang" | "stop")
                && !t.starts_with('$')
                && !t.starts_with("\\$")
                && t.chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false)
        }
        None => false,
    }
}

/// A first argument Python's `float()` rejects (so pd2hv warns and uses 0):
/// conservatively a token that starts with a letter and is not `inf` / `infinity` / `nan` (which `float()`
/// accepts; hvcc then rejects them later, batch 10 sb29 / sb30).
fn non_number_arg(a: &Arg) -> bool {
    match a {
        Arg::Num(_) => false,
        Arg::Sym(s) => {
            let l = s.trim_start_matches(['+', '-']).to_ascii_lowercase();
            s.chars()
                .next()
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
                && !matches!(l.as_str(), "inf" | "infinity" | "nan")
        }
    }
}

/// A `-~` `/~` `max~` `min~` whose k pd2hv sets to 0: a non-number first argument, or no
/// argument with NOTHING on the right inlet (a control-only right inlet keeps its var).
fn bf5_zero_arg(p: &Patch, n: &Node) -> bool {
    if n.kind != NodeKind::Object || !is_bf5_binop(&n.name) {
        return false;
    }
    match n.args.first() {
        Some(a) => non_number_arg(a),
        None => !p
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1)),
    }
}

/// pd2hv's warning for a non-number first argument of `-~` `/~` `max~` `min~`
/// (`"<arg>" cannot be resolved to a number. Defaulting to zero.`), one per object, as `pdlang: warning:` lines
/// ([`binop_arg_warnings_named`]'s).
pub fn binop_arg_warnings(patch: &Patch) -> Vec<String> {
    binop_arg_warnings_named(patch)
        .iter()
        .map(Warning::line)
        .collect()
}

/// The host annotations of a send / receive (`params.rs`, `hvinit.rs`): words with a meaning on the host path.
const HOST_ANNOTATIONS: [&str; 4] = ["@hv_param", "@hv_event", "@raw", "@owl"];

/// libpd / pdlang mode: the words after the name of a `s` / `send` / `r` / `receive` / `r~` / `receive~` / `throw~`
/// box are dropped, one `extra-arguments` warning per box naming them. Pd's constructors take one `A_DEFSYM`
/// (`send_new`, `receive_new`: src/x_connective.c 286-299, 348-366; `sigreceive_new`, `sigthrow_new`:
/// src/d_global.c 223-229, 396-399 at f009fd8d) and `pd_typedmess` drops the arguments past the last one it reads
/// without a post (src/m_class.c 1094-1156); a number after the name of a control `s` / `send` / `r` / `receive`
/// (`[r foo 3]`, which hvcc reads as a receiver priority) is such a word too. A box is kept as it is (its refusal
/// unchanged) when a word after its name is a host annotation ([`HOST_ANNOTATIONS`], read by the host path), or a
/// number after an `r~` / `receive~` / `throw~` name, or its name is not a symbol. `s~` / `send~` / `catch~` read a channel count after the name (`A_DEFFLOAT`:
/// a symbol there fails the box's creation in Pd), so they are not touched. hvcc mode drops the words hvcc ignores
/// instead ([`drop_hvcc_bus_words`]) and nothing else.
///
/// The same holds for the arguments an `array` or `text` box's constructor never reads (Pd posts `warning: ...
/// ignoring extra argument: ...` and builds the box without them, [`xargs`]): they are dropped with one
/// `extra-arguments` warning per box when the box without them is one pdlang builds. And for the arguments past the
/// last one a typed creator reads (the control unops, `f` / `float` / `i` / `int` / `spigot` / `moses` / `swap` /
/// `change`, `stripnote`, `makenote`, the `mtof~` / `ftom~` families, `biquad~`'s sixth on: `xargs::typed_reads`),
/// which Pd drops without a post: one `extra-arguments` warning per box, and the box keeps what Pd reads, so the
/// class checks after this pass see the box Pd builds.
pub fn drop_extra_bus_words(patch: &Patch) -> (Patch, Vec<Warning>) {
    if patch.compat.rules().message_rules() == MessageRules::Hvcc {
        return drop_hvcc_bus_words(patch);
    }
    let mut out: Option<Patch> = None;
    let mut warns = Vec::new();
    for (k, n) in patch.nodes.iter().enumerate() {
        if let Some(xargs::Extra { keep, class, posts }) = xargs::extra_words(n) {
            let words: Vec<String> = n.args[keep..].iter().map(xargs::word).collect();
            let mut read = vec![n.name.clone()];
            read.extend(n.args[..keep].iter().map(xargs::word));
            let (what, verb, them) = if words.len() == 1 {
                (format!("the extra argument `{}`", words[0]), "is", "it")
            } else {
                (
                    format!("the extra arguments `{}`", words.join(" ")),
                    "are",
                    "them",
                )
            };
            let why = if posts {
                format!(
                    "Pd's `{}` posts \"ignoring extra argument\" and builds the box without {}",
                    class, them
                )
            } else {
                let reads = match keep {
                    0 => "reads no creation argument".to_string(),
                    1 => "reads only its first creation argument".to_string(),
                    k => format!("reads only its first {} creation arguments", k),
                };
                format!(
                    "Pd's `{}` {} and ignores {} without a post",
                    class, reads, them
                )
            };
            warns.push(Warning::of(
                super::warn::EXTRA_ARGUMENTS,
                cerr::<Diag>(
                    n,
                    &format!(
                        "{} after `{}` {} ignored ({})",
                        what,
                        read.join(" "),
                        verb,
                        why
                    ),
                ),
            ));
            out.get_or_insert_with(|| patch.clone()).nodes[k]
                .args
                .truncate(keep);
            continue;
        }
        let bus = matches!(
            n.name.as_str(),
            "s" | "send" | "r" | "receive" | "r~" | "receive~" | "throw~"
        );
        if n.kind != NodeKind::Object || !bus || n.args.len() < 2 {
            continue;
        }
        let Some(Arg::Sym(name)) = n.args.first() else {
            continue;
        };
        // A number after a control bus's name is a word Pd drops too (`receive_new` / `send_new` read one symbol);
        // after an `r~` / `throw~` name it stays refused.
        let control = matches!(n.name.as_str(), "s" | "send" | "r" | "receive");
        let mut words = Vec::new();
        for a in &n.args[1..] {
            match a {
                Arg::Sym(s) if !HOST_ANNOTATIONS.contains(&s.as_str()) => {
                    words.push(xargs::word(a))
                }
                Arg::Num(_) if control => words.push(xargs::word(a)),
                _ => break,
            }
        }
        if words.len() != n.args.len() - 1 {
            continue;
        }
        let what = if words.len() == 1 {
            format!(
                "the word `{}` after the name `{}` is ignored",
                words[0], name
            )
        } else {
            format!(
                "the words `{}` after the name `{}` are ignored",
                words.join(" "),
                name
            )
        };
        warns.push(Warning::of(
            super::warn::EXTRA_ARGUMENTS,
            cerr::<Diag>(
                n,
                &format!("{} (Pd's `{}` reads only its name)", what, n.name),
            ),
        ));
        out.get_or_insert_with(|| patch.clone()).nodes[k]
            .args
            .truncate(1);
    }
    (out.unwrap_or_else(|| patch.clone()), warns)
}

/// hvcc mode: the words after the name of a `s` / `send` / `r` / `receive` box that hvcc ignores are dropped, one
/// `extra-arguments` warning per box naming them. pd2hv's send reads its name and, as the second word, `@hv_param` /
/// `@hv_event` (`PdSendObject.py` 41-50); its receive reads its name and, as the second word, `@hv_param`,
/// `@hv_event` or a priority, the word's `int()` when that is not zero (`PdReceiveObject.py` 52-63: `int()` of a word
/// that is not an integer raises and is caught, so `[r x w]`, `[r x 2.5]` and `[r x 0]` are plain receives); both
/// read `@raw` / `@owl` anywhere. Every other word is ignored. A box is kept as it is (its refusal unchanged) when a
/// word after its name starts with `@`, when it is a receive whose second word is a non-zero integer (a priority), or
/// when its name is not a symbol. `r~` / `throw~` and the other signal buses are not touched.
fn drop_hvcc_bus_words(patch: &Patch) -> (Patch, Vec<Warning>) {
    let mut out: Option<Patch> = None;
    let mut warns = Vec::new();
    for (k, n) in patch.nodes.iter().enumerate() {
        let recv = matches!(n.name.as_str(), "r" | "receive");
        let send = matches!(n.name.as_str(), "s" | "send");
        if n.kind != NodeKind::Object || !(recv || send) || n.args.len() < 2 {
            continue;
        }
        let Some(Arg::Sym(name)) = n.args.first() else {
            continue;
        };
        let flag = n.args[1..]
            .iter()
            .any(|a| matches!(a, Arg::Sym(s) if s.starts_with('@')));
        let priority = recv && matches!(n.args[1], Arg::Num(v) if v.fract() == 0.0 && v != 0.0);
        if flag || priority {
            continue;
        }
        let words: Vec<String> = n.args[1..].iter().map(xargs::word).collect();
        let what = if words.len() == 1 {
            format!(
                "the word `{}` after the name `{}` is ignored",
                words[0], name
            )
        } else {
            format!(
                "the words `{}` after the name `{}` are ignored",
                words.join(" "),
                name
            )
        };
        let reads = if recv {
            "its name and a second word that is `@hv_param`, `@hv_event` or a non-zero integer priority"
        } else {
            "its name and a second word that is `@hv_param` or `@hv_event`"
        };
        warns.push(Warning::of(
            super::warn::EXTRA_ARGUMENTS,
            cerr::<Diag>(
                n,
                &format!("{} (hvcc's `{}` reads only {})", what, n.name, reads),
            ),
        ));
        out.get_or_insert_with(|| patch.clone()).nodes[k]
            .args
            .truncate(1);
    }
    (out.unwrap_or_else(|| patch.clone()), warns)
}

/// [`binop_arg_warnings`] as `binop-argument` warnings.
pub fn binop_arg_warnings_named(patch: &Patch) -> Vec<Warning> {
    patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && is_bf5_binop(&n.name))
        .filter_map(|n| match n.args.first() {
            Some(a @ Arg::Sym(s)) if non_number_arg(a) => Some(Warning::of(
                super::warn::BINOP_ARGUMENT,
                cerr::<Diag>(
                    n,
                    &format!(
                        "\"{}\" cannot be resolved to a number. Defaulting to zero.",
                        s
                    ),
                ),
            )),
            _ => None,
        })
        .collect()
}

/// hvcc's GUI value objects, as pd2hv builds them, BEFORE the control layer sees the
/// patch. A GUI whose hvcc reading is proven is rewritten; every other GUI is left exactly as it
/// was, so its refusal fires unchanged.
/// * `floatatom` (libs/pd/floatatom.pd `inlet -> f $1 -> outlet`; hvcc's generated C
///   initialises that `__var` to 0.0, measured) -> `f` (init 0).
/// * `nbx` `hsl` `vsl` `hradio` `vradio` `knob`, and `popmenu` in hvcc mode (
///   `inlet -> float 0 -> outlet`; no limits, no init flag, no clamping) -> `float 0`.
/// * `bng` / `tgl` keep their library expansions; only their names are
///   cleared here (the names become the `send` / `receive` below). So do the old dials `hdl` /
///   `vdl` in libpd / pdlang mode, whose body [`dial::lower_pd_dials`] lowers next.
/// * a send name -> a new `send NAME` fed from the GUI's outlet 0, a receive name -> a new
///   `receive NAME` into its inlet 0 (`__create_send_recv`: added after every `#X connect`
///   of the canvas, all sends first, then all receives, each in object order). `empty` / `-` =
///   no name; a symbolatom's names are IGNORED by pd2hv.
/// * a GUI that is fed (an edge or a receive name) but has no outgoing connection and no send
///   name is inert (its value is never read), and an unconnected `symbolatom` is inert (
///   `symbol $1` = `symbol symbolatom`, a var nothing reads; in libpd / pdlang mode one without both a send name and
///   a receive name the patch sends to) -> a comment. A fully unconnected
///   floatatom / IEM GUI is not inert: it becomes its library body (`f` / `float 0`).
///
/// Not proven, so left as it was: a name that is a number or holds `$` / `\` / `"` / a space; a
/// record too short for pd2hv's index (an IndexError in hvcc); a connection to an inlet / from
/// an outlet other than 0; send name == receive name; a receive name with no in-patch sender
/// whose GUI has no outgoing connection (one with an outgoing connection is kept, whatever its output reaches: its
/// generated `receive` is a host receiver), or with a second receiver (the receiver order of the generated receives is not
/// modelled); a GUI with a send name whose outlet also feeds a message box with `;` / `,` parts
/// (pd2hv adds remote sends before the GUI sends, augment_remote after).
///
/// libpd / pdlang mode lowers two of those shapes as Pd runs them (docs/DESIGN-host-gui.md section 7):
/// * a GUI with no send name and no outgoing connection, its receive name sent to or not, has no effect (it outputs
///   only to its outlet): a comment, whose receive name stays a host entry under the host-fed GUI rule;
/// * an `hsl` `vsl` `nbx` `hradio` `vradio` whose send name is its receive name, its init flag clear and nothing wired
///   into it ([`echo_start_value`]): its body `float <start>` behind a generated `receive NAME -> [route bang set]`
///   (a bang outputs, a float or `set` only stores) and a generated `send NAME`, beside the name's plain receives
///   (Pd's bind order orders them).
///
/// In libpd / pdlang mode the result then goes through [`canvasmeth::lower_pd_canvas_methods`] (the messages sent
/// to a canvas name `pd-<name>`) and [`lower_pd_sends`] (Pd's synchronous `;` and `list store` sends); hvcc mode is
/// unchanged.
///
/// Then, libpd / pdlang mode: the chains that never send on a headless device and the display chains, where they hold
/// a box pdlang refuses ([`neverfire::never_fires`]).
///
/// Last, every mode: the boxes [`drop_inert_boxes`] drops.
///
/// Under `-fhost-gui` before the lowering set the box table (`host::gui_table_pending`: the driver's receive checks),
/// the passes do not know which boxes the host addresses: their warnings are kept from the output, and the lowering's
/// own run, which knows them, emits its own.
pub fn desugar_gui(patch: &Patch) -> Patch {
    let run = || {
        drop_inert_boxes(without_stale_gui_cells(neverfire::never_fires(
            patch,
            desugar_gui_rewrites(patch),
        )))
    };
    if super::host::gui_table_pending() {
        super::warn::collect(run).0
    } else {
        run()
    }
}

mod neverfire;

mod xargs;

mod extload;

/// Drop every box the class check (`classes::check_node_class`) would refuse that has no connection, no name and no
/// effect without input (`classes::dropped_box`), each with its [`super::warn::DROPPED_BOX`] warning
/// ([`super::warn::emit`]): the box becomes a comment (a `#X text` placeholder), so every node keeps its index and no
/// later stage sees it. A patch with no such box is returned as it is. Under `-fhost-gui` a listed box and every box
/// a listed box feeds is kept (`gui_keep_set`, empty without the flag).
pub(crate) fn drop_inert_boxes(mut patch: Patch) -> Patch {
    let keep = super::host::gui_keep_set(&patch);
    let drops: Vec<(usize, Warning)> = patch
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| !keep.contains(&n.index.untyped()))
        .filter(|(_, n)| super::classes::check_node_class(&patch, n, true, false).is_err())
        .filter_map(|(i, n)| super::classes::dropped_box(&patch, n).map(|w| (i, w)))
        .collect();
    for (i, w) in drops {
        let n = &mut patch.nodes[i];
        n.kind = NodeKind::Placeholder;
        n.name = "text".to_string();
        n.args.clear();
        n.body.clear();
        super::warn::emit(w);
    }
    patch
}

/// [`desugar_gui`]'s rewrites.
fn desugar_gui_rewrites(patch: &Patch) -> Patch {
    // libpd / pdlang mode: a `samplerate~` not yet renamed (the lowering's first rewrite, `pd_class_aliases`, does it
    // for every driver path) is a control object, whatever its name ends in.
    let renamed;
    let patch = if super::samplerate::has_raw_samplerate(patch) {
        renamed = super::samplerate::lower_pd_samplerate(patch);
        &renamed
    } else {
        patch
    };
    let p = desugar_gui_hvcc(patch);
    let unfed = unfed_symbol_atoms(&p);
    for &i in &unfed {
        if let Some(n) = p.node(NodeId::from_untyped(i)) {
            super::warn::emit(host_symbol_receive_warning(n));
        }
    }
    if p.compat.rules().class_model() == ClassModel::Hvcc {
        return symbolatom_hvcc(p);
    }
    let p = trace::lower_pd_traces(&dial::lower_pd_dials(&lower_pd_list_atoms(
        lower_pd_symbol_atoms(drop_unfed_symbol_atoms(p, &unfed)),
    )));
    // `-fhost-gui` last: a listed `tgl` as Pd's toggle, a listed slider at its creation value, a listed `bng` counted
    // (a patch without one is unchanged).
    // Then the IEM GUIs' methods sent from a message box (`iemmeth`, a patch without one is unchanged).
    // The messages to a canvas name are read before the `;` parts become sends (`canvasmeth`).
    let p = super::host::lower_listed_tgls(iemmeth::lower_pd_iemgui_methods(
        patch,
        &super::vu::lower_pd_vu_receive(&lower_pd_values(&extload::lower_ext_loadbang(
            &lower_iemgui_init(
                patch,
                &lower_pd_sends(&canvasmeth::lower_pd_canvas_methods(&lower_pd_msg_dollar0(
                    &lower_pd_dollar0_msgs(&p),
                ))),
            ),
        ))),
    ));
    super::host::lower_listed_atom_boxes(super::host::lower_listed_bngs(
        super::host::start_listed_sliders(p),
    ))
}

/// libpd / pdlang mode: each message-box token that is a constant once its `$0` is realised
/// ([`super::dollsym::pd_msg_dollar0`]: a whole `$0` is `0`, `$0-x` is `0-x`) is rewritten to it, so the static
/// schedule and the run-time queue read Pd's value, a `;` part's receiver `$0-r` included (a constant send to `0-r`,
/// [`lower_pd_sends`]). A symbol that also holds a `$N` (N >= 1) is left as it is ([`super::dollsym::pd_dollsym`]
/// realises its `$0` where dollar symbols are read). Every other patch is returned unchanged.
fn lower_pd_msg_dollar0(patch: &Patch) -> Patch {
    if patch.compat.rules().message_rules() == MessageRules::Hvcc {
        return patch.clone();
    }
    let mut out: Option<Patch> = None;
    for (k, m) in patch.nodes.iter().enumerate() {
        if m.kind != NodeKind::Placeholder || m.name != "msg" {
            continue;
        }
        if !m
            .body
            .iter()
            .any(|t| super::dollsym::pd_msg_dollar0(t).is_some())
        {
            continue;
        }
        let p = out.get_or_insert_with(|| patch.clone());
        p.nodes[k].body = m
            .body
            .iter()
            .map(|t| super::dollsym::pd_msg_dollar0(t).unwrap_or_else(|| t.clone()))
            .collect();
    }
    out.unwrap_or_else(|| patch.clone())
}

/// The value a `[$0]` box (an object box whose text is its canvas's `$0`, which the loader resolved: Pd's `[float]` of
/// that value) sends to message box `m` when it is `m`'s every source: `Some(v)` when every connection into `m` comes
/// from outlet 0 of one such box `z` and every connection into `z` (none at all included) reaches its inlet 0 from a
/// box that sends only bangs (`prims::pd_bang_only_src`), so `z` sends `v` every time it sends.
fn pd_dollar0_src(patch: &Patch, m: &Node) -> Option<f32> {
    let mut src: Option<usize> = None;
    for e in patch.edges.iter().filter(|e| e.dst_node == m.index) {
        if e.dst_inlet != InletIdx::new(0)
            || e.src_outlet != OutletIdx::new(0)
            || src.is_some_and(|s| s != e.src_node.untyped())
        {
            return None;
        }
        src = Some(e.src_node.untyped());
    }
    let z = patch.node(NodeId::from_untyped(src?))?;
    if !z.args.is_empty() {
        return None;
    }
    let v = super::float_obj_value(z)?;
    // A `[$0]` nothing feeds never sends (nor does the box): the realised name is still the one Pd would use.
    patch
        .edges
        .iter()
        .filter(|e| e.dst_node == z.index)
        .all(|e| e.dst_inlet == InletIdx::new(0) && super::prims::pd_bang_only_src(patch, e))
        .then_some(v)
}

/// libpd / pdlang mode: a message box `m` whose every source is a `[$0]` box fed only by bangs ([`pd_dollar0_src`])
/// receives that canvas's `$0` as its `$1` each time, so a symbol atom holding `$1` inside a longer token (`$1-NAME`,
/// a `;` part's receiver `\; $1-NAME const 0` included) is that symbol with `$1` realised (Pd's
/// `binbuf_realizedollsym`, `src/m_binbuf.c` ~530, at message time): the box is rewritten with the name, so the
/// `;` part becomes a constant send ([`lower_pd_sends`]). A box with any other dollar symbol (`$2-x`, `$0-x`) is left
/// as it is (the message's own reading realises it: [`lower_pd_msg_dollar0`], the static schedule's dollar symbols).
/// Every other patch is returned unchanged.
fn lower_pd_dollar0_msgs(patch: &Patch) -> Patch {
    if patch.compat.rules().message_rules() == MessageRules::Hvcc {
        return patch.clone();
    }
    let embedded = |t: &str| {
        let d = t.strip_prefix('\\').unwrap_or(t);
        d != "$1" && d.contains('$')
    };
    let mut out: Option<Patch> = None;
    for (k, m) in patch.nodes.iter().enumerate() {
        if m.kind != NodeKind::Placeholder || m.name != "msg" || !m.body.iter().any(|t| embedded(t))
        {
            continue;
        }
        // Only `$1` may be realised: every `$` of an embedded token is a `$1` not followed by a digit.
        let only_one = m.body.iter().filter(|t| embedded(t)).all(|t| {
            let d = t.replace("\\$", "$");
            d.match_indices('$').all(|(i, _)| {
                d[i + 1..].starts_with('1') && !d[i + 2..].starts_with(|c: char| c.is_ascii_digit())
            })
        });
        if !only_one {
            continue;
        }
        let Some(v) = pd_dollar0_src(patch, m) else {
            continue;
        };
        let text = num_token(v as f64);
        let p = out.get_or_insert_with(|| patch.clone());
        p.nodes[k].body = m
            .body
            .iter()
            .map(|t| {
                if embedded(t) {
                    t.replace("\\$1", &text).replace("$1", &text)
                } else {
                    t.clone()
                }
            })
            .collect();
    }
    out.unwrap_or_else(|| patch.clone())
}

/// The `symbolatom` / `listbox` boxes whose receive name never fires: a plain name nothing in the patch sends to (no
/// `s` / `send` with an input, no `;` part of a message box, no GUI's send name, and nothing that sends to a name
/// chosen at run time), on a box with no incoming connection. The host cannot send there: its messages are floats
/// and bangs (`pdlang_host_send`), and a symbol / list box takes a symbol / list. Such a box never outputs, so in the
/// pd modes [`drop_unfed_symbol_atoms`] turns it into a comment; hvcc mode keeps it as pd2hv builds it, its names
/// ignored ([`symbolatom_hvcc`]). Each gets a [`super::warn::HOST_SYMBOL_RECEIVE`] warning. A box with an incoming
/// connection keeps its refusal: its in-patch behaviour is not lowered.
fn unfed_symbol_atoms(p: &Patch) -> Vec<usize> {
    let atoms: Vec<(usize, String)> = p
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Placeholder && matches!(n.name.as_str(), "symbolatom" | "listbox")
        })
        .filter(|n| !p.edges.iter().any(|e| e.dst_node == n.index))
        .filter_map(|n| match gui_name(n.body.get(5).map(|s| s.as_str()), "-") {
            Ok(Some(r)) => Some((n.index.untyped(), r)),
            _ => None,
        })
        .collect();
    if atoms.is_empty() || super::host::runtime_named_sender(p) {
        return Vec::new();
    }
    let mut senders: HashSet<String> = HashSet::new();
    for n in &p.nodes {
        if is_send_obj(n) {
            if p.edges.iter().any(|e| e.dst_node == n.index) {
                match super::qbus_name(n) {
                    Ok(nm) => {
                        senders.insert(nm);
                    }
                    Err(_) => return Vec::new(),
                }
            }
        } else if super::msg::is_seq_msg_in(p.compat, n) {
            match super::msg::split_msg_in(p.compat, n) {
                Ok(sp) => senders.extend(sp.remote.into_iter().map(|(r, _)| r)),
                Err(_) => return Vec::new(),
            }
        } else if n.kind == NodeKind::Placeholder
            && matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox")
        {
            match gui_name(n.body.get(6).map(|s| s.as_str()), "-") {
                Ok(Some(s)) => {
                    senders.insert(s);
                }
                Ok(None) => {}
                Err(_) => return Vec::new(),
            }
        } else if n.kind == NodeKind::Object {
            if let Some((_, si, _)) = GUI_NAME_ARGS.iter().find(|(k, _, _)| *k == n.name) {
                match n.args.get(*si) {
                    Some(Arg::Sym(s)) if s != "empty" => {
                        senders.insert(s.clone());
                    }
                    _ => {}
                }
            }
        }
    }
    atoms
        .into_iter()
        .filter(|(_, r)| !senders.contains(r))
        .map(|(i, _)| i)
        .collect()
}

/// The [`super::warn::HOST_SYMBOL_RECEIVE`] warning of one of [`unfed_symbol_atoms`]'s boxes.
fn host_symbol_receive_warning(n: &Node) -> Warning {
    let what = if n.name == "listbox" {
        "list"
    } else {
        "symbol"
    };
    Warning::of(super::warn::HOST_SYMBOL_RECEIVE, cerr::<Diag>(n,
            &format!(
                "the receive name `{}` of a {} box never fires: nothing in the patch sends to it and the host \
                 sends floats and bangs only, so the box never outputs",
                n.body.get(5).map(|s| s.as_str()).unwrap_or(""),
                what
            ),
        ),
    )
}

/// libpd / pdlang mode: each of [`unfed_symbol_atoms`]'s boxes (they never output) becomes a comment, its outgoing
/// connections dropped; every node keeps its index.
fn drop_unfed_symbol_atoms(mut p: Patch, unfed: &[usize]) -> Patch {
    if unfed.is_empty() {
        return p;
    }
    for n in p
        .nodes
        .iter_mut()
        .filter(|n| unfed.contains(&n.index.untyped()))
    {
        n.name = "text".to_string();
        n.args.clear();
        n.body.clear();
    }
    p.edges.retain(|e| !unfed.contains(&e.src_node.untyped()));
    p
}

/// libpd / pdlang mode: each `symbolatom` that is fed (a connection into it or a receive name) and whose outlet or
/// send name is used, rewritten as Pd's symbol atom box
/// (src/g_text.c `gatom_new`, `gatom_bang` at f009fd8d; docs/DESIGN-control-runtime.md section 19): a `symbol` box
/// whose body is [`super::symvals::PD_SYMATOM_TAG`] (its expansion is [`super::symvals::PD_SYMATOM`]), a generated
/// `send NAME` from its outlet for a send name (`pd_symbol` to the name's receivers; Pd gives the box no outlet then)
/// and a generated `receive NAME` into its inlet for a receive name (`pd_bind` where the box is created; Pd gives it
/// no inlet then), each tagged [`GUI_GEN_TAG`] with the box. A receive name nothing sends to was dropped before
/// ([`drop_unfed_symbol_atoms`]). Left as it is (the class check refuses it,
/// [`super::symvals::PD_SYMBOLATOM_REFUSAL`]): a box with neither an outgoing connection nor a send name (a display,
/// the display-chain and inert passes' case), one nothing feeds (it never outputs: the never-fires pass drops it with
/// its warning), a name that is no plain symbol, a send name equal to its receive name
/// (Pd's "atom with same send/receive name" post on every output), a connection into a box with a receive name or out
/// of one with a send name, a port other than 0, and a box `-fhost-gui` lists. A patch without such a box is
/// returned unchanged.
fn lower_pd_symbol_atoms(patch: Patch) -> Patch {
    let todo = fed_pd_atom_boxes(&patch, "symbolatom");
    if todo.is_empty() {
        return patch;
    }
    let mut p = patch;
    for (i, recv, send) in todo {
        let n = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(i))
            .expect("symbolatom");
        n.kind = NodeKind::Object;
        n.name = "symbol".to_string();
        n.args.clear();
        n.body = vec![super::symvals::PD_SYMATOM_TAG.to_string()];
        wire_atom_box_names(&mut p, i, "symbolatom", recv, send);
    }
    p
}

/// libpd / pdlang mode: each `listbox` that is fed (a connection into it or a receive name) and whose outlet or send
/// name is used, rewritten as Pd's list box (src/g_text.c `gatom_list`, `gatom_set`, `gatom_bang` at f009fd8d;
/// docs/DESIGN-control-runtime.md section 19): a `[t a]` whose body is [`super::host::PD_LISTBOX_TAG`] (the static
/// schedule runs it as the box, `Sim::pd_listbox`; the run-time queue names it [`super::host::PD_LISTBOX`],
/// `QSim::pd_listbox_q`), its send and receive names generated boxes as [`lower_pd_symbol_atoms`] makes them (Pd's
/// `pd_list` to the send name's receivers is a `send` object's message). The boxes left as they are, and so refused,
/// are [`lower_pd_symbol_atoms`]'s, with [`super::host::PD_LISTBOX_REFUSAL`]. A patch without such a box is returned
/// unchanged.
fn lower_pd_list_atoms(patch: Patch) -> Patch {
    let todo = fed_pd_atom_boxes(&patch, "listbox");
    if todo.is_empty() {
        return patch;
    }
    let mut p = patch;
    for (i, recv, send) in todo {
        let n = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(i))
            .expect("listbox");
        n.kind = NodeKind::Object;
        n.name = "t".to_string();
        n.args = vec![Arg::Sym("a".into())];
        n.body = vec![super::host::PD_LISTBOX_TAG.to_string()];
        wire_atom_box_names(&mut p, i, "listbox", recv, send);
    }
    p
}

/// The `cls` boxes (`symbolatom` or `listbox`) of `patch` that [`lower_pd_symbol_atoms`] / [`lower_pd_list_atoms`]
/// lower, each with its receive and send name.
fn fed_pd_atom_boxes(patch: &Patch, cls: &str) -> Vec<(usize, Option<String>, Option<String>)> {
    let listed: HashSet<usize> = super::host::listed_gui_boxes()
        .iter()
        .filter_map(|b| b.node)
        .collect();
    let mut todo: Vec<(usize, Option<String>, Option<String>)> = Vec::new();
    for n in &patch.nodes {
        if n.kind != NodeKind::Placeholder || n.name != cls || listed.contains(&n.index.untyped()) {
            continue;
        }
        let tok = |i: usize| n.body.get(i).map(|s| s.as_str());
        let (Ok(recv), Ok(send)) = (gui_name(tok(5), "-"), gui_name(tok(6), "-")) else {
            continue;
        };
        let into = patch.edges.iter().filter(|e| e.dst_node == n.index);
        let from = patch.edges.iter().filter(|e| e.src_node == n.index);
        let has_in = into.clone().next().is_some();
        let has_out = from.clone().next().is_some();
        if (send.is_some() && send == recv)
            || (recv.is_some() && has_in)
            || (send.is_some() && has_out)
            || !(has_out || send.is_some())
            || !(has_in || recv.is_some())
            || into.clone().any(|e| e.dst_inlet != InletIdx::new(0))
            || from.clone().any(|e| e.src_outlet != OutletIdx::new(0))
        {
            continue;
        }
        todo.push((n.index.untyped(), recv, send));
    }
    todo
}

/// The generated boxes of atom box `i` (class `cls`, already rewritten): a `send NAME` from its outlet for a send
/// name and a `receive NAME` into its inlet for a receive name, each tagged [`GUI_GEN_TAG`] with the box.
fn wire_atom_box_names(
    p: &mut Patch,
    i: usize,
    cls: &str,
    recv: Option<String>,
    send: Option<String>,
) {
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    for (class, name, out) in [("send", send, true), ("receive", recv, false)] {
        let Some(name) = name else { continue };
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: class.to_string(),
            args: vec![Arg::Sym(name)],
            body: vec![GUI_GEN_TAG.to_string(), cls.to_string(), i.to_string()],
        });
        let (src, dst) = if out { (i, next) } else { (next, i) };
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(src),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(dst),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = p.nesting.get(&NodeId::from_untyped(i)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        next += 1;
    }
}

/// hvcc mode: a `symbolatom` that survived the inert pass (it has a connection) is libs/pd/symbolatom.pd, a `__var`
/// started as hash(`symbolatom`) (see [`HV_SYMATOM`]); pd2hv ignores its send / receive fields. The libpd / pdlang
/// modes lower it as Pd's symbol atom box ([`lower_pd_symbol_atoms`]).
fn symbolatom_hvcc(mut p: Patch) -> Patch {
    for n in p.nodes.iter_mut() {
        if n.kind == NodeKind::Placeholder && n.name == "symbolatom" {
            n.kind = NodeKind::Object;
            n.name = HV_SYMATOM.to_string();
            n.args.clear();
            n.body.clear();
        }
    }
    p
}

// ---------------------------------------------------------------------------------------------
// Vanilla Pd's `value` / `v` in libpd / pdlang mode
// (pure-data f009fd8d src/x_connective.c:1572-1708; docs/DESIGN-control-runtime.md section "value").
// ---------------------------------------------------------------------------------------------

/// The hidden node that stands for Pd's `vcommon` of one name (its one arg): the float every `value <name>`
/// box shares, `pd_bind`-ed to the name, so a float sent to the name sets it (`vcommon_float`). [`lower_pd_values`]
/// adds it behind a generated `[r <name>]`; the run-time queue (qsim.rs) stores a float into the name's cell.
pub(crate) const PD_VCOMMON: &str = "@pd vcommon";

/// Is `n` a `value` / `v` box?
pub(crate) fn is_pd_value_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "value" | "v")
}

/// The name of a `value <name>` box pdlang lowers (one plain symbol argument that is not a number), else
/// `None` (the run-time queue refuses the box, [`pd_value_shape_refusal`]).
pub(crate) fn pd_value_name(n: &Node) -> Option<String> {
    if !is_pd_value_box(n) {
        return None;
    }
    match n.args.as_slice() {
        [Arg::Sym(s)] if plain_symbol(s) && s.parse::<f64>().is_err() => Some(s.clone()),
        _ => None,
    }
}

/// The `value` name of a named `value` box ([`pd_value_name`]) or of a [`PD_VCOMMON`] node, else `None`.
pub(crate) fn pd_value_or_vcommon_name(n: &Node) -> Option<String> {
    if n.kind == NodeKind::Object && n.name == PD_VCOMMON {
        return match n.args.as_slice() {
            [Arg::Sym(s)] => Some(s.clone()),
            _ => None,
        };
    }
    pd_value_name(n)
}

/// A `value` / `v` box with no name: Pd gives it a right inlet (`symbol2`) that renames it at run time and
/// it shares the empty-name variable until then.
pub(crate) const PD_VALUE_RENAME_REFUSAL: &str =
    "a `value` with no name (Pd's right inlet renames it at run time, `value_symbol2`) is not lowered in libpd / \
     pdlang mode";
/// A `value` / `v` box whose arguments are not one plain symbol name.
pub(crate) const PD_VALUE_ARGS_REFUSAL: &str =
    "a `value` whose arguments are not one plain symbol name (a number, a `$`, a quote or a second argument) is not \
     lowered in libpd / pdlang mode";
/// A connection into a named `value`'s right inlet (Pd gives a named box one inlet).
pub(crate) const PD_VALUE_INLET_REFUSAL: &str =
    "a connection into a named `value`'s inlet 1 (Pd gives a named `value` one inlet; only a box with no name has the \
     renaming right inlet) is not lowered in libpd / pdlang mode";
/// A `send <recv>` message into a `value` (Pd's `value_send`).
pub(crate) const PD_VALUE_SEND_REFUSAL: &str =
    "a `send` message into `value` (Pd's `value_send`, the value to a receive name) is not lowered in libpd / pdlang \
     mode";
/// A symbol, or a message with another selector (e.g. `symbol2`, the rename method), into a `value`.
pub(crate) const PD_VALUE_SYMBOL_REFUSAL: &str =
    "a symbol or a message with a selector other than bang / float / list into `value` (Pd has no method for it, or \
     `symbol2` renames the box at run time) is not lowered in libpd / pdlang mode";

/// Why a `value` / `v` box is not lowered by its shape alone (no name, its arguments, a connection into
/// inlet 1), or `None`. The run-time queue and the pd-mode route check it for every box.
pub(crate) fn pd_value_shape_refusal(patch: &Patch, n: &Node) -> Option<&'static str> {
    if !is_pd_value_box(n) {
        return None;
    }
    if n.args.is_empty() {
        return Some(PD_VALUE_RENAME_REFUSAL);
    }
    if pd_value_name(n).is_none() {
        return Some(PD_VALUE_ARGS_REFUSAL);
    }
    if patch
        .edges
        .iter()
        .any(|e| e.dst_node == n.index && e.dst_inlet != InletIdx::new(0))
    {
        return Some(PD_VALUE_INLET_REFUSAL);
    }
    None
}

/// The node whose queue cell holds the float of `value` name `name`: the name's first-created box (Pd's
/// `value_get` creates the `vcommon` there), or `fallback` when no box has the name.
pub(crate) fn pd_value_cell_node(patch: &Patch, name: &str, fallback: usize) -> usize {
    patch
        .nodes
        .iter()
        .filter(|n| pd_value_name(n).as_deref() == Some(name))
        .min_by_key(|n| pd_bind_serial(patch, n.index.untyped()))
        .map_or(fallback, |n| n.index.untyped())
}

/// Pd's `vcommon` binding of each `value` name, for libpd / pdlang mode (desugar_gui's last step).
/// Every `value <name>` box shares ONE float per name (qsim.rs keys the cell on the name), so no rewrite is needed for
/// that; but the `vcommon` is `pd_bind`-ed to the name when the FIRST box of that name is created (`value_get`,
/// x_connective.c), so a float that an in-patch `[s <name>]` (or a `;` part, which `lower_pd_sends` made one) sends to
/// the name sets the value, among the name's receivers in Pd's bind order. For every name that has such a sender, a
/// generated `[r <name>]` (bound where that first box is created: desugar_gui's body tag, `pd_bind_serial`) feeds a
/// [`PD_VCOMMON`] node of the name. A name with no in-patch sender gets none (no host receiver is added). A patch
/// without a named `value` box is returned unchanged.
pub(crate) fn lower_pd_values(patch: &Patch) -> Patch {
    let mut first: Vec<(String, usize)> = Vec::new();
    for n in &patch.nodes {
        if let Some(name) = pd_value_name(n) {
            if !first.iter().any(|(m, _)| *m == name) {
                let b = pd_value_cell_node(patch, &name, n.index.untyped());
                first.push((name, b));
            }
        }
    }
    let sent: HashSet<String> = patch
        .nodes
        .iter()
        .filter(|n| is_send_obj(n))
        .filter_map(|n| match n.args.first() {
            Some(Arg::Sym(s)) => Some(s.clone()),
            _ => None,
        })
        .collect();
    first.retain(|(name, _)| sent.contains(name));
    if first.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .max()
        .unwrap_or(0)
        + 1;
    for (name, box_i) in first {
        let r = next;
        let c = next + 1;
        next += 2;
        p.nodes.push(Node {
            index: NodeId::from_untyped(r),
            kind: NodeKind::Object,
            name: "r".to_string(),
            args: vec![Arg::Sym(name.clone())],
            body: vec![
                GUI_GEN_TAG.to_string(),
                "value".to_string(),
                box_i.to_string(),
            ],
        });
        p.nodes.push(Node {
            index: NodeId::from_untyped(c),
            kind: NodeKind::Object,
            name: PD_VCOMMON.to_string(),
            args: vec![Arg::Sym(name)],
            body: Vec::new(),
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(r),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(c),
            dst_inlet: InletIdx::new(0),
        });
    }
    p
}

/// The classes whose init flag [`lower_iemgui_init`] models.
const IEMGUI_INIT_CLASSES: &[&str] = &["hsl", "vsl", "tgl", "nbx", "hradio", "vradio"];

/// The value an iemgui record with the init flag sends from its outlet at load in Pd
/// 0.56-5 (pure-data f009fd8d), or `None` when it sends nothing (init flag clear, or a record the class's `_new` does
/// not read, so every field keeps its default and the flag is clear). `atom_getfloatarg` = the arg as `t_float`.
/// * `hsl` / `vsl` (`g_slider.c` `slider_new` :672-760, `slider_check_range` :276-290, `slider_check_minmax` :292-315,
///   `slider_getfval` :345-359, `slider_bang` :362-370 sends `x_fval`): 17 or 18 args; `x_val = (int)v` (arg 16) is
///   clipped to `100 * size - 100` (size = width for `hsl`, height for `vsl`, at least 2), rounded down to whole
///   pixels (`x_finemoved` is 0 at creation, `iem_inttofstyle` `g_all_guis.c:922`; not when send == receive name),
///   and mapped onto min..max (lin or log; log fixes a range that holds 0 or crosses it).
/// * `tgl` (`g_toggle.c` `toggle_new` :326-366, `toggle_loadbang` :272-276 -> `toggle_fout`): 13 or 14 args; sends
///   `on != 0 ? nonzero : 0` (on = arg 12, nonzero = arg 13 when there are 14 args, else 1).
/// * `nbx` (`g_numbox.c` `my_numbox_new` :675-750, `my_numbox_check_minmax` :329-365, `my_numbox_bang` :385-390): at
///   least 17 args; sends arg 16 clipped to min..max (after the same log fix).
/// * `hradio` / `vradio` (`g_radio.c` `radio_donew` :606-670, `radio_loadbang` :524-528, `radio_bang` :371-399 sends
///   `x_fval` at compatibility level >= 46): exactly 15 args; sends arg 14 as it is (not clipped to the cells).
///
/// The init flag is bit 0 of the integer part of arg 5 (sliders, `nbx`), 1 (`tgl`) or 2 (radios)
/// (`iem_inttosymargs`, `g_all_guis.c:901-905`).
pub(crate) fn iemgui_init_value(n: &Node) -> Option<f32> {
    if n.kind != NodeKind::Object {
        return None;
    }
    let a = &n.args;
    let num = |i: usize| match a.get(i) {
        Some(Arg::Num(v)) => Some(*v as f32),
        _ => None,
    };
    let f = |i: usize| num(i).unwrap_or(0.0);
    let floats = |ix: &[usize]| ix.iter().all(|i| num(*i).is_some());
    let named = |ix: &[usize]| ix.iter().all(|i| a.get(*i).is_some());
    let init = |i: usize| (f(i) as i32) & 1 == 1;
    // `iemgui_new_dogetname` (`g_all_guis.c:211-226`): `empty` = no name, a float = its `%d` text.
    let name = |i: usize| match a.get(i) {
        Some(Arg::Sym(s)) if s == "empty" => None,
        Some(Arg::Sym(s)) => Some(s.clone()),
        Some(Arg::Num(v)) => Some(format!("{}", *v as f32 as i32)),
        None => None,
    };
    // The log-range fix of `slider_check_minmax` / `my_numbox_check_minmax`.
    let log_fix = |mut min: f64, mut max: f64| {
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
    };
    match n.name.as_str() {
        "hsl" | "vsl" => {
            if !((a.len() == 17 || a.len() == 18)
                && floats(&[0, 1, 2, 3, 4, 5, 9, 10, 11, 12, 16])
                && named(&[6, 7, 8])
                && init(5))
            {
                return None;
            }
            let size = if n.name == "hsl" { f(0) } else { f(1) } as i32;
            let size = size.max(2);
            let lin = f(4) as i32 == 0;
            let mut val = f(16) as i32;
            if val > size * 100 - 100 {
                val = size * 100 - 100;
            }
            let (mut min, mut max) = (f(2) as f64, f(3) as f64);
            if !lin {
                (min, max) = log_fix(min, max);
            }
            let k = if lin {
                (max - min) / ((size - 1) as f64)
            } else {
                (max / min).ln() / ((size - 1) as f64)
            };
            let (snd, rcv) = (name(6), name(7));
            let rounded = if snd.is_some() && snd == rcv {
                val
            } else {
                (val / 100) * 100
            };
            let mut fval = if lin {
                (rounded as f64 * 0.01 * k + min) as f32
            } else {
                (min * (k * rounded as f64 * 0.01).exp()) as f32
            };
            if fval < 1.0e-10 && fval > -1.0e-10 {
                fval = 0.0;
            }
            Some(fval)
        }
        "tgl" => {
            if !((a.len() == 13 || a.len() == 14)
                && floats(&[0, 1, 5, 6, 7, 8, 12])
                && named(&[2, 3, 4])
                && init(1))
            {
                return None;
            }
            let nonzero = if a.len() == 14 { num(13) } else { None }.unwrap_or(1.0);
            Some(if f(12) != 0.0 { nonzero } else { 0.0 })
        }
        "nbx" => {
            if !(a.len() >= 17
                && floats(&[0, 1, 2, 3, 4, 5, 9, 10, 11, 12, 16])
                && named(&[6, 7, 8])
                && init(5))
            {
                return None;
            }
            let (mut min, mut max) = (f(2) as f64, f(3) as f64);
            if f(4) as i32 != 0 {
                (min, max) = log_fix(min, max);
            }
            let mut v = f(16);
            if (v as f64) < min {
                v = min as f32;
            }
            if (v as f64) > max {
                v = max as f32;
            }
            Some(v)
        }
        "hradio" | "vradio" => {
            if !(a.len() == 15
                && floats(&[0, 1, 2, 3, 7, 8, 9, 10, 14])
                && named(&[4, 5, 6])
                && init(2))
            {
                return None;
            }
            Some(f(14))
        }
        _ => None,
    }
}

/// libpd / pdlang mode only (hvcc's GUI libraries have no loadbang, so hvcc mode keeps
/// dropping it). An `hsl` `vsl` `tgl` `nbx` `hradio` `vradio` with the init flag sends its saved value
/// ([`iemgui_init_value`]) from its outlet when the patch loads, in Pd's `canvas_loadbang` order (`g_canvas.c:1138-1180`:
/// the object is sent `loadbang` in its canvas's object loop, interleaved with that canvas's `[loadbang]`s in creation
/// order). Pd sets the value when the GUI is created and at load sends its CURRENT value
/// (an earlier `[loadbang]` may have changed it), so the body starts at the saved value and the init source sends
/// what it holds: the GUI's node index becomes a new `loadbang` that bangs a `float <value>` body, or, for a `tgl`,
/// sends a new mirror `[f <value>]` (set by the body's outlet) into the body (an `on` tgl body is tgl.pd inlined with
/// `[f 0]`). The body moves to a new index with every edge and its `nesting`. The
/// `loadbang` keeps the GUI's index and nesting, so the init receivers' order (`hvinit::pd_init_order`: Pd's
/// load-time walk, each canvas's boxes in file order) places it exactly where the GUI is. `patch` is the parsed
/// patch (the GUI records), `p` the desugared one. Only a GUI whose body is lowered (a `float 0` body, or a `tgl` with no send / receive name
/// left) and that has an outgoing connection there (a send name is one) is rewritten: any other is inert or keeps its
/// refusal, with its diagnostics unchanged.
pub(crate) fn lower_iemgui_init(patch: &Patch, p: &Patch) -> Patch {
    // `-fhost-gui`: a listed `tgl` is lowered with its init flag by `host::lower_listed_tgls` (none without the flag).
    let listed_tgls: HashSet<usize> = super::host::listed_gui_boxes()
        .iter()
        .filter(|b| b.cls == "tgl")
        .filter_map(|b| b.node)
        .collect();
    let mut todo: Vec<(usize, f32)> = Vec::new();
    for n in &patch.nodes {
        if !IEMGUI_INIT_CLASSES.contains(&n.name.as_str())
            || listed_tgls.contains(&n.index.untyped())
        {
            continue;
        }
        let v = match iemgui_init_value(n) {
            Some(v) => v,
            None => continue,
        };
        let body_ok = match p.node(n.index) {
            Some(b) if b.kind == NodeKind::Object => match b.name.as_str() {
                "float" => n.name != "tgl" && b.args == vec![Arg::Num(0.0)],
                "tgl" => n.name == "tgl" && tgl_names_empty(b),
                _ => false,
            },
            _ => false,
        };
        if body_ok && p.edges.iter().any(|e| e.src_node == n.index) {
            todo.push((n.index.untyped(), v));
        }
    }
    if todo.is_empty() {
        return p.clone();
    }
    let mut out = p.clone();
    let mut next = out
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let obj = |index: usize, name: &str, args: Vec<Arg>| Node {
        index: NodeId::from_untyped(index),
        kind: NodeKind::Object,
        name: name.to_string(),
        args,
        body: Vec::new(),
    };
    for (g, v) in todo {
        let body = next;
        next += 1;
        let at = out
            .nodes
            .iter()
            .position(|n| n.index == NodeId::from_untyped(g))
            .expect("gui node");
        let mut gui = out.nodes[at].clone();
        gui.index = NodeId::from_untyped(body);
        out.nodes[at] = obj(g, "loadbang", Vec::new());
        for e in out.edges.iter_mut() {
            if e.src_node == NodeId::from_untyped(g) {
                e.src_node = NodeId::from_untyped(body);
            }
            if e.dst_node == NodeId::from_untyped(g) {
                e.dst_node = NodeId::from_untyped(body);
            }
        }
        for t in out.nonfinite_args.iter_mut() {
            if t.0 == NodeId::from_untyped(g) {
                t.0 = NodeId::from_untyped(body);
            }
        }
        // The new nodes (and the body) share the GUI's nesting.
        let mut added = vec![body];
        if gui.name == "tgl" {
            // The body starts at the saved value: tgl.pd's `[f 1]` holds the value a bang sends next (`== 0` of the
            // current one), so an `on` tgl becomes tgl.pd with `[f 0]`, inlined (its `[f]` at the body's index).
            if v != 0.0 {
                let eq = next;
                next += 1;
                out.nodes.push(obj(body, "f", vec![Arg::Num(0.0)]));
                out.nodes.push(obj(eq, "==", vec![Arg::Num(0.0)]));
                out.edges.push(Edge {
                    src_node: NodeId::from_untyped(body),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(eq),
                    dst_inlet: InletIdx::new(0),
                });
                out.edges.push(Edge {
                    src_node: NodeId::from_untyped(eq),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(body),
                    dst_inlet: InletIdx::new(1),
                });
                added.push(eq);
            } else {
                out.nodes.push(gui);
            }
            // At load the tgl sends its CURRENT value without toggling (`toggle_loadbang` -> `toggle_fout`): a mirror
            // `[f <saved>]` holds what the body last sent (its edge goes first, so it is set before anything the
            // output reaches), and the load source sends it into the body (a float: sent on, the state unchanged).
            let mirror = next;
            next += 1;
            out.nodes.push(obj(mirror, "f", vec![Arg::Num(v as f64)]));
            let first = out
                .edges
                .iter()
                .position(|e| e.src_node == NodeId::from_untyped(body))
                .unwrap_or(out.edges.len());
            out.edges.insert(
                first,
                Edge {
                    src_node: NodeId::from_untyped(body),
                    src_outlet: OutletIdx::new(0),
                    dst_node: NodeId::from_untyped(mirror),
                    dst_inlet: InletIdx::new(1),
                },
            );
            out.edges.push(Edge {
                src_node: NodeId::from_untyped(g),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(mirror),
                dst_inlet: InletIdx::new(0),
            });
            out.edges.push(Edge {
                src_node: NodeId::from_untyped(mirror),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(body),
                dst_inlet: InletIdx::new(0),
            });
            added.push(mirror);
        } else {
            // A `float` body starts at the saved value, and the load source bangs it (it sends its current value).
            gui.args = vec![Arg::Num(v as f64)];
            out.nodes.push(gui);
            out.edges.push(Edge {
                src_node: NodeId::from_untyped(g),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(body),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = out.nesting.get(&NodeId::from_untyped(g)).cloned() {
            for a in added {
                out.nesting.insert(NodeId::from_untyped(a), m);
            }
        }
    }
    out
}

/// A box's (local tokens, [(receiver, message tokens)]).
type PdRemoteParts = (Vec<String>, Vec<(String, Vec<String>)>);
/// A constant `list store`'s (stored list, [(feeding box, receiver name)]).
type PdListSends = (Vec<f64>, Vec<(usize, String)>);

/// The raw parts of a message box with `;` remote parts that [`lower_pd_sends`] rewrites:
/// (local tokens, [(receiver, message tokens)]), split as Pd's `binbuf_eval` reads the box: the tokens before the first
/// `\;` are the local part (possibly empty: hvcc's [`split_msg`] then reads the first remote part as the local one, Pd
/// does not). `None` for every box it leaves as it is: no remote part, a `;` glued to another token, a receiver name
/// that is a number or holds `$` / `\` / `"` (other than a dollar symbol, [`super::dollsym::pd_dollsym`]), or an
/// empty remote message.
fn pd_remote_parts(n: &Node) -> Option<PdRemoteParts> {
    if !is_seq_msg(n)
        || !n.body.iter().any(|t| t == "\\;")
        || n.body.iter().any(|t| t.contains(';') && t != "\\;")
    {
        return None;
    }
    let mut groups = n.body.split(|t| t == "\\;");
    let local: Vec<String> = groups.next()?.to_vec();
    let mut rem = Vec::new();
    for g in groups {
        // An empty group (`\; \;`) is dropped, as split_msg drops it.
        let Some((r, m)) = g.split_first() else {
            continue;
        };
        let named = plain_symbol(r) && pd_float_text(r).is_none();
        if !(named || super::dollsym::pd_dollsym(r).is_some()) || m.is_empty() {
            return None;
        }
        rem.push((r.clone(), m.to_vec()));
    }
    if rem.is_empty() {
        return None;
    }
    Some((local, rem))
}

/// A `list store` whose `send` [`lower_pd_sends`] rewrites: its stored list (the creation
/// args after `store`, all numbers, at least one) and, per message box feeding it, (box index, receiver name). `None`
/// unless: every edge into it reaches inlet 0 from a message box whose body is exactly `send <name>` (a plain symbol,
/// not a number) and whose ONLY outgoing edge is this one, and nothing leaves its outlets (only `send` ever reaches
/// it, so they never fire). Every other `list store` keeps its hvcc-mode lowering (or refusal).
fn pd_list_store_sends(patch: &Patch, n: &Node) -> Option<PdListSends> {
    if !is_list_store(n) {
        return None;
    }
    let mut list = Vec::new();
    for a in &n.args[1..] {
        match a {
            Arg::Num(v) => list.push(*v),
            _ => return None,
        }
    }
    if list.is_empty() || patch.edges.iter().any(|e| e.src_node == n.index) {
        return None;
    }
    let mut boxes: Vec<(usize, String)> = Vec::new();
    for e in patch.edges.iter().filter(|e| e.dst_node == n.index) {
        let b = patch.node(e.src_node)?;
        let name = match (
            e.dst_inlet.index(),
            b.kind,
            b.name.as_str(),
            b.body.as_slice(),
        ) {
            (0, NodeKind::Placeholder, "msg", [s, name]) if s == "send" => name,
            _ => return None,
        };
        if !plain_symbol(name)
            || atom_float(patch.compat, name).is_some()
            || patch.edges.iter().filter(|x| x.src_node == b.index).count() != 1
        {
            return None;
        }
        if !boxes.iter().any(|(i, _)| *i == b.index.untyped()) {
            boxes.push((b.index.untyped(), name.clone()));
        }
    }
    if boxes.is_empty() {
        return None;
    }
    Some((list, boxes))
}

/// A number as a message-box token that parses back to the same f64.
fn num_token(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

/// docs/RESEARCH-pd-host-timing.md section 1 'D': Pd's sends that hvcc mode defers or
/// re-orders, as plain synchronous `[msg] -> [s <name>]` chains, for libpd / pdlang mode only.
///
/// * A message box's `; recv msg` parts are `binbuf_eval`ed when the box is triggered (`g_text.c:407-409`): its local
///   part goes to its outlet first (depth-first), then each remote part, in order, to its receiver; all before the
///   next connection of the upstream outlet fires. So each remote part becomes a new box (its atoms, `$N` read from
///   the same incoming message) -> a new `[s <recv>]`, and every connection into the original box is copied, from the
///   SAME outlet, into the new boxes, placed right after that connection in the edge list (an outlet fires its
///   connections in edge order, as Pd's `obj_connect` appends them). hvcc mode instead wires the parts from outlet 0
///   after every connection of the file (augment_remote), and the run-time queue refuses them. A box whose local
///   part is empty becomes its first remote part's box. A part whose receiver is a dollar symbol (`\; $1-tbl resize
///   $2`) is sent where the message names (`dollsym.rs`): its box is marked with the symbol and wired to one `[s NAME]`
///   per receive or table name the symbol can realise to. Under `-fhost-gui` a box the host can click
///   ([`super::host::clickable_msg_box`]) that has such new boxes instead becomes a `[t a ...]` at its own node, into
///   its first part's new box and then each remote part's box: the click enters the box's node (`hostgui.rs`
///   `with_gui_sources`), which no copied connection would carry to the other parts.
/// * `list store`'s `send <name>` calls `pd_list` on the receiver at once (`x_list.c:373-397`); for the shape
///   [`pd_list_store_sends`] accepts (a constant stored list) each `[send <name>(` box becomes a box holding the stored
///   list -> a new `[s <name>]`, and the `list store` becomes a comment. hvcc mode delivers that send at the next
///   block start (timed path, `emit_deferred_delivery`).
///
/// A new node takes its original's sub-patch depth (`nesting`, after every file object, as lower_midi_remote_sends
/// does). Each new node of a `;` part is listed in `pd_send_parts` with the message box it is made of, which a refusal
/// of it names; a `list store`'s new `[s <name>]` is not (its `[send <name>(` box keeps its node). A patch with neither
/// shape is returned unchanged.
pub(crate) fn lower_pd_sends(patch: &Patch) -> Patch {
    let lists: Vec<(usize, PdListSends)> = patch
        .nodes
        .iter()
        .filter_map(|n| pd_list_store_sends(patch, n).map(|s| (n.index.untyped(), s)))
        .collect();
    let has_remote = patch.nodes.iter().any(|n| pd_remote_parts(n).is_some());
    if lists.is_empty() && !has_remote {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = patch
        .nodes
        .iter()
        .map(|n| n.index.untyped())
        .max()
        .unwrap_or(0)
        + 1;
    let after = after_file_serial(patch);
    let nest_new = |p: &mut Patch, orig: usize, i: usize| {
        if let Some((d, _)) = patch.nesting.get(&NodeId::from_untyped(orig)).cloned() {
            p.nesting.insert(NodeId::from_untyped(i), (d, after + i));
        }
    };
    let push_send = |p: &mut Patch, next: &mut usize, orig: usize, name: &str| -> usize {
        let s = *next;
        *next += 1;
        p.nodes.push(Node {
            index: NodeId::from_untyped(s),
            kind: NodeKind::Object,
            name: "s".to_string(),
            args: vec![Arg::Sym(name.to_string())],
            body: Vec::new(),
        });
        nest_new(p, orig, s);
        s
    };
    // Box `b`'s `[s <r>]`, from its outlet 0. A dollar-symbol receiver (`\; $1-tbl resize $2`) is a name only the
    // message gives: `b` is marked with it (`dollsym::pd_dollsym_dest`) and wired to one `[s NAME]` per receive or
    // table name it can realise to (`dollsym::pd_dollsym_candidates`), of which the simulation sends to the realised one.
    let wire = |p: &mut Patch, next: &mut usize, orig: usize, b: usize, r: &str| {
        let names = match super::dollsym::pd_dollsym(r) {
            Some(pat) => {
                let cands = super::dollsym::pd_dollsym_candidates(patch, &pat);
                if let Some(bn) = p
                    .nodes
                    .iter_mut()
                    .find(|x| x.index == NodeId::from_untyped(b))
                {
                    bn.args = vec![Arg::Sym(pat)];
                }
                cands
            }
            None => vec![r.to_string()],
        };
        for nm in names {
            let s = push_send(p, next, orig, &nm);
            p.pd_send_parts
                .insert(NodeId::from_untyped(s), NodeId::from_untyped(orig));
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(b),
                src_outlet: OutletIdx::new(0),
                dst_node: NodeId::from_untyped(s),
                dst_inlet: InletIdx::new(0),
            });
        }
    };
    // `list store` sends first: a `[send <name>(` box is never a `;` box, so the two rewrites touch different boxes.
    for (li, (list, boxes)) in &lists {
        let toks: Vec<String> = list.iter().map(|v| num_token(*v)).collect();
        for (bi, name) in boxes {
            let s = push_send(&mut p, &mut next, *bi, name);
            if let Some(b) = p
                .nodes
                .iter_mut()
                .find(|n| n.index == NodeId::from_untyped(*bi))
            {
                b.body = toks.clone();
            }
            for e in p.edges.iter_mut() {
                if e.src_node == NodeId::from_untyped(*bi)
                    && e.dst_node == NodeId::from_untyped(*li)
                {
                    e.dst_node = NodeId::from_untyped(s);
                    e.dst_inlet = InletIdx::new(0);
                }
            }
        }
        if let Some(l) = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(*li))
        {
            l.kind = NodeKind::Placeholder;
            l.name = "text".to_string();
            l.args.clear();
            l.body.clear();
        }
    }
    // `;` remote parts. Per box: (the box, the new [(box, send)] chain heads in order).
    let mut heads: HashMap<usize, Vec<usize>> = HashMap::new();
    for k in 0..patch.nodes.len() {
        let n = &patch.nodes[k];
        let Some((local, rem)) = pd_remote_parts(n) else {
            continue;
        };
        let mut new_boxes = Vec::new();
        let mut rest = rem.as_slice();
        if local.is_empty() {
            // The box itself becomes the first remote part's box.
            let (r, m) = &rem[0];
            p.nodes[k].body = m.clone();
            // Pd sends nothing to the outlet of a box with no local part.
            p.edges.retain(|e| e.src_node != n.index);
            wire(&mut p, &mut next, n.index.untyped(), n.index.untyped(), r);
            rest = &rem[1..];
        } else {
            p.nodes[k].body = local;
        }
        for (r, m) in rest {
            let mi = next;
            next += 1;
            p.nodes.push(Node {
                index: NodeId::from_untyped(mi),
                kind: NodeKind::Placeholder,
                name: "msg".to_string(),
                args: Vec::new(),
                body: m.clone(),
            });
            nest_new(&mut p, n.index.untyped(), mi);
            p.pd_send_parts.insert(NodeId::from_untyped(mi), n.index);
            wire(&mut p, &mut next, n.index.untyped(), mi, r);
            new_boxes.push(mi);
        }
        if new_boxes.is_empty() {
            continue;
        }
        if super::host::clickable_msg_box(n.index.untyped()) {
            // The host clicks the box at its own node (`hostgui::with_gui_sources`), so the box becomes a fan-out that
            // runs every part in Pd's order from whatever enters it, a click too: a `[t a ...]` (one outlet per part,
            // fired right to left) into the first part's new box (which takes the box's outgoing wires and dollar
            // mark) and then into each remote part's box.
            let first = next;
            next += 1;
            let (args, body) = (p.nodes[k].args.clone(), p.nodes[k].body.clone());
            p.nodes.push(Node {
                index: NodeId::from_untyped(first),
                kind: NodeKind::Placeholder,
                name: "msg".to_string(),
                args,
                body,
            });
            nest_new(&mut p, n.index.untyped(), first);
            p.pd_send_parts.insert(NodeId::from_untyped(first), n.index);
            for e in p.edges.iter_mut().filter(|e| e.src_node == n.index) {
                e.src_node = NodeId::from_untyped(first);
            }
            let parts: Vec<usize> = std::iter::once(first).chain(new_boxes).collect();
            let t = &mut p.nodes[k];
            t.kind = NodeKind::Object;
            t.name = "t".to_string();
            t.args = vec![Arg::Sym("a".to_string()); parts.len()];
            t.body.clear();
            for (i, &b) in parts.iter().enumerate() {
                p.edges.push(Edge {
                    src_node: n.index,
                    src_outlet: OutletIdx::new(parts.len() - 1 - i),
                    dst_node: NodeId::from_untyped(b),
                    dst_inlet: InletIdx::new(0),
                });
            }
            continue;
        }
        heads.insert(n.index.untyped(), new_boxes);
    }
    if !heads.is_empty() {
        let mut edges = Vec::with_capacity(p.edges.len());
        for e in &p.edges {
            edges.push(e.clone());
            if e.dst_inlet != InletIdx::new(0) {
                continue;
            }
            if let Some(hs) = heads.get(&e.dst_node.untyped()) {
                for &h in hs {
                    edges.push(Edge {
                        src_node: e.src_node,
                        src_outlet: e.src_outlet,
                        dst_node: NodeId::from_untyped(h),
                        dst_inlet: InletIdx::new(0),
                    });
                }
            }
        }
        p.edges = edges;
    }
    p
}

fn desugar_gui_hvcc(patch: &Patch) -> Patch {
    struct Cand {
        idx: usize,
        send: Option<String>,
        recv: Option<String>,
        inert: bool,
        /// libpd / pdlang mode: a float GUI whose send name is its receive name ([`echo_start_value`]).
        echo: Option<f32>,
    }
    let pd = patch.compat.rules().class_model() == ClassModel::Pd;
    let has_in = |i: usize| {
        patch
            .edges
            .iter()
            .any(|e| e.dst_node == NodeId::from_untyped(i))
    };
    let has_out = |i: usize| {
        patch
            .edges
            .iter()
            .any(|e| e.src_node == NodeId::from_untyped(i))
    };
    // `-fhost-gui`: the listed boxes whose value is reported (none without the flag); an old dial only with an outgoing
    // connection, which its lowering (`dial::lower_pd_dials`) needs: one without stays inert as without the flag; an
    // atom box only where `host::lower_listed_atom_boxes` lowers it.
    let listed: HashSet<usize> = super::host::displayed_gui_nodes()
        .into_iter()
        .filter(|&i| {
            has_out(i)
                || !patch
                    .node(NodeId::from_untyped(i))
                    .is_some_and(|n| dial::PD_DIALS.contains(&n.name.as_str()))
        })
        .filter(|&i| super::host::atom_box_lowered(patch, i))
        .collect();
    // libpd / pdlang mode: the symbolatoms whose receive name nothing in the patch sends to.
    let unfed_sym: Vec<usize> = if pd {
        unfed_symbol_atoms(patch)
    } else {
        Vec::new()
    };
    let mut cands: Vec<Cand> = Vec::new();
    for n in &patch.nodes {
        if GUI_HVCC_ONLY.contains(&n.name.as_str())
            && patch.compat.rules().class_model() == ClassModel::Pd
        {
            continue;
        }
        // libpd / pdlang mode: the old dials take the radio's names (`radio_donew` reads them at 4 and 5); their body
        // is lowered after this pass ([`dial::lower_pd_dials`]).
        let dial_names = (patch.compat.rules().class_model() == ClassModel::Pd
            && dial::PD_DIALS.contains(&n.name.as_str()))
        .then_some((n.name.as_str(), 4, 5));
        let names = match (n.kind, n.name.as_str()) {
            (NodeKind::Object, c) => match GUI_NAME_ARGS
                .iter()
                .find(|(k, _, _)| *k == c)
                .copied()
                .or(dial_names)
            {
                Some((_, si, ri)) => {
                    let arg = |i: usize| match n.args.get(i) {
                        Some(Arg::Sym(s)) => Some(s.as_str()),
                        _ => None,
                    };
                    match (gui_name(arg(si), "empty"), gui_name(arg(ri), "empty")) {
                        (Ok(s), Ok(r)) => (s, r),
                        _ => continue,
                    }
                }
                None => continue,
            },
            // Obj_args = the record from `floatatom` on, so receive = obj_args[8] =
            // body[5], send = obj_args[9] = body[6] (body = the atoms after x y).
            (NodeKind::Placeholder, "floatatom") => {
                let tok = |i: usize| n.body.get(i).map(|s| s.as_str());
                match (gui_name(tok(6), "-"), gui_name(tok(5), "-")) {
                    (Ok(s), Ok(r)) => (s, r),
                    _ => continue,
                }
            }
            (NodeKind::Placeholder, "symbolatom") => {
                // libpd / pdlang mode: one with a send name and a receive name the patch sends to outputs to the send
                // name ([`lower_pd_symbol_atoms`]).
                let named =
                    |i: usize| !matches!(n.body.get(i).map(|s| s.as_str()), None | Some("-"));
                let sends = pd && named(6) && named(5) && !unfed_sym.contains(&n.index.untyped());
                if !has_in(n.index.untyped())
                    && !has_out(n.index.untyped())
                    && !listed.contains(&n.index.untyped())
                    && !sends
                {
                    cands.push(Cand {
                        idx: n.index.untyped(),
                        send: None,
                        recv: None,
                        inert: true,
                        echo: None,
                    });
                }
                continue;
            }
            _ => continue,
        };
        let (send, recv) = names;
        // An unnamed `bng` / `tgl` is not touched at all: its library path is kept
        // exactly (every already-passing vector holding one keeps its bytes).
        if matches!(n.name.as_str(), "bng" | "tgl") && send.is_none() && recv.is_none() {
            continue;
        }
        let ports_ok = patch.edges.iter().all(|e| {
            (e.dst_node != n.index || e.dst_inlet == InletIdx::new(0))
                && (e.src_node != n.index || e.src_outlet == OutletIdx::new(0))
        });
        // send == receive: Pd's `iemgui_verify_snd_ne_rcv` (src/g_all_guis.c:201-209) clears `x_put_in2out`. Only the
        // float GUIs [`echo_start_value`] reads, in libpd / pdlang mode, are lowered; every other one keeps its refusal.
        let echo = if send.is_some() && send == recv {
            match echo_start_value(n) {
                Some(v)
                    if pd && !has_in(n.index.untyped()) && !listed.contains(&n.index.untyped()) =>
                {
                    Some(v)
                }
                _ => continue,
            }
        } else {
            None
        };
        if !ports_ok {
            continue;
        }
        if send.is_some()
            && patch.edges.iter().any(|e| {
                e.src_node == n.index && patch.node(e.dst_node).map(is_seq_msg).unwrap_or(false)
            })
        {
            continue;
        }
        // Inert: FED (an edge or a receive name) but its value never leaves (no outgoing
        // connection, no send name). A fully unconnected GUI is NOT inert: it becomes its lowered
        // library body like any other box (never dropped silently). Under `-fhost-gui` a listed box is never
        // inert: the host reads its value.
        let inert = send.is_none()
            && !has_out(n.index.untyped())
            && (has_in(n.index.untyped()) || recv.is_some())
            && !listed.contains(&n.index.untyped());
        cands.push(Cand {
            idx: n.index.untyped(),
            send,
            recv,
            inert,
            echo,
        });
    }
    // A receive name needs an in-patch sender (an `s` / `send` with an input, or another lowered
    // GUI's send name) and no other receiver (in the pd modes, other GUIs may share it); drop candidates until that
    // holds (fixpoint).
    let plain_senders: HashSet<String> = patch
        .nodes
        .iter()
        .filter(|n| is_send_obj(n) && has_in(n.index.untyped()))
        .filter_map(|n| bus_name(n).ok())
        .collect();
    let plain_recv: Vec<String> = patch
        .nodes
        .iter()
        .filter(|n| is_recv_obj(n))
        .filter_map(|n| bus_name(n).ok())
        .collect();
    loop {
        let senders: HashSet<String> = plain_senders
            .iter()
            .cloned()
            .chain(cands.iter().filter_map(|c| c.send.clone()))
            .collect();
        // The receive names of the candidates that will have a receive (an inert one has none).
        let all_recv: Vec<Option<String>> = cands
            .iter()
            .filter(|c| !c.inert)
            .map(|c| c.recv.clone())
            .collect();
        // libpd / pdlang mode: the receive names several of these GUIs may share. Each GUI's generated receive binds
        // where the GUI is created (`plan::pd_bind_serial`), so a message to the name reaches them in Pd's bus order,
        // newest-created first (`pd_bind`, src/m_pd.c), a `-fhost-gui` listed box among them. Not a name an echo GUI
        // receives.
        let mut shareable: HashSet<String> = HashSet::new();
        if pd {
            let mut barred: HashSet<&String> = HashSet::new();
            for c in cands.iter().filter(|c| !c.inert) {
                if let Some(r) = &c.recv {
                    if c.echo.is_some() {
                        barred.insert(r);
                    } else {
                        shareable.insert(r.clone());
                    }
                }
            }
            shareable.retain(|r| !barred.contains(r));
        }
        let before = cands.len();
        cands.retain(|c| match &c.recv {
            None => true,
            // A display (an in-patch sender feeds it, its value never leaves) has no effect: it becomes a
            // comment whoever else receives the name.
            Some(r) if c.inert && senders.contains(r) => true,
            // libpd / pdlang mode: so is one nothing sends to. Its only output is its outlet, which has no
            // connection (`iemgui` / `gatom` send to their outlet and their send name only), so it has no effect
            // whatever the host sends; its receive name stays a host entry ([`GUI_DISPLAY_TAG`]).
            Some(_) if c.inert && pd => true,
            // libpd / pdlang mode: a send == receive GUI binds where it is created, among the name's plain receives in
            // Pd's bind order (`plan::pd_bind_serial`), so a plain receive of the name does not refuse it.
            Some(r) if c.echo.is_some() => {
                all_recv.iter().filter(|x| x.as_ref() == Some(r)).count() == 1
            }
            Some(r) => {
                // A receive name with no in-patch sender is kept too when the GUI's value leaves
                // it (an outgoing connection or a send name), whatever its output reaches: every value GUI (an IEM GUI, `bng`,
                // `tgl`, `floatatom`) is then a host receiver. pd2hv adds the GUI's `receive`
                // unconditionally, and a receive nothing sends to is a host receiver on the run-time queue
                // (`plain_host_recvs_all`): the host value sets the GUI and outputs it as Pd
                // does (`floatatom` stores and outputs it, src/g_text.c `gatom_float`; `tgl`
                // outputs the float it is sent and toggles on a bang, src/g_toggle.c; `bng`
                // bangs on anything, src/g_bang.c `bng_float`). On a path that is not the queue
                // (the static schedule, the render ABI) the receive is a host-less one like a
                // user `r NAME`, with its warning, or the patch keeps that path's refusal. A
                // GUI whose value never leaves keeps its refusal.
                (senders.contains(r) || has_out(c.idx) || c.send.is_some())
                    && !plain_recv.contains(r)
                    && (shareable.contains(r)
                        || all_recv.iter().filter(|x| x.as_ref() == Some(r)).count() == 1)
            }
        });
        if cands.len() == before {
            break;
        }
    }
    if cands.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut sends: Vec<(usize, String)> = Vec::new();
    let mut recvs: Vec<(usize, String)> = Vec::new();
    let mut echoes: Vec<usize> = Vec::new();
    // The value cells of the GUIs left unnamed, each marked by a `GUI_CELL_TAG` comment in the pd modes.
    let mut cells: Vec<usize> = Vec::new();
    for c in &cands {
        let n = p
            .nodes
            .iter_mut()
            .find(|n| n.index == NodeId::from_untyped(c.idx))
            .expect("candidate node");
        if c.inert {
            n.kind = NodeKind::Placeholder;
            n.name = "text".to_string();
            n.args.clear();
            n.body.clear();
            if let (true, Some(r)) = (pd, &c.recv) {
                n.body = vec![GUI_DISPLAY_TAG.to_string(), r.clone()];
            }
            p.edges
                .retain(|e| e.dst_node != NodeId::from_untyped(c.idx));
            continue;
        }
        if let Some(v) = c.echo {
            n.name = "float".to_string();
            n.args = vec![Arg::Num(v as f64)];
            n.body.clear();
            sends.push((c.idx, c.send.clone().expect("an echo GUI's name")));
            recvs.push((c.idx, c.recv.clone().expect("an echo GUI's name")));
            echoes.push(c.idx);
            continue;
        }
        match n.name.as_str() {
            "bng" | "tgl" => {
                let (_, si, ri) = *GUI_NAME_ARGS
                    .iter()
                    .find(|(k, _, _)| *k == n.name)
                    .expect("gui class");
                n.args[si] = Arg::Sym("empty".to_string());
                n.args[ri] = Arg::Sym("empty".to_string());
            }
            // libpd / pdlang mode only (a candidate in hvcc mode is never a dial).
            "hdl" | "vdl" => {
                n.args[4] = Arg::Sym("empty".to_string());
                n.args[5] = Arg::Sym("empty".to_string());
            }
            "floatatom" => {
                n.kind = NodeKind::Object;
                n.name = "f".to_string();
                n.args.clear();
                n.body.clear();
                cells.push(c.idx);
            }
            k if GUI_FLOAT_LIBS.contains(&k) => {
                n.name = "float".to_string();
                n.args = vec![Arg::Num(0.0)];
                n.body.clear();
                cells.push(c.idx);
            }
            _ => unreachable!("gui class"),
        }
        if let Some(s) = &c.send {
            sends.push((c.idx, s.clone()));
        }
        if let Some(r) = &c.recv {
            recvs.push((c.idx, r.clone()));
        }
    }
    // Each generated box records its GUI (class, node) in `body` (read only by the
    // never-fires warning, which names the GUI the user wrote).
    let gui_class: HashMap<usize, String> = cands
        .iter()
        .filter_map(|c| {
            patch
                .node(NodeId::from_untyped(c.idx))
                .map(|n| (c.idx, n.name.clone()))
        })
        .collect();
    let mut add = |p: &mut Patch, gui: usize, class: &str, name: String, out: bool| {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: class.to_string(),
            args: vec![Arg::Sym(name)],
            body: vec![
                GUI_GEN_TAG.to_string(),
                gui_class.get(&gui).cloned().unwrap_or_default(),
                gui.to_string(),
            ],
        });
        let (src, dst) = if out { (gui, next) } else { (next, gui) };
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(src),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(dst),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(gui)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        next += 1;
    };
    for (gui, name) in sends {
        add(&mut p, gui, "send", name, true);
    }
    for (gui, name) in recvs {
        add(&mut p, gui, "receive", name, false);
    }
    // A send == receive GUI's receive goes through a `[route bang set]`: with `x_put_in2out` clear a bang outputs the
    // value (to the send name, so the GUI's own receive and the name's other receives get it; `slider_bang`,
    // `my_numbox_bang`, `radio_bang`), while a float or `set` only stores it (`slider_float` / `slider_set`,
    // `my_numbox_float` / `my_numbox_set`, `radio_float` / `radio_set`: no clip of the stored float at this
    // compatibility level). Pd's other methods change nothing a bang sends.
    for gui in echoes {
        let r = next;
        next += 1;
        p.nodes.push(Node {
            index: NodeId::from_untyped(r),
            kind: NodeKind::Object,
            name: "route".to_string(),
            args: vec![Arg::Sym("bang".into()), Arg::Sym("set".into())],
            body: Vec::new(),
        });
        for e in p
            .edges
            .iter_mut()
            .filter(|e| e.dst_node == NodeId::from_untyped(gui))
        {
            e.dst_node = NodeId::from_untyped(r);
        }
        for (o, i) in [(0, 0), (1, 1), (2, 1)] {
            p.edges.push(Edge {
                src_node: NodeId::from_untyped(r),
                src_outlet: OutletIdx::new(o),
                dst_node: NodeId::from_untyped(gui),
                dst_inlet: InletIdx::new(i),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(gui)).cloned() {
            p.nesting.insert(NodeId::from_untyped(r), m);
        }
    }
    for gui in cells.into_iter().filter(|_| pd) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Placeholder,
            name: "text".to_string(),
            args: Vec::new(),
            body: vec![
                GUI_CELL_TAG.to_string(),
                gui_class.get(&gui).cloned().unwrap_or_default(),
                gui.to_string(),
            ],
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(gui)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
        next += 1;
    }
    p
}

/// The comment a libpd / pdlang mode GUI with a receive name and no effect becomes ([`desugar_gui`]: no send name and
/// no connection out) holds this tag and the receive name in its body, so the name stays a value GUI's receive for the
/// host-fed GUI rule (`host::recv_exposed`).
pub(crate) const GUI_DISPLAY_TAG: &str = "@gui display";

/// libpd / pdlang mode: for each `f` / `float` cell [`desugar_gui`] makes of an unnamed value GUI (a `floatatom`, an
/// `nbx`, slider, radio or `knob`) it adds a comment whose body is this tag, the GUI's class and the cell's index, so
/// the run-time queue and the static schedule tell the cell from the user's own `[f]` / `[float 0]`
/// (`qsim::pd_value_maybe_gui`): a GUI has methods (`set`, ...) Pd's `float` class lacks. A comment, not a mark on the
/// cell, as the value-object expansions replace the cell's box.
pub(super) const GUI_CELL_TAG: &str = "@gui cell";

/// `p` without the [`GUI_CELL_TAG`] comments whose cell is no longer an object box (a chain that never sends,
/// dropped to comments): a patch with none is returned as it is.
fn without_stale_gui_cells(mut p: Patch) -> Patch {
    let live = |p: &Patch, m: &Node| {
        m.body[2]
            .parse::<usize>()
            .ok()
            .and_then(|i| p.node(NodeId::from_untyped(i)))
            .is_some_and(|c| c.kind == NodeKind::Object)
    };
    let stale: HashSet<usize> = p
        .nodes
        .iter()
        .filter(|m| m.body.len() == 3 && m.body[0] == GUI_CELL_TAG && !live(&p, m))
        .map(|m| m.index.untyped())
        .collect();
    if !stale.is_empty() {
        p.nodes.retain(|m| !stale.contains(&m.index.untyped()));
        for i in &stale {
            p.nesting.remove(&NodeId::from_untyped(*i));
        }
    }
    p
}

/// Is there a [`GUI_CELL_TAG`] comment for the box `idx` of `p`?
pub(super) fn is_gui_cell(p: &Patch, idx: usize) -> bool {
    gui_cell_class(p, idx).is_some()
}

/// The class of the value GUI (`floatatom`, `nbx`, `hsl`, ...) whose cell is the box `idx` of `p`, as its
/// [`GUI_CELL_TAG`] comment records it; `None` for a box that is no GUI's cell.
pub(super) fn gui_cell_class(p: &Patch, idx: usize) -> Option<&str> {
    let org = idx.to_string();
    p.nodes
        .iter()
        .find(|m| m.body.len() == 3 && m.body[0] == GUI_CELL_TAG && m.body[2] == org)
        .map(|m| m.body[1].as_str())
}

/// The value a float GUI whose send name is its receive name (`hsl` `vsl` `nbx` `hradio` `vradio`) holds at creation
/// with its init flag clear, the value its first bang sends, or `None` for a record the class's `_new` does not read
/// whole, a GUI with its init flag set (it sends at load, `slider_loadbang` and the others) or another class:
/// * `hsl` / `vsl` (src/g_slider.c `slider_new` :672-760): `x_val` 0, so `slider_getfval` (:345-360) is `x_min` after
///   `slider_check_minmax`'s log fix (:292-315), 0 within 1e-10;
/// * `nbx` (src/g_numbox.c `my_numbox_new` :675-750): `x_val` 0 clipped to min..max by `my_numbox_check_minmax`
///   (:329-365, the same log fix);
/// * `hradio` / `vradio` (src/g_radio.c `radio_donew` :606-670): `x_fval` is the record's value (argument 14) whatever
///   the init flag.
pub(crate) fn echo_start_value(n: &Node) -> Option<f32> {
    if n.kind != NodeKind::Object {
        return None;
    }
    let a = &n.args;
    let num = |i: usize| match a.get(i) {
        Some(Arg::Num(v)) => Some(*v),
        _ => None,
    };
    let floats = |ix: &[usize]| ix.iter().all(|i| num(*i).is_some());
    let init = |i: usize| (num(i).unwrap_or(0.0) as i64) & 1 == 1;
    let log_fix = |mut min: f64, mut max: f64| {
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
    };
    match n.name.as_str() {
        "hsl" | "vsl" => {
            if !(matches!(a.len(), 17 | 18) && floats(&[0, 1, 2, 3, 4, 5]) && !init(5)) {
                return None;
            }
            let (mut min, max) = (num(2)?, num(3)?);
            if num(4)? as i32 != 0 {
                min = log_fix(min, max).0;
            }
            let v = min as f32;
            Some(if v < 1.0e-10 && v > -1.0e-10 { 0.0 } else { v })
        }
        "nbx" => {
            if !(a.len() >= 17 && floats(&[2, 3, 4, 5]) && !init(5)) {
                return None;
            }
            let (mut min, mut max) = (num(2)?, num(3)?);
            if num(4)? as i32 != 0 {
                (min, max) = log_fix(min, max);
            }
            Some(0.0f64.max(min).min(max) as f32)
        }
        "hradio" | "vradio" => {
            if !(a.len() == 15 && floats(&[2, 14]) && !init(2)) {
                return None;
            }
            Some(num(14)? as f32)
        }
        _ => None,
    }
}

/// Splice the expansions of every value object (and `bng` with an input) into
/// `patch`, repeatedly (an expansion may contain `f`, `int`, `route`).
/// Returns the expanded patch and, per synthetic node, the user's node it came
/// from. `skip`: value nodes left in place (their refusal fires later).
pub(super) fn expand_values(
    patch: &Patch,
    skip: &HashSet<usize>,
) -> Result<(Patch, SynOrigin), Diag> {
    let mut p = patch.clone();
    let mut origin: HashMap<usize, (usize, String)> = HashMap::new();
    let mut next = p
        .nodes
        .iter()
        .map(|n| n.index.untyped() + 1)
        .max()
        .unwrap_or(0);
    let mut rounds = 0;
    loop {
        let pick = p.nodes.iter().find_map(|n| {
            if skip.contains(&n.index.untyped()) || n.kind != NodeKind::Object {
                return None;
            }
            let has_input = p.edges.iter().any(|e| e.dst_node == n.index);
            if n.name == "bng" && !(has_input && bng_names_empty(n)) {
                return None;
            }
            if n.name == "tgl" {
                // libs/pd/tgl.pd, like a fed bng.
                return is_fed_gui_lib(n, has_input).then(|| (n.clone(), has_input));
            }
            if !(is_value_obj(n) || is_table_obj(n) || n.name == "bng") {
                return None;
            }
            Some((n.clone(), has_input))
        });
        let (x, has_input) = match pick {
            Some(v) => v,
            None => return Ok((p, origin)),
        };
        rounds += 1;
        if rounds > 10_000 {
            return Err(cerr(&x, "value-object expansion does not terminate"));
        }
        let t = expansion_mode(
            &x,
            has_input,
            p.compat.rules().message_rules() == MessageRules::Pd,
        )?
        .expect("value objects expand");
        // A `sel` / `select` / `route` of the patch itself, not of an expansion ([`USER_CASES_TAG`]).
        let user_cases = !origin.contains_key(&x.index.untyped())
            && matches!(x.name.as_str(), "sel" | "select" | "route");
        let org = origin
            .get(&x.index.untyped())
            .cloned()
            .unwrap_or((x.index.untyped(), x.name.clone()));
        let n_in = t.n_ports(true);
        let n_out = t.n_ports(false);
        for e in &p.edges {
            if e.src_node == x.index && e.dst_node == x.index {
                self_connection_check(&x, e, &t, p.compat.rules().graph_rules() == GraphRules::Pd)?;
            }
            if e.dst_node == x.index && e.dst_inlet >= InletIdx::new(n_in) {
                return Err(
                    cerr::<Diag>(&x, &format!("has no inlet {} in hvcc", e.dst_inlet))
                        .code(Code::HvccPort),
                );
            }
            if e.src_node == x.index && e.src_outlet >= OutletIdx::new(n_out) {
                return Err(
                    cerr::<Diag>(&x, &format!("has no outlet {} in hvcc", e.src_outlet))
                        .code(Code::HvccPort),
                );
            }
        }
        // New nodes.
        let mut map: HashMap<usize, usize> = HashMap::new();
        let mut inlet_obj: HashMap<usize, usize> = HashMap::new();
        let mut outlet_obj: HashMap<usize, OutletIdx> = HashMap::new();
        for (ti, ob) in t.objs.iter().enumerate() {
            let node = match ob {
                TObj::Skip => continue,
                TObj::Inlet(j) => {
                    inlet_obj.insert(*j, ti);
                    continue;
                }
                TObj::Outlet(j) => {
                    outlet_obj.insert(ti, *j);
                    continue;
                }
                TObj::Obj(name, args) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: args.clone(),
                    body: if user_cases && name.starts_with(super::prims::HV_SWITCH) {
                        vec![USER_CASES_TAG.to_string()]
                    } else {
                        Vec::new()
                    },
                },
                TObj::ObjBody(name, toks) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Object,
                    name: name.clone(),
                    args: toks.iter().map(|t| Arg::Sym(t.clone())).collect(),
                    body: toks.clone(),
                },
                TObj::Msg(body) => Node {
                    index: NodeId::from_untyped(next),
                    kind: NodeKind::Placeholder,
                    name: "msg".to_string(),
                    args: Vec::new(),
                    body: body.clone(),
                },
            };
            map.insert(ti, next);
            origin.insert(next, org.clone());
            p.nodes.push(node);
            next += 1;
        }
        // An outlet's outer connections, in order; one back into the object itself (a pd-mode self-connection)
        // goes where that inlet's template connections go.
        let outer_out = |j: OutletIdx| -> Vec<(usize, usize)> {
            p.edges
                .iter()
                .filter(|e| e.src_node == x.index && e.src_outlet == j)
                .flat_map(|e| {
                    if e.dst_node == x.index {
                        self_inlet_targets(&t, &inlet_obj, &map, e.dst_inlet)
                    } else {
                        vec![(e.dst_node.untyped(), e.dst_inlet.index())]
                    }
                })
                .collect()
        };
        // The targets of a template connection's destination (an outlet resolves
        // to that outlet's outer connections, in order).
        let resolve = |b: usize, bi: usize| -> Vec<(usize, usize)> {
            match outlet_obj.get(&b) {
                Some(j) => outer_out(*j),
                None => vec![(map[&b], bi)],
            }
        };
        let mut edges = Vec::new();
        for e in &p.edges {
            if e.src_node == x.index {
                continue;
            }
            if e.dst_node == x.index {
                if let Some(ti) = inlet_obj.get(&e.dst_inlet.index()) {
                    for (a, _ao, b, bi) in &t.conns {
                        if a == ti {
                            for (d, di) in resolve(*b, *bi) {
                                edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: NodeId::from_untyped(d),
                                    dst_inlet: InletIdx::new(di),
                                });
                            }
                        }
                    }
                }
                continue;
            }
            edges.push(e.clone());
        }
        for (a, ao, b, bi) in &t.conns {
            if let Some(&sa) = map.get(a) {
                for (d, di) in resolve(*b, *bi) {
                    edges.push(Edge {
                        src_node: NodeId::from_untyped(sa),
                        src_outlet: OutletIdx::new(*ao),
                        dst_node: NodeId::from_untyped(d),
                        dst_inlet: InletIdx::new(di),
                    });
                }
            }
        }
        p.edges = edges;
        p.nodes.retain(|n| n.index != x.index);
    }
}

/// The check on a connection `e` from the object `x` an expansion `t` replaces into `x` itself. hvcc mode refuses it
/// (hvcc fails at generation: hv2ir `HeavyLangObject.py` `replace_connection`, ValueError ... is not in list). The
/// pd modes (`pd`) take it as Pd does (src/m_obj.c `obj_connect`: the outlet sends along it in the order the
/// connections were made), the expansion rewiring it to the nodes the inlet feeds ([`self_inlet_targets`]); only an
/// inlet the template wires straight to an outlet is refused there, as its rewired edge would have no inner node.
pub(super) fn self_connection_check(x: &Node, e: &Edge, t: &Tmpl, pd: bool) -> Result<(), Diag> {
    let refusal = |why: &str| {
        Err(cerr::<Diag>(
            x,
            &format!(
                "is connected to its own inlet (outlet {} -> inlet {}): {}",
                e.src_outlet, e.dst_inlet, why
            ),
        )
        .code(Code::BadConnection))
    };
    if !pd {
        return refusal(
            "hvcc fails at generation on a control self-connection, so it is not supported",
        );
    }
    let inlet = t
        .objs
        .iter()
        .position(|o| matches!(o, TObj::Inlet(j) if *j == e.dst_inlet.index()));
    let through = inlet.is_some_and(|ti| {
        t.conns
            .iter()
            .any(|(a, _, b, _)| *a == ti && matches!(t.objs[*b], TObj::Outlet(_)))
    });
    if through {
        return refusal(
            "its expansion passes that inlet straight to an outlet, so the connection is not supported",
        );
    }
    Ok(())
}

/// Where a pd-mode self-connection into inlet `inlet` of an expanded object goes: the nodes that inlet's template
/// connections reach (`inlet_obj`: port -> template index; `map`: template index -> new node), in the template's
/// connection order, as Pd's inlet passes the message on. [`self_connection_check`] has refused an inlet wired
/// straight to an outlet.
pub(super) fn self_inlet_targets(
    t: &Tmpl,
    inlet_obj: &HashMap<usize, usize>,
    map: &HashMap<usize, usize>,
    inlet: InletIdx,
) -> Vec<(usize, usize)> {
    let Some(ti) = inlet_obj.get(&inlet.index()) else {
        return Vec::new();
    };
    t.conns
        .iter()
        .filter(|(a, _, _, _)| a == ti)
        .filter_map(|(_, _, b, bi)| map.get(b).map(|m| (*m, *bi)))
        .collect()
}

/// The value-object classes the static schedule also models when their output reaches a signal object: a
/// deterministic value class, whose message output the schedule's simulation computes at the loadbang instant (and, in
/// the pd modes, at a scheduled dispatch: `Sim::folds_at`) and
/// whose effect on the signal graph is the same constant a control binop gives. Every other value class keeps its
/// refusal there (`observable_values`). The messages each class takes there are checked by the simulation
/// (`Sim::lifted_input_refusal`).
pub(super) const SIGNAL_LIFTED_VALUE_CLASSES: &[&str] = &[
    "f", "float", "i", "int", "sel", "select", "route", "spigot", "moses", "clip", "mtof", "ftom",
    "dbtopow", "dbtorms", "powtodb", "rmstodb", "change", "swap", "pack", "unpack", "list",
    "symbol",
];

/// The `list` sub-selectors [`SIGNAL_LIFTED_VALUE_CLASSES`]'s `list` covers (`list store` keeps its refusal; the
/// pd modes also lift `list fromsymbol` and `list tosymbol`, Pd's objects there: [`is_signal_lifted_value`]).
const SIGNAL_LIFTED_LIST_TYPES: &[&str] = &["append", "prepend", "split", "trim", "length"];

/// Is `n` one of [`SIGNAL_LIFTED_VALUE_CLASSES`]? A `sel` / `select` / `route` is one with at least one case, in hvcc
/// mode only with float cases: there a symbol case (and a box with none, which hvcc refuses; the pd modes have written
/// in Pd's case 0 by then, [`PD_BARE_CONTROL`]) keeps its refusal. `symbol` is one in the pd modes only. A `pack` / `unpack`
/// is one only with float slots (a number, `f` or `float`; `pack`'s no-argument default is two float slots): a
/// symbol or pointer slot keeps its refusal, except a symbol slot (`s` / `symbol`) in the pd modes. A `list` is one with a [`SIGNAL_LIFTED_LIST_TYPES`] sub-selector (or
/// none: `list append`) and no creation argument after it; in the pd modes (`pd`) also `list append` / `list
/// prepend` with any arguments (an abstraction's `$1 $2` given a symbol), `list split` with one float argument, `[list <float>...]` (Pd's `list_new`:
/// `list append` with those arguments) and `list fromsymbol` / `list tosymbol`.
fn is_signal_lifted_value(n: &Node, pd: bool) -> bool {
    if n.kind != NodeKind::Object || !SIGNAL_LIFTED_VALUE_CLASSES.contains(&n.name.as_str()) {
        return false;
    }
    match n.name.as_str() {
        // Pd's `symbol` object (the pd modes' expansion): the symbol it holds reaches a signal object only through
        // a lifted box that turns it into a float (a `sel` / `route` case, a `list length`); one reaching the
        // signal object itself is refused by the simulation.
        "symbol" => pd,
        // The pd modes' simulation compares a symbol case as Pd does (`Sim`'s `__switchcase`, `pd_route_types`);
        // a symbol that then reaches a signal object is refused there.
        "sel" | "select" | "route" => {
            !n.args.is_empty() && (pd || n.args.iter().all(|a| matches!(a, Arg::Num(_))))
        }
        // The pd modes' simulation runs Pd's `pack` (`Sim::pd_pack`), symbol slots too; a symbol that then reaches
        // a signal object is Pd's post there or refused.
        "pack" => n.args.iter().all(|a| match a {
            Arg::Num(_) => true,
            Arg::Sym(s) => s == "f" || s == "float" || (pd && (s == "s" || s == "symbol")),
        }),
        // The pd modes' simulation carries a symbol atom out of an `unpack` symbol slot (`Sim`'s `__slice`); the
        // symbol itself reaching a signal object is refused there.
        "unpack" => n.args.iter().all(|a| match a {
            Arg::Num(_) => true,
            Arg::Sym(s) => s == "f" || s == "float" || (pd && (s == "s" || s == "symbol")),
        }),
        "list" => {
            let nums = |a: &[Arg]| a.iter().all(|x| matches!(x, Arg::Num(_)));
            match n.args.as_slice() {
                [] => true,
                [Arg::Sym(s), ..] if s == "fromsymbol" || s == "tosymbol" => pd,
                [Arg::Sym(s)] => SIGNAL_LIFTED_LIST_TYPES.contains(&s.as_str()),
                [Arg::Sym(s), _, ..] if s == "append" || s == "prepend" => pd,
                [Arg::Sym(s), Arg::Num(_)] if s == "split" => pd,
                [Arg::Num(_), ..] => pd && nums(&n.args),
                _ => false,
            }
        }
        _ => true,
    }
}

/// The value objects (and inputs-fed `bng`s) of `patch` whose output
/// is OBSERVED only through `print`: every node reachable from it (edges of any
/// outlet, control buses) is a control object, and a `print` is among them —
/// or the node has no input at all (inert; hvcc removes it). Every other value
/// object (one that can reach a signal object, or a fed one whose output reaches
/// no print) keeps its refusal, text unchanged, except a
/// [`SIGNAL_LIFTED_VALUE_CLASSES`] object when `lift` is set: it is kept when it
/// reaches a signal object and every value object it reaches is itself kept (a
/// lifted object that reaches a refused one would only move the refusal's text).
/// In the pd modes that build also judges each named `value` box and `vcommon` (Pd's one float per name, which
/// `Sim::pd_value_send` models) the same way: what one of them reaches includes the name's other boxes and the
/// control `expr`s that read the name, and an `expr` that stores into a name reaches the name's boxes.
/// Returns every kept node and, of them, the lifted ones.
pub(super) fn observable_values(
    patch: &Patch,
    defs: &[TableDef],
    sigctl: bool,
    lift: bool,
) -> (HashSet<usize>, HashSet<usize>) {
    let pd_value_lift = lift && patch.compat.rules().route_rules() == RouteRules::Pd;
    // On that build, each control `expr`'s bare names and the names it stores into, in a patch with a `value` box.
    let expr_names: Vec<(usize, Vec<String>, Vec<String>)> =
        if pd_value_lift && patch.nodes.iter().any(|n| pd_value_name(n).is_some()) {
            patch
                .nodes
                .iter()
                .filter_map(|n| {
                    super::ctlexpr::pd_expr_value_names(n).map(|(a, b)| (n.index.untyped(), a, b))
                })
                .collect()
        } else {
            Vec::new()
        };
    let mut bus: HashMap<String, Vec<usize>> = HashMap::new();
    for n in &patch.nodes {
        if is_recv_obj(n) {
            if let Ok(nm) = bus_name(n) {
                bus.entry(nm).or_default().push(n.index.untyped());
            }
        }
    }
    let succ = |i: usize| -> Vec<usize> {
        let mut v: Vec<usize> = patch
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::from_untyped(i))
            .map(|e| e.dst_node.untyped())
            .collect();
        if let Some(n) = patch.node(NodeId::from_untyped(i)) {
            if is_send_obj(n) {
                if let Ok(nm) = bus_name(n) {
                    v.extend(bus.get(&nm).cloned().unwrap_or_default());
                }
            }
            // A pd-mode `list store`'s `[send NAME(` reaches the receives of NAME at once.
            for nm in super::msg::pd_list_store_send_names(patch, n) {
                v.extend(bus.get(&nm).cloned().unwrap_or_default());
            }
            // So does a pd-mode `f` / `float` / `int`'s (`pdfloat_send`, `pdint_send`): the constant `send NAME`
            // messages of the message boxes wired into its left inlet.
            if patch.compat.rules().class_model() == ClassModel::Pd
                && matches!(n.name.as_str(), "f" | "float" | "i" | "int")
            {
                for e in patch.edges.iter().filter(|e| {
                    e.dst_node == NodeId::from_untyped(i) && e.dst_inlet == InletIdx::new(0)
                }) {
                    let Some(m) = patch.node(e.src_node) else {
                        continue;
                    };
                    let Ok(sp) = super::msg::split_msg_in(patch.compat, m) else {
                        continue;
                    };
                    for msg in &sp.local {
                        if let [sel, nm, ..] = msg.as_slice() {
                            if sel == "send" {
                                v.extend(bus.get(nm).cloned().unwrap_or_default());
                            }
                        }
                    }
                }
            }
            // On the pd modes' lifted build a float stored into a `value` name (by a box of the name or by its
            // `vcommon`, the name's receiver) is what every box of the name outputs on a bang: each reaches the
            // others.
            // So does a control `expr` that reads the name; one that stores into a name reaches its boxes.
            if pd_value_lift {
                let boxes_of = |nm: &str| -> Vec<usize> {
                    patch
                        .nodes
                        .iter()
                        .filter(|m| {
                            m.index != NodeId::from_untyped(i)
                                && pd_value_name(m).as_deref() == Some(nm)
                        })
                        .map(|m| m.index.untyped())
                        .collect()
                };
                if let Some(nm) = pd_value_or_vcommon_name(n) {
                    v.extend(boxes_of(&nm));
                    v.extend(
                        expr_names
                            .iter()
                            .filter(|(_, names, _)| names.contains(&nm))
                            .map(|(x, _, _)| *x),
                    );
                }
                if let Some((_, _, stored)) = expr_names.iter().find(|(x, _, _)| *x == i) {
                    for nm in stored {
                        v.extend(boxes_of(nm));
                    }
                }
            }
        }
        v
    };
    let is_fed = |n: &Node| patch.edges.iter().any(|e| e.dst_node == n.index);
    // The nodes this function judges: a value object, a declared table's reader / writer, a fed `bng` / `tgl`;
    // on the pd modes' lifted build also a named `value` box and a `vcommon`.
    // A `tabread` / `tabwrite` of a declared table is a value object here.
    let judged = |n: &Node| {
        let fed = is_fed(n);
        is_value_obj(n)
            || (pd_value_lift && pd_value_or_vcommon_name(n).is_some())
            || (is_table_obj(n) && table_resolves(n, defs))
            || (n.kind == NodeKind::Object && n.name == "bng" && fed)
            || (n.name == "tgl" && is_fed_gui_lib(n, fed))
    };
    let mut ok: HashSet<usize> = HashSet::new();
    let pd_tables: Option<Vec<String>> = (patch.compat.rules().route_rules() == RouteRules::Pd)
        .then(|| super::prims::pd_declared_tables(patch));
    // The lifted-class objects that reach a signal object, with every node each one reaches.
    let mut lifted: HashMap<usize, HashSet<usize>> = HashMap::new();
    for n in &patch.nodes {
        let fed = is_fed(n);
        // A `tabwrite` is observed through its table (its outlet never sends: cTabwrite).
        let tab = is_table_obj(n) && table_resolves(n, defs);
        if !judged(n) {
            continue;
        }
        if tab && n.name == "tabwrite" {
            ok.insert(n.index.untyped());
            continue;
        }
        let mut seen = HashSet::new();
        let mut stack = succ(n.index.untyped());
        let (mut sig, mut print) = (false, false);
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            if let Some(d) = patch.node(NodeId::from_untyped(x)) {
                if is_signal_obj(d)
                    && !(sigctl && (d.name == "sig~" || crate::pdparse::is_sigctl_class(&d.name)))
                {
                    sig = true;
                }
                if d.kind == NodeKind::Object && d.name == "print" {
                    print = true;
                }
                // The pd modes: a send to a declared table is observed through the table (the simulation applies
                // a list, a `const`, and refuses any other method into a table something reads).
                if pd_tables
                    .as_ref()
                    .is_some_and(|t| is_send_obj(d) && bus_name(d).is_ok_and(|nm| t.contains(&nm)))
                {
                    print = true;
                }
                // A message into a timed `sig~` ends there (its value cell, an
                // action); what follows `sig~` is the signal graph, read back only through a
                // `snapshot~` whose own control outlet is reached separately.
                if sigctl && d.kind == NodeKind::Object && d.name == "sig~" {
                    continue;
                }
            }
            stack.extend(succ(x));
        }
        if !sig && (print || !fed) {
            ok.insert(n.index.untyped());
        } else if lift
            && sig
            && (is_signal_lifted_value(n, patch.compat.rules().route_rules() == RouteRules::Pd)
                || (pd_value_lift && pd_value_or_vcommon_name(n).is_some()))
        {
            lifted.insert(n.index.untyped(), seen);
        }
    }
    // A lifted object stays only while everything judged downstream of it is kept: drop the ones that reach a
    // refused object until none changes.
    loop {
        let drop: Vec<usize> = lifted
            .iter()
            .filter(|(_, reach)| {
                reach.iter().any(|x| {
                    !ok.contains(x)
                        && !lifted.contains_key(x)
                        && patch
                            .node(NodeId::from_untyped(*x))
                            .map(judged)
                            .unwrap_or(false)
                })
            })
            .map(|(i, _)| *i)
            .collect();
        if drop.is_empty() {
            break;
        }
        for i in drop {
            lifted.remove(&i);
        }
    }
    let lifted: HashSet<usize> = lifted.keys().copied().collect();
    ok.extend(lifted.iter().copied());
    (ok, lifted)
}

#[cfg(test)]
#[path = "desugar_popmenu_tests.rs"]
mod desugar_popmenu_tests;

#[cfg(test)]
#[path = "desugar/guialias_tests.rs"]
mod guialias_tests;

#[cfg(test)]
#[path = "desugar_prefix_tests.rs"]
mod prefix_tests;

#[cfg(test)]
#[path = "hostfed_gui_tests.rs"]
mod hostfed_gui_tests;

#[cfg(test)]
#[path = "desugar/neverfire_tests.rs"]
mod neverfire_tests;

#[cfg(test)]
#[path = "desugar/noarg_tests.rs"]
mod noarg_tests;

#[cfg(test)]
#[path = "xargs_tests.rs"]
mod xargs_tests;

#[cfg(test)]
#[path = "desugar/sigscalar_tests.rs"]
mod sigscalar_tests;

#[cfg(test)]
#[path = "desugar/filtstatic_tests.rs"]
mod filtstatic_tests;

#[cfg(test)]
#[path = "desugar/linestatic_tests.rs"]
mod linestatic_tests;

#[cfg(test)]
#[path = "desugar/dial_tests.rs"]
mod dial_tests;

#[cfg(test)]
#[path = "desugar/trace_tests.rs"]
mod trace_tests;

#[cfg(test)]
#[path = "desugar/sigedge_tests.rs"]
mod sigedge_tests;

#[cfg(test)]
#[path = "desugar/inletwrong_tests.rs"]
mod inletwrong_tests;

#[cfg(test)]
#[path = "desugar/lopset_tests.rs"]
mod lopset_tests;

#[cfg(test)]
#[path = "desugar/sigset_tests.rs"]
mod sigset_tests;

#[cfg(test)]
#[path = "desugar/atomshare_tests.rs"]
mod atomshare_tests;
