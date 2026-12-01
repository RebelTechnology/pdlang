//! The box-index rule: which records of a `.pd` file take the next index on their canvas
//! (`docs/DESIGN-parser.md`, "Box indices"). Every parser path asks [`x_record`]: the tree
//! ([`super::PdFile::parse`]), the lowering's flattening (`pdtree::legacy`), the node places
//! (`pdtree/places.rs`), [`crate::pdparse`] and the lexer's differential driver ([`crate::pdlex`]).
//!
//! The rule (Pd 0.56-5, f009fd8d): a `#X` record takes the next index of its canvas exactly when Pd
//! creates a box (a gobj) for it; `#X connect` names its two ends by these indices
//! (`canvas_connect`, src/g_editor.c:4558, walks the canvas's box list).

/// How a file is read: as vanilla Pd reads it (`libpd` / `pdlang` mode) or as hvcc's pd2hv does
/// (`hvcc` mode, `hvcc/interpreters/pd2hv/PdParser.py`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Pd,
    Hvcc,
}

/// What a `#X <selector>` record is to its canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XRecord {
    /// It creates a box: it takes the canvas's next index.
    Box,
    /// A record of the canvas that creates no box (a connection, the canvas's or a graph's
    /// settings, a box width, an array of a graph): no index.
    NoIndex,
    /// Pd's reading only: a selector the canvas has no method for. Pd posts `canvas: no method for
    /// '...'` (`pd_defaultanything`, src/m_class.c:300), makes no box and reads on: no index, a
    /// warning, the file loads.
    NoMethod,
    /// A record this reading does not read, a refused file. Pd: a canvas method that is not a
    /// record of a saved file (an editor command, some of which make a box; [`CANVAS_BOX_COMMANDS`],
    /// [`CANVAS_COMMANDS`]) or a typed message (a number, `bang`, `list`, ...). hvcc: "Don't know how
    /// to parse line" (`PdParser.py`).
    Unknown,
}

/// The canvas's methods (Pd 0.56-5, f009fd8d) that make a box where the editor places it: a graph
/// (`glist_glist`, src/g_canvas.c:2129) and the IEM GUIs (`canvas_bng` ... `canvas_numbox`,
/// 2140-2160). Pd would give such a record an index; pdlang does not read it.
pub const CANVAS_BOX_COMMANDS: &[&str] = &[
    "graph", "bng", "toggle", "vslider", "hslider", "hdial", "vdial", "hradio", "vradio",
    "vumeter", "mycnv", "numbox",
];

/// The canvas's other methods that are not records of a saved file (Pd 0.56-5, f009fd8d): commands
/// of the canvas (src/g_canvas.c 2164-2194: `pop`, `loadbang`, `vis`, ...), of a graph (src/g_graph.c
/// 1171-1187: `bounds`, `xticks`, `sort`, ...), of the editor (src/g_editor.c 5124-5188: `mouse`,
/// `paste`, `disconnect`, ...) and of saving (src/g_readwrite.c 894-909). Pd runs them as it reads
/// the file; pdlang does not model them.
pub const CANVAS_COMMANDS: &[&str] = &[
    // src/g_canvas.c
    "pop",
    "loadbang",
    "setbounds",
    "relocate",
    "vis",
    "menu-open",
    "map",
    "dirty",
    "clear",
    "click",
    "dsp",
    "rename",
    // src/g_graph.c
    "bounds",
    "goprect",
    "xticks",
    "yticks",
    "menuarray",
    "sort",
    // src/g_editor.c
    "mouse",
    "mouseup",
    "key",
    "motion",
    "menuclose",
    "cut",
    "copy",
    "paste",
    "paste-replace",
    "duplicate",
    "selectall",
    "deselectall",
    "reselect",
    "cycleselect",
    "undo",
    "redo",
    "tidy",
    "connect_selection",
    "texteditor",
    "editmode",
    "print",
    "menufont",
    "font",
    "zoom",
    "find",
    "findagain",
    "findparent",
    "done-popup",
    "donecanvasdialog",
    "arraydialog",
    "triggerize",
    "disconnect",
    // src/g_readwrite.c
    "write",
    "read",
    "mergefile",
    "savetofile",
    "saveto",
    "saved",
    "menusave",
    "menusaveas",
];

/// The selectors Pd dispatches by the message's type before a method is looked up (`pd_bang`,
/// `pd_float`, `pd_list`, ..., src/m_class.c): a canvas's default handlers, not modelled.
const TYPED_SELECTORS: &[&str] = &["bang", "float", "symbol", "list", "pointer"];

/// A record's second atom that Pd reads as a number (`#X 5;`: a float or list message).
fn is_number(sel: &str) -> bool {
    let s = sel.strip_prefix(['-', '+']).unwrap_or(sel);
    let s = s.strip_prefix('.').unwrap_or(s);
    s.starts_with(|c: char| c.is_ascii_digit()) && sel.parse::<f64>().is_ok()
}

/// Pd's reading: why the [`XRecord::Unknown`] or [`XRecord::NoMethod`] record `#X <selector>` is
/// not read (the tree's `unknown-record` text, a pd-mode refusal's reason, the warning's text).
pub fn pd_unread_text(selector: &str) -> String {
    if CANVAS_BOX_COMMANDS.contains(&selector) {
        format!(
            "`#X {}` is not a record pdlang reads (Pd: a canvas command that makes a box here, so the file's \
             box indices would not be pdlang's)",
            selector
        )
    } else if CANVAS_COMMANDS.contains(&selector) {
        format!(
            "`#X {}` is not a record pdlang reads (Pd: a canvas command it runs as it reads the file, which \
             pdlang does not model)",
            selector
        )
    } else if TYPED_SELECTORS.contains(&selector) || is_number(selector) {
        format!(
            "`#X {}` is not a record pdlang reads (Pd: a typed message to the canvas, which pdlang does not \
             model)",
            selector
        )
    } else {
        format!(
            "`#X {}` is ignored, as Pd ignores it (Pd: \"canvas: no method for '{}'\", no box)",
            selector, selector
        )
    }
}

/// THE answer to "does this `#X` record take an index" (`selector` is the record's second atom).
///
/// | selector | Pd | hvcc |
/// |---|---|---|
/// | `obj`, `msg`, `floatatom`, `symbolatom`, `text`, `restore` | box | box |
/// | `listbox`, `scalar` | box | unknown |
/// | `connect`, `coords`, `array`, `declare`, `f` | no index | no index |
/// | `xlabel`, `ylabel` | no index | unknown |
/// | a canvas command ([`CANVAS_BOX_COMMANDS`], [`CANVAS_COMMANDS`]), a typed message | unknown | unknown |
/// | any other (no canvas method) | no method | unknown |
///
/// Pd's methods (src/g_canvas.c): `restore` 2112 (the sub-patch's or graph's box in its parent,
/// `canvas_restore` -> `canvas_objfor`), `coords` 2114, `obj` 2118, `msg` 2120, `floatatom` 2122,
/// `listbox` 2124, `symbolatom` 2126, `text` 2128 (a comment), `scalar` 2132 (`glist_scalar`,
/// src/g_scalar.c:311), `connect` 2136, `declare` 2201 (`canvas_declare`: the canvas's search path;
/// a `[declare]` BOX is `#X obj ... declare`), `f` 2205 (`canvas_f`: the width of the box before
/// it); a graph's (src/g_graph.c): `xlabel` 1177, `ylabel` 1181, `array` 1183 (the array's box is
/// its graph's `#X restore`). The canvas's other methods (`graph` 2129, `bng`, `toggle`, ... 2140-2160:
/// editor commands that make a box where the mouse is; `pop`, `loadbang`, `vis`, ...) never appear in
/// a saved file and are unknown: Pd would run them. A selector with no canvas method at all is Pd's
/// "no method" post and nothing else: no box, the file loads. A scalar whose template does not exist when it is read creates no box
/// (`glist_scalar`: "no such template", an error Pd posts); the rule counts it, as Pd-saved files
/// write the template (`#N struct`) first.
///
/// hvcc (`PdParser.py` `graph_from_file`): `obj`, `msg`, `floatatom`, `symbolatom`, `text` and a
/// sub-canvas (counted at its `#N canvas`, the same place in the parent's order as its restore) take
/// `pd_obj_counter`; `connect`, `array`, `declare`, `coords`, `f` do not; any other selector is
/// "Don't know how to parse line".
pub fn x_record(selector: &str, reading: Reading) -> XRecord {
    match (selector, reading) {
        ("obj" | "msg" | "floatatom" | "symbolatom" | "text" | "restore", _) => XRecord::Box,
        ("listbox" | "scalar", Reading::Pd) => XRecord::Box,
        ("connect" | "coords" | "array" | "declare" | "f", _) => XRecord::NoIndex,
        ("xlabel" | "ylabel", Reading::Pd) => XRecord::NoIndex,
        (s, Reading::Pd)
            if !(CANVAS_BOX_COMMANDS.contains(&s)
                || CANVAS_COMMANDS.contains(&s)
                || TYPED_SELECTORS.contains(&s)
                || is_number(s)) =>
        {
            XRecord::NoMethod
        }
        _ => XRecord::Unknown,
    }
}

/// Is `#N <selector>` a record this reading accepts? `canvas` opens a canvas (src/g_canvas.c:2109,
/// `pd_canvasmaker`); in Pd `struct` declares a template (`template_usetemplate`,
/// src/g_template.c:679) and is read and ignored: neither takes a box index. pdlang's hvcc mode
/// refuses `#N struct` (hvcc ignores it, but the file's scalars are lines hvcc cannot parse).
pub fn n_record_ok(selector: Option<&str>, reading: Reading) -> bool {
    match selector {
        Some("canvas") => true,
        Some("struct") => reading == Reading::Pd,
        _ => false,
    }
}

/// Does the lowering's flattening (`pdtree::legacy`, [`crate::pdparse`]) number this `#X` record as a
/// node? A box; under hvcc's reading also an unknown record: hvcc refuses the file, and the lowering
/// keeps such a record as a placeholder node so that its refusal names it. Under Pd's reading an
/// unknown record is refused before it is numbered, and a no-method record is skipped.
pub(crate) fn takes_node(selector: &str, reading: Reading) -> bool {
    match x_record(selector, reading) {
        XRecord::Box => true,
        XRecord::NoIndex | XRecord::NoMethod => false,
        XRecord::Unknown => reading == Reading::Hvcc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_record_kind_in_each_reading() {
        use Reading::*;
        use XRecord::*;
        let rows: &[(&str, XRecord, XRecord)] = &[
            ("obj", Box, Box),
            ("msg", Box, Box),
            ("floatatom", Box, Box),
            ("symbolatom", Box, Box),
            ("text", Box, Box),
            ("restore", Box, Box),
            ("listbox", Box, Unknown),
            ("scalar", Box, Unknown),
            ("connect", NoIndex, NoIndex),
            ("coords", NoIndex, NoIndex),
            ("array", NoIndex, NoIndex),
            ("declare", NoIndex, NoIndex),
            ("f", NoIndex, NoIndex),
            ("xlabel", NoIndex, Unknown),
            ("ylabel", NoIndex, Unknown),
            ("graph", Unknown, Unknown),
            ("bng", Unknown, Unknown),
            ("pop", Unknown, Unknown),
            ("disconnect", Unknown, Unknown),
            ("menusave", Unknown, Unknown),
            ("xticks", Unknown, Unknown),
            ("bang", Unknown, Unknown),
            ("5", Unknown, Unknown),
            ("-.5", Unknown, Unknown),
            ("bogus", NoMethod, Unknown),
            ("frobnicate", NoMethod, Unknown),
            ("inf", NoMethod, Unknown),
        ];
        for &(sel, pd, hv) in rows {
            assert_eq!(x_record(sel, Pd), pd, "{} Pd", sel);
            assert_eq!(x_record(sel, Hvcc), hv, "{} hvcc", sel);
        }
        assert!(takes_node("scalar", Pd) && takes_node("scalar", Hvcc));
        assert!(!takes_node("xlabel", Pd) && takes_node("xlabel", Hvcc));
        assert!(!takes_node("bogus", Pd) && takes_node("bogus", Hvcc));
        assert!(pd_unread_text("bogus").contains("\"canvas: no method for 'bogus'\""));
        assert!(pd_unread_text("bng").contains("makes a box"));
        assert!(pd_unread_text("pop").contains("runs as it reads"));
        assert!(pd_unread_text("7").contains("typed message"));
        assert!(!takes_node("declare", Pd) && !takes_node("f", Hvcc));
        assert!(n_record_ok(Some("canvas"), Hvcc) && n_record_ok(Some("struct"), Pd));
        assert!(!n_record_ok(Some("struct"), Hvcc) && !n_record_ok(Some("graph"), Pd));
        assert!(!n_record_ok(None, Pd));
    }
}
