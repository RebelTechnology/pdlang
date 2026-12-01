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
    /// A record this reading does not read. Pd: a canvas method that creates no box in a saved
    /// file, or no method at all (`canvas: no method for '...'`, src/m_class.c:300): no index, an
    /// error. hvcc: "Don't know how to parse line" (`PdParser.py`), a refused file.
    Unknown,
}

/// THE answer to "does this `#X` record take an index" (`selector` is the record's second atom).
///
/// | selector | Pd | hvcc |
/// |---|---|---|
/// | `obj`, `msg`, `floatatom`, `symbolatom`, `text`, `restore` | box | box |
/// | `listbox`, `scalar` | box | unknown |
/// | `connect`, `coords`, `array`, `declare`, `f` | no index | no index |
/// | `xlabel`, `ylabel` | no index | unknown |
/// | any other | unknown | unknown |
///
/// Pd's methods (src/g_canvas.c): `restore` 2112 (the sub-patch's or graph's box in its parent,
/// `canvas_restore` -> `canvas_objfor`), `coords` 2114, `obj` 2118, `msg` 2120, `floatatom` 2122,
/// `listbox` 2124, `symbolatom` 2126, `text` 2128 (a comment), `scalar` 2132 (`glist_scalar`,
/// src/g_scalar.c:311), `connect` 2136, `declare` 2201 (`canvas_declare`: the canvas's search path;
/// a `[declare]` BOX is `#X obj ... declare`), `f` 2205 (`canvas_f`: the width of the box before
/// it); a graph's (src/g_graph.c): `xlabel` 1177, `ylabel` 1181, `array` 1183 (the array's box is
/// its graph's `#X restore`). The canvas's other methods (`graph` 2129, `bng`, `toggle`, ... 2140-2160:
/// editor commands that make a box where the mouse is; `pop`, `loadbang`, `vis`, ...) never appear in
/// a saved file and are unknown. A scalar whose template does not exist when it is read creates no box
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
/// unknown record is refused before it is numbered.
pub(crate) fn takes_node(selector: &str, reading: Reading) -> bool {
    match x_record(selector, reading) {
        XRecord::Box => true,
        XRecord::NoIndex => false,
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
            ("bogus", Unknown, Unknown),
        ];
        for &(sel, pd, hv) in rows {
            assert_eq!(x_record(sel, Pd), pd, "{} Pd", sel);
            assert_eq!(x_record(sel, Hvcc), hv, "{} hvcc", sel);
        }
        assert!(takes_node("scalar", Pd) && takes_node("scalar", Hvcc));
        assert!(!takes_node("xlabel", Pd) && takes_node("xlabel", Hvcc));
        assert!(!takes_node("bogus", Pd) && takes_node("bogus", Hvcc));
        assert!(!takes_node("declare", Pd) && !takes_node("f", Hvcc));
        assert!(n_record_ok(Some("canvas"), Hvcc) && n_record_ok(Some("struct"), Pd));
        assert!(!n_record_ok(Some("struct"), Hvcc) && !n_record_ok(Some("graph"), Pd));
        assert!(!n_record_ok(None, Pd));
    }
}
