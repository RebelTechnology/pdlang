//! pdlang native Pd patch parser — FIRST SLICE (Phase 3, cycle 8).
//!
//! This is the very first increment of pdlang's OWN (Rust) `.pd` patch parser,
//! the parser half of charter G3 (a real compiler, not the hvcc Python
//! pipeline). It is deliberately **scoped to exactly the record types that
//! `test-osc.pd` uses** — it is NOT a general Pd grammar (that is grown in later
//! Phase-3 cycles, vertical-slice-first, brief §8 / Plan D4). The honest test of
//! this slice is not breadth but that it DRIVES codegen: `build_slice0_module`
//! builds the osc~→dac~ graph from THIS parse, not from hard-coded literals.
//!
//! ## What this parser HANDLES (and only this)
//!
//! Pd files are a flat, line-oriented list of **records**; each record is
//! terminated by a semicolon `;` and split into tokens on spaces (see
//! `docs/RESEARCH-parsers-and-grammars.md` Part A, grounded in hvcc's
//! `PdParser.py`). This slice recognises three record chunk types:
//!
//! - `#N canvas <x> <y> <w> <h> [fontsize]` — opens the patch. REQUIRED as the
//!   first record (a `.pd` file must begin with `#N canvas`); its geometry args
//!   are parsed positionally but otherwise unused by this slice.
//! - `#X obj <x> <y> <class> [args…]` — declares an object node. The node's
//!   **index** is its 0-based declaration order among node records (here:
//!   `dac~`=0, `osc~ 440`=1, `osc~ 880`=2). The object class (e.g. `osc~`,
//!   `dac~`) and its trailing args are captured; numeric args are parsed as
//!   `f64` where they parse, otherwise kept as the raw string.
//! - `#X connect <src-node> <src-outlet> <dst-node> <dst-inlet>` — one edge from
//!   an object's outlet to another object's inlet, all four as integer indices.
//!
//! ## What this parser DOES NOT handle (reports as unknown / ignores)
//!
//! - `#X msg`, `#X text`, `#X floatatom`, `#X symbolatom`, `#X restore`,
//!   `#X coords`, `#X array`, `#A …`, abstractions, `$N`/`$0` argument
//!   resolution, nested sub-canvases, escaped spaces/semicolons inside tokens,
//!   and multi-physical-line records. These are **out of scope for this slice.**
//!   Policy (documented, not silent): any `#X <other>` record is **ignored**
//!   (tolerated, counted in `ignored_records`) so the parser does not choke on a
//!   patch carrying comments/GUI props; a record that is positively malformed
//!   for a type we DO handle (e.g. a `#X connect` without four integer fields,
//!   or an `#X obj` missing its class) is a hard `ParseError` — we never
//!   silently mis-parse a record we claim to support. `#N` chunks other than
//!   `canvas` are an error (a `.pd` opens with `#N canvas`).
//! - **Object-index counting caveat (honest scope):** only `#X obj` records
//!   create nodes in this slice. Real Pd also counts `#X msg`, `#X floatatom`,
//!   `#X symbolatom`, `#X text` etc. in the same per-canvas ordinal that
//!   `connect` indexes into. `test-osc.pd` contains only `#X obj` nodes, so the
//!   indices are correct here; a patch mixing node kinds would mis-wire until a
//!   later cycle widens the node set. This limit is intentional and gated by the
//!   parity oracle (a mis-wire breaks G1 immediately).

use std::fmt;

/// One parsed object argument: a number where it parses as one, else the raw
/// token. (`osc~`'s frequency is a `Num`; a symbol arg would be a `Sym`.)
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Num(f64),
    Sym(String),
}

impl Arg {
    /// The numeric value if this arg is a number.
    pub fn as_num(&self) -> Option<f64> {
        match self {
            Arg::Num(n) => Some(*n),
            Arg::Sym(_) => None,
        }
    }
}

/// A parsed object node (`#X obj`). `index` is the 0-based declaration order
/// among node records (the ordinal `#X connect` references).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub index: usize,
    /// Object class, e.g. "osc~", "dac~".
    pub name: String,
    /// Trailing creation args after the class (osc~'s freq, etc.).
    pub args: Vec<Arg>,
}

/// A parsed connection (`#X connect src_node src_outlet dst_node dst_inlet`).
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub src_node: usize,
    pub src_outlet: usize,
    pub dst_node: usize,
    pub dst_inlet: usize,
}

/// The parsed patch: a typed node+edge graph. This is the graph the IR emitter
/// (`slice0::build_module_from_patch`) consumes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Patch {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Count of records tolerated-but-ignored (unknown `#X <other>`), for the
    /// honest coverage line — a silent ignore is not acceptable (C6).
    pub ignored_records: usize,
}

impl Patch {
    /// Find a node by index.
    pub fn node(&self, index: usize) -> Option<&Node> {
        self.nodes.iter().find(|n| n.index == index)
    }
}

/// A parse failure. Carries the 1-based record number and a reason — we fail
/// loudly rather than mis-parse a record type we claim to support (C6).
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub record: usize,
    pub reason: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "pd parse error (record {}): {}",
            self.record, self.reason
        )
    }
}

impl std::error::Error for ParseError {}

/// Parse a `.pd` patch's text into a typed node+edge graph.
///
/// Scope: `#N canvas`, `#X obj`, `#X connect` (the `test-osc.pd` subset — see
/// the module docs). Records are split on `;`; tokens on ASCII spaces. Blank
/// segments (trailing newline after the last `;`) are skipped. The first record
/// MUST be `#N canvas`.
pub fn parse_patch(text: &str) -> Result<Patch, ParseError> {
    let mut patch = Patch::default();
    let mut node_index: usize = 0;
    let mut saw_canvas = false;

    // Records are ';'-terminated. Split on ';', trim each segment; a segment
    // that is empty after trimming (e.g. the tail after the final ';') is not a
    // record. NB (scope): this slice does not implement escaped-';' handling —
    // none of the handled record types embed one, and a msg box (which can) is
    // out of scope and ignored.
    for (seg_no, raw) in text.split(';').enumerate() {
        let seg = raw.trim();
        if seg.is_empty() {
            continue;
        }
        let record = seg_no + 1;
        // Tokenise on whitespace (collapses the CRLF/newline that joined onto
        // the previous ';'). This slice does not implement escaped-space tokens.
        let toks: Vec<&str> = seg.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }

        match toks[0] {
            "#N" => {
                // Only `#N canvas` is valid; a `.pd` opens with it.
                if toks.get(1) != Some(&"canvas") {
                    return Err(ParseError {
                        record,
                        reason: format!(
                            "unsupported #N chunk `{}` (only `#N canvas` handled)",
                            toks.get(1).copied().unwrap_or("")
                        ),
                    });
                }
                saw_canvas = true;
                // Geometry args (x y w h [fontsize]) parsed positionally but
                // unused by this slice; no validation beyond the chunk type.
            }
            "#X" => {
                if !saw_canvas {
                    return Err(ParseError {
                        record,
                        reason: "record before the opening `#N canvas`".to_string(),
                    });
                }
                match toks.get(1).copied() {
                    Some("obj") => {
                        // #X obj <x> <y> <class> [args…]
                        // toks: [#X, obj, x, y, class, args…]
                        if toks.len() < 5 {
                            return Err(ParseError {
                                record,
                                reason: "`#X obj` missing x/y/class".to_string(),
                            });
                        }
                        let name = toks[4].to_string();
                        let args = toks[5..]
                            .iter()
                            .map(|t| match t.parse::<f64>() {
                                Ok(n) => Arg::Num(n),
                                Err(_) => Arg::Sym((*t).to_string()),
                            })
                            .collect();
                        patch.nodes.push(Node {
                            index: node_index,
                            name,
                            args,
                        });
                        node_index += 1;
                    }
                    Some("connect") => {
                        // #X connect <src-node> <src-outlet> <dst-node> <dst-inlet>
                        if toks.len() < 6 {
                            return Err(ParseError {
                                record,
                                reason: "`#X connect` needs 4 integer fields".to_string(),
                            });
                        }
                        let parse_idx = |t: &str, what: &str| -> Result<usize, ParseError> {
                            t.parse::<usize>().map_err(|_| ParseError {
                                record,
                                reason: format!("`#X connect` {} `{}` is not an integer", what, t),
                            })
                        };
                        let src_node = parse_idx(toks[2], "src-node")?;
                        let src_outlet = parse_idx(toks[3], "src-outlet")?;
                        let dst_node = parse_idx(toks[4], "dst-node")?;
                        let dst_inlet = parse_idx(toks[5], "dst-inlet")?;
                        patch.edges.push(Edge {
                            src_node,
                            src_outlet,
                            dst_node,
                            dst_inlet,
                        });
                    }
                    _ => {
                        // Any other `#X …` record (msg, text, floatatom, restore,
                        // coords, array, …) is tolerated-but-ignored — DOCUMENTED,
                        // not silent (counted). Out of scope for this slice.
                        patch.ignored_records += 1;
                    }
                }
            }
            "#A" => {
                // Array data rows — out of scope, tolerated.
                patch.ignored_records += 1;
            }
            other => {
                return Err(ParseError {
                    record,
                    reason: format!("unrecognised chunk type `{}`", other),
                });
            }
        }
    }

    if !saw_canvas {
        return Err(ParseError {
            record: 0,
            reason: "no `#N canvas` record (not a Pd patch)".to_string(),
        });
    }

    Ok(patch)
}

/// Pretty human dump of the parsed graph (nodes + edges) for evidence files.
pub fn dump(patch: &Patch) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "parsed patch: {} node(s), {} edge(s), {} ignored record(s)\n",
        patch.nodes.len(),
        patch.edges.len(),
        patch.ignored_records
    ));
    s.push_str("nodes:\n");
    for n in &patch.nodes {
        let args: Vec<String> = n
            .args
            .iter()
            .map(|a| match a {
                Arg::Num(x) => format!("{}", x),
                Arg::Sym(x) => x.clone(),
            })
            .collect();
        s.push_str(&format!(
            "  [{}] {} {}\n",
            n.index,
            n.name,
            if args.is_empty() {
                "(no args)".to_string()
            } else {
                args.join(" ")
            }
        ));
    }
    s.push_str("edges:\n");
    for e in &patch.edges {
        s.push_str(&format!(
            "  {}:{} -> {}:{}\n",
            e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical `test-osc.pd` as an embedded fixture (the patch itself is
    /// at ../owl-hvcc-migration/upstream/hvcc/tests/pd/signal/test-osc.pd; we
    /// embed the few lines here so the unit test needs no external file).
    const TEST_OSC_PD: &str = "#N canvas 643 316 211 81 10;\n\
        #X obj 23 47 dac~;\n\
        #X obj 23 21 osc~ 440;\n\
        #X obj 78 21 osc~ 880;\n\
        #X connect 1 0 0 0;\n\
        #X connect 2 0 0 1;\n";

    /// DoD: parse test-osc.pd into the expected nodes (dac~ idx 0, osc~440 idx 1,
    /// osc~880 idx 2) and the two connections.
    #[test]
    fn parses_test_osc_nodes_and_edges() {
        let p = parse_patch(TEST_OSC_PD).expect("test-osc.pd must parse");
        assert_eq!(p.nodes.len(), 3, "three object nodes");
        assert_eq!(p.nodes[0].index, 0);
        assert_eq!(p.nodes[0].name, "dac~");
        assert!(p.nodes[0].args.is_empty(), "dac~ has no creation args");
        assert_eq!(p.nodes[1].index, 1);
        assert_eq!(p.nodes[1].name, "osc~");
        assert_eq!(p.nodes[1].args, vec![Arg::Num(440.0)]);
        assert_eq!(p.nodes[2].index, 2);
        assert_eq!(p.nodes[2].name, "osc~");
        assert_eq!(p.nodes[2].args, vec![Arg::Num(880.0)]);

        assert_eq!(p.edges.len(), 2, "two connections");
        // osc~440 (1) outlet 0 -> dac~ (0) inlet 0 (L)
        assert_eq!(
            p.edges[0],
            Edge {
                src_node: 1,
                src_outlet: 0,
                dst_node: 0,
                dst_inlet: 0,
            }
        );
        // osc~880 (2) outlet 0 -> dac~ (0) inlet 1 (R)
        assert_eq!(
            p.edges[1],
            Edge {
                src_node: 2,
                src_outlet: 0,
                dst_node: 0,
                dst_inlet: 1,
            }
        );
        assert_eq!(p.ignored_records, 0);
    }

    /// A `.pd` must open with `#N canvas`.
    #[test]
    fn rejects_patch_without_canvas() {
        let err = parse_patch("#X obj 0 0 dac~;\n").unwrap_err();
        assert!(err.reason.contains("before the opening"), "{}", err);
    }

    /// A `#X connect` with a non-integer field is a hard error (we never
    /// silently mis-parse a record type we support — C6).
    #[test]
    fn rejects_malformed_connect() {
        let bad = "#N canvas 0 0 1 1 10;\n#X obj 0 0 dac~;\n#X connect 0 x 0 0;\n";
        let err = parse_patch(bad).unwrap_err();
        assert!(err.reason.contains("not an integer"), "{}", err);
    }

    /// Unknown `#X` records are tolerated and counted, not fatal.
    #[test]
    fn tolerates_unknown_records() {
        let p = parse_patch("#N canvas 0 0 1 1 10;\n#X text 10 10 a comment;\n#X obj 0 0 dac~;\n")
            .expect("should tolerate #X text");
        assert_eq!(p.nodes.len(), 1);
        assert_eq!(p.ignored_records, 1);
    }
}
