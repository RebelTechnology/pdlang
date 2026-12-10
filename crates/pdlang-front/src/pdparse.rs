//! pdlang native Pd patch parser — Phase 3.
//!
//! This is pdlang's OWN (Rust) `.pd` patch parser (a real compiler, not the hvcc
//! Python pipeline). It is still deliberately
//! scoped — it RECOGNISES and LOWERS only `osc~`/`dac~` (the `test-osc.pd`
//! slice) — but its **node-index TOPOLOGY** is correct for the
//! general Pd rule, not just the all-`#X obj` subset. The honest test of the
//! slice remains that it DRIVES codegen: `lower::build_graph_module` builds the
//! signal graph from THIS parse, not from hard-coded literals.
//!
//! ## Pd records: which create a node, which do not
//!
//! Pd files are a flat, line-oriented list of **records**; each record is
//! terminated by a semicolon `;` and split into tokens on spaces (see
//! `docs/RESEARCH-parsers-and-grammars.md` Part A, grounded in hvcc's
//! `PdParser.py` / `pd2hv` and the Pd file format). Objects are referenced in
//! `#X connect` by their **0-based declaration-order index** — the ordinal that
//! advances on every **node-creating** record. Which records those are is the
//! box-index rule (`docs/DESIGN-parser.md` "Box indices"), answered by
//! [`crate::pdtree::boxindex::x_record`]; this parser numbers by hvcc's reading of
//! it, as the production lowering does in hvcc mode.
//!
//! **Node-creating records (each advances the node ordinal):**
//! - `#X obj <x> <y> <class> [args…]` — an object box. This is the ONLY record
//!   this slice LOWERS: its class (e.g. `osc~`, `dac~`) and trailing args are
//!   captured; numeric args are parsed as `f64` where they parse, else the raw
//!   string. An `#X obj` with no class is a legal empty placeholder object in Pd
//!   (it still occupies an index), so it is kept as an unnamed object node.
//! - `#X msg <x> <y> …` — a message box.
//! - `#X floatatom <x> <y> …` — a number box.
//! - `#X symbolatom <x> <y> …` — a symbol box.
//! - `#X text <x> <y> …` — a comment. In Pd a comment STILL occupies a node
//!   ordinal (it is a patchable item), so it advances the index.
//! - `#X restore …` — closes a sub-patch/graph; the resulting sub-patch is a
//!   node in the PARENT canvas and occupies an index.
//! - Any OTHER `#X <selector>` record that is not one of the non-node records
//!   below (`#X listbox`, `#X scalar`, `#X xlabel`, ...: records hvcc does not
//!   read) occupies an index as a TRACKED PLACEHOLDER node (its raw selector,
//!   empty args, `kind = Placeholder`) — NEVER silently skipped: hvcc refuses
//!   such a file, and the lowering's refusal names the placeholder.
//!
//! **Records that do NOT create a node (do not advance the ordinal):**
//! - `#N canvas …` — opens the (sub)canvas; the opening canvas is required as
//!   the first record. (A nested `#N canvas` opens a sub-patch whose eventual
//!   node is produced by the matching `#X restore`; this slice does not yet model
//!   sub-canvas nesting depth, but neither `#N canvas` nor `#X coords`/`#A`
//!   advance the index, which is what matters for `connect` resolution.)
//! - `#X connect <src> <src-outlet> <dst> <dst-inlet>` — an edge, not a node.
//! - `#X coords …` — graph display coordinates, not a node.
//! - `#X array …` — an array declaration header (the `#A` rows carry its data);
//!   the array's own node is created by its sub-canvas `#X restore`, so the
//!   `#X array` header itself does not advance the ordinal.
//! - `#X declare …` — the canvas's search path (a `[declare]` BOX is an `#X obj`).
//! - `#X f N` — the width of the box before it.
//! - `#A …` — array data rows, not a node.
//!
//! ## What this parser still DOES NOT do (honest scope)
//!
//! It LOWERS only `osc~`/`dac~`; every other node kind is a tracked placeholder
//! with no codegen. It does not resolve `$N`/`$0` abstraction args, model
//! sub-canvas nesting depth (a flat single-canvas ordinal is assumed — correct
//! for a flat patch like `test-osc.pd`), handle escaped spaces/semicolons inside
//! tokens, or implement multi-physical-line record joining beyond the `;` split.
//! A record that is positively malformed for a type we fully parse (an
//! `#X connect` without four integer fields) is a hard `ParseError` — we never
//! silently mis-parse a record we claim to support. Widening lowering and
//! nesting is gated by the parity oracle.

use crate::pdtree::boxindex::{takes_node, Reading};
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

/// What kind of node this is, so the lowering path can tell a fully-parsed
/// object (`#X obj <class>`, the only kind this slice lowers) from a node that
/// merely holds its ordinal for correct `#X connect` resolution. A placeholder
/// is a REAL node in the topology (it occupies an index) that pdlang does not
/// (yet) lower — never a silently skipped record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// An `#X obj …` object box. `name` is its class (possibly empty for a bare
    /// placeholder object), `args` its creation args. The lowerable kind.
    Object,
    /// A node-creating record this slice records for topology but does not
    /// lower: `#X msg`/`#X floatatom`/`#X symbolatom`/`#X text`/`#X restore`,
    /// or an unrecognised `#X <class>`. `name` is the raw record kind / class.
    Placeholder,
}

/// A parsed node. `index` is the 0-based declaration order among
/// node-creating records (the ordinal `#X connect` references). `kind`
/// distinguishes a lowerable object from a topology-only placeholder.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub index: usize,
    pub kind: NodeKind,
    /// For an `Object`: the object class, e.g. "osc~", "dac~" (empty for a bare
    /// placeholder object). For a `Placeholder`: the raw record kind / class,
    /// e.g. "msg", "floatatom", "text", or an unrecognised object class.
    pub name: String,
    /// Trailing creation args after the class (osc~'s freq, etc.). Captured for
    /// `Object` nodes; empty for `Placeholder` nodes (topology only).
    pub args: Vec<Arg>,
    /// The raw body tokens of an `#X msg` record (everything after
    /// `x y`, e.g. `["1", "2000"]`, `["\\$1"]`), read by `crate::control`.
    /// Also the raw arg tokens of a `dac~` object (hvcc's `int()`
    /// channel parse). Empty for every other record.
    pub body: Vec<String>,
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
/// (`lower::build_graph_module`) consumes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Patch {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Count of records tolerated-but-ignored because they are explicitly NOT
    /// nodes (`#X coords`, `#X array`, `#A` rows) — for the honest coverage
    /// line. A node-creating record is NEVER "ignored"; it always becomes a
    /// node (object or placeholder). A silent ignore is not acceptable.
    pub(crate) ignored_records: usize,
    /// Every `#X obj` creation-arg token that Rust's `f64` parse
    /// accepts but that is `inf` / `infinity` / `nan` TEXT (any case, signed):
    /// (node index, arg position, token). hvcc's pd2hv cannot convert such text
    /// to a float (`Cannot convert argument "None" into float.`), so
    /// [`check_nonfinite_args`] refuses it where hvcc expects a float.
    pub nonfinite_args: Vec<(usize, usize, String)>,
    /// For a patch with flattened `pd` sub-patches only (empty for a
    /// flat patch): per node index, (canvas depth — root 1, as hvcc's
    /// `PdGraph.get_depth` — and the node's position in FILE order). hvcc fires
    /// control receivers of one name deeper-first, then in instantiation order
    /// (`PdReceiveObject.to_hv` priority).
    pub nesting: std::collections::BTreeMap<usize, (u32, usize)>,
    /// Filled ONLY by the S5 signal sub-patch flattening (empty for every other
    /// patch): per flattened sub-canvas id `k` — its nodes have indices in `[k * SUB_BASE, (k + 1) *
    /// SUB_BASE)`, the root canvas is id 0 — `(parent canvas id, the sub-canvas's ordinal in its parent)`.
    /// hvcc keeps every sub-canvas as ONE graph object of its parent at that ordinal and orders each
    /// graph's signal objects separately (quotes 5d0d5ee1:harness/testdata/fm2-cycle66/hvcc_quotes.txt [O1]-[O6]); `lower` reads this tree.
    pub canvases: std::collections::BTreeMap<usize, (usize, usize)>,
    /// Filled with `canvases` by the S5 flattening: per kept signal `outlet~` node of a flattened sub-canvas, its
    /// outlet number on the sub-patch box (the box's `outlet` / `outlet~` boxes ranked by x, with Pd's tie rule in the
    /// pd modes, `canvas_resortoutlets` src/g_graph.c). Pd's DSP sort walks a box's outlets in that order
    /// (d_ugen.c `ugen_doit`); `lower::delay`'s DSP-order models read it.
    pub outlet_ranks: std::collections::BTreeMap<usize, usize>,
    /// Filled ONLY by the Compat::Hvcc sub-patch flattening, S5 or historical (empty
    /// for a flat patch): per CONTROL `outlet` of a flattened sub-canvas -- dropped from `nodes` by the splice, its index still
    /// `canvas base + ordinal` -- the nodes connected into it inside its canvas (connection order). hvcc keeps every
    /// such outlet as a `__outlet` object of its graph, a LEAF there whether the parent connects it or not (quotes
    /// fm6 [O8] [O9] [O10]); `lower::HvGraphs` models it for the run-time-queue snapshot~ order.
    pub hv_outlets: std::collections::BTreeMap<usize, Vec<usize>>,
    /// The canvas tree of EITHER flattening (Compat::Hvcc front end only; empty for a flat patch):
    /// `canvases`' entries for S5, and the same `(parent id, ordinal)` for a sub-patch the historical
    /// rule flattens -- e.g. one holding `snapshot~` but no `outlet~`. Read only by the snapshot~ order model;
    /// `canvases` keeps its S5-only meaning.
    pub hv_tree: std::collections::BTreeMap<usize, (usize, usize)>,
    /// Every `#X array` declaration of the patch, in file order, as
    /// hvcc's pd2hv reads it (`844c83ab:harness/testdata/tables-cycle50/hvcc_quotes.txt` [P1]-[P5]).
    /// Filled ONLY by the binary's front end (`pdtree::parse_patch_file` /
    /// `pdtree::load_patch_file`, which read the canvas tree); `parse_patch` and
    /// `pdtree::to_patch` leave it empty (an array is a record, not a node).
    pub arrays: Vec<ArrayDecl>,
    /// The build's `random` seeds -- the integers hvcc's generated C passes to
    /// `cRandom_init(&cRandom_<id>, <seed>)` for each user `random` box (quotes 844c83ab:harness/testdata/fire1-cycle63/hvcc_quotes.txt [R2] [R3]),
    /// one per box in FILE order (the internal `render-emit-*` option `--random-seed s1[,s2..]`, read by
    /// the harness from hvcc's own C, as `--noise-seed`). `None`: no seed is known
    /// and an unseeded `random` output is refused.
    pub random_seeds: Option<Vec<i64>>,
    /// The `-fcompat=hvcc|libpd|pdlang` switch (docs/DESIGN-compat.md), carried to the lowering as
    /// one value. `Pdlang` is the default.
    pub compat: CompatMode,
    /// `-fprecision=<double|single>` (docs/DESIGN-inexact.md section 5), carried to the lowering as
    /// `compat` is: the floating-point width of the maths the pd modes compute in double as Pd does.
    /// hvcc mode ignores it (it is single precision already).
    pub precision: Precision,
    /// The indices of the `sig~ 0` nodes a rewrite inserted in front of a signal inlet Pd holds as a scalar: a
    /// pd-mode `tabosc4~`'s frequency inlet (`lower::eval::tabsig::tabosc_scalar_inlets`), a control-fed `lop~`'s
    /// inlet 0 (`control::expand_lop_controls`; that one in every mode, read in the pd modes only) and the main inlet
    /// of a pd-mode control-fed `env~`, `s~` / `send~`, `throw~`, `delwrite~`, `vd~` or `delread4~`
    /// (`control::insert_binop_vars`);
    /// empty for every other patch. Pd's DSP-order model drops exactly these nodes (they are no Pd object), never a user's own
    /// `sig~ 0`. Every later rewrite clones the patch, so the list reaches the DSP-order walks.
    pub tabosc_scalar_sigs: Vec<usize>,
    /// Per switched canvas id (the root is 0), the index of the hidden `sig~` that
    /// `lower::switch::lower_switches` made of its `switch~` (libpd / pdlang mode); empty for every other patch.
    pub switched: std::collections::BTreeMap<usize, usize>,
    /// The canvas tree of a flattened patch (every flattening fills it; empty for a flat patch): per sub-canvas id
    /// `k` (its nodes have indices in `[k * SUB_BASE, (k + 1) * SUB_BASE)`, the root is 0), where it sits in its
    /// parent and whether it is an abstraction instance or a `[pd]` sub-patch. Pd's load-time `loadbang` walk
    /// (`canvas_loadbang`, src/g_canvas.c) tells the two apart; `control::hvinit` reads it in the pd modes only.
    pub pd_canvases: std::collections::BTreeMap<usize, PdCanvas>,
}

/// One sub-canvas of [`Patch::pd_canvases`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdCanvas {
    /// The parent canvas's id (the root is 0).
    pub parent: usize,
    /// The canvas's box ordinal in its parent (its place in the parent's list, which Pd walks in order).
    pub ordinal: usize,
    /// An abstraction instance (its own file), not a `[pd]` sub-patch.
    pub abstraction: bool,
}

/// Which reference a pd-vs-hvcc behaviour difference follows.
/// The public driver's and the internal render commands' `-fcompat=libpd|hvcc`. Not the parser's
/// `pdtree::Compat` (a separate, internal axis).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompatMode {
    /// hvcc's kernels and rules: the hvcc parity gate's reference (every hvcc gate passes
    /// `-fcompat=hvcc` explicitly).
    Hvcc,
    /// Vanilla Pd 0.56-5's kernels and rules, exactly.
    Libpd,
    /// libpd's kernels and rules, except the faster kernels listed in [`PDLANG_DEVIATIONS`] (each
    /// virtually indistinguishable from libpd, measured in docs/DESIGN-compat.md "pdlang-mode deviations").
    /// The default (no `-fcompat=`).
    #[default]
    Pdlang,
}

/// The `-fprecision=<double|single>` switch (docs/DESIGN-inexact.md section 5): where Pd computes in
/// double, `Double` keeps Pd's double (the default, the exact build) and `Single` computes in binary32
/// (Pd's formula with float constants, the float libm function, float arithmetic in Pd's order; an
/// inexact build in the pd modes, judged by tolerance). hvcc mode is binary32 throughout whatever it
/// says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Precision {
    #[default]
    Double,
    Single,
}

impl Precision {
    /// Parse the value of `-fprecision=<v>`: `double` or `single`; anything else is `None`.
    pub fn parse(v: &str) -> Option<Precision> {
        match v {
            "double" => Some(Precision::Double),
            "single" => Some(Precision::Single),
            _ => None,
        }
    }

    /// Whether a pd-mode (`mode.follows_pd()`) kernel computes in binary32 where Pd uses double:
    /// `Single` in libpd or pdlang mode; never in hvcc mode (its kernels are hvcc's).
    pub fn single_in(self, mode: CompatMode) -> bool {
        self == Precision::Single && mode.follows_pd()
    }
}

/// One pdlang-mode deviation from libpd, a faster kernel that stays virtually
/// indistinguishable from libpd. `name` is the deviation name used in docs/DESIGN-compat.md and in the
/// pdref gate's deviations file (`<row> <deviation-name> <reason>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Deviation {
    /// The deviation name (e.g. `osc-1word`).
    pub(crate) name: &'static str,
    /// The kernel it changes (e.g. `osc~`).
    pub(crate) kernel: &'static str,
}

/// The one table of pdlang-mode deviations from libpd. A deviation is added
/// here as one entry and queried with [`CompatMode::deviates`].
/// `osc-1word`: osc~ keeps a 1-word (32-bit) phase and hvcc's step `(int)(in * f2sc)` with Pd's
/// table and lerp (docs/DESIGN-compat.md "pdlang-mode deviations"), chosen per `osc~` at compile time:
/// the 1-word kernel only for a constant |f| >= max_sr/512 `osc~` with nothing in its left inlet (its
/// step has no bits below 2^-32 cycles there, so it is Pd's exactly at every sr up to
/// `--max-sample-rate`); every other `osc~` runs libpd mode's exact kernel, so it does not drift.
/// `sample-clock`: the run-time queue's and the
/// static schedule's times are i64 counts of 2^-24 samples, and each message is delivered at its own sample
/// (no 64-sample tick gate; env~ / threshold~ / snapshot~ outputs keep their tick timing).
/// pdlang mode rounds `*~` then `+~` as Pd does: Pd's split is faster than a fused `*~` -> `+~` on
/// Cortex-M4 (llvm-mca 3.0 vs 5.0 cycles).
/// `vd-float`: vd~ / delread4~'s interpolation in binary32 instead of Pd's double `1.-frac`
/// term (docs/DESIGN-compat.md).
/// `fft-float`: the block units `fft~` / `ifft~` / `rfft~` / `rifft~` transform in binary32 where Pd (and libpd mode) use double
/// (docs/DESIGN-compat.md).
/// `minmax-nm`: `max~` / `min~` / `clip~` keep Pd's compare-and-select with `nnan nsz` on the compares and selects, so
/// LLVM may pick the target's single min / max instruction (Cortex-M7 `vmaxnm` / `vminnm`); it differs from Pd only
/// where a NaN or a signed zero reaches one of them (docs/DESIGN-compat.md).
pub(crate) const PDLANG_DEVIATIONS: &[Deviation] = &[
    Deviation {
        name: "osc-1word",
        kernel: "osc~",
    },
    Deviation {
        name: "sample-clock",
        kernel: "control queue / static schedule",
    },
    Deviation {
        name: "vd-float",
        kernel: "vd~ / delread4~",
    },
    Deviation {
        name: "fft-float",
        kernel: "fft~ / ifft~ / rfft~ / rifft~",
    },
    Deviation {
        name: "minmax-nm",
        kernel: "max~ / min~ / clip~",
    },
];

impl CompatMode {
    /// Parse the value of `-fcompat=<v>`: `hvcc`, `libpd` or `pdlang`; anything else (the old `pd`
    /// and `owl` too) is `None`.
    pub fn parse(v: &str) -> Option<CompatMode> {
        match v {
            "libpd" => Some(CompatMode::Libpd),
            "pdlang" => Some(CompatMode::Pdlang),
            "hvcc" => Some(CompatMode::Hvcc),
            _ => None,
        }
    }

    /// Whether this mode follows hvcc's kernels and rules: hvcc mode only.
    pub fn follows_hvcc(self) -> bool {
        self == CompatMode::Hvcc
    }

    /// Whether this mode follows vanilla Pd's kernels and rules (libpd and
    /// pdlang). Where pdlang departs from libpd, the site asks [`CompatMode::deviates`] as well.
    pub fn follows_pd(self) -> bool {
        matches!(self, CompatMode::Libpd | CompatMode::Pdlang)
    }

    /// Whether the pdlang-mode deviation `name` is on in this mode: only in
    /// pdlang mode and only if [`PDLANG_DEVIATIONS`] lists it.
    pub fn deviates(self, name: &str) -> bool {
        self == CompatMode::Pdlang && PDLANG_DEVIATIONS.iter().any(|d| d.name == name)
    }
}

/// One `#X array NAME SIZE TYPE FLAG` record + its `#A` rows, as pd2hv reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArrayDecl {
    /// The `$`-resolved name atom, unescaped (`array1 @hv_table` from `array1\ @hv_table`).
    /// hvcc splits it on ' ': the first part is the table name, `@hv_table` second = extern.
    pub name: String,
    /// The SIZE atom's text (hvcc: `int(decimal.Decimal(text))`).
    pub size: String,
    /// The value atoms of every `#A` row hvcc keeps, appended in record order (hvcc ignores
    /// each row's start index and skips a row whose index or any value is not a number).
    pub values: Vec<String>,
    /// `file:line:col` of the `#X array` record (for diagnostics).
    pub at: String,
    /// pd2hv ran `finalize_array` on it — true iff its canvas is closed by a
    /// `#X restore` or a later `#X array` follows in the SAME canvas (PdParser `graph_from_canvas`
    /// keeps one `obj_array` per canvas and finalizes it only at those two records; a root-canvas
    /// array that is the last of its canvas is never finalized).
    pub finalized: bool,
}

impl Patch {
    /// Find a node by index.
    pub fn node(&self, index: usize) -> Option<&Node> {
        self.nodes.iter().find(|n| n.index == index)
    }
}

/// An object whose raw arg tokens are kept in `body`: a `loadbang`
/// (libs/pd/loadbang.pd passes its argument TEXT to `r __hv_init \$1`) and a control
/// `r` / `receive` of the name `__hv_init` (pd2hv's PdReceiveObject takes int() of the
/// argument string as the receiver's priority; quotes init J02, J06).
pub(crate) fn keeps_hv_init_raw(name: &str, first_arg: Option<&str>) -> bool {
    name == "loadbang" || (matches!(name, "r" | "receive") && first_arg == Some("__hv_init"))
}

/// `inf` / `infinity` / `nan` text (any case, optional sign) that `f64::from_str`
/// accepts: a token with no decimal digit that still parses as a number.
pub fn is_nonfinite_text(t: &str) -> bool {
    t.parse::<f64>().is_ok() && !t.bytes().any(|b| b.is_ascii_digit())
}

/// The arg positions of a class that hvcc reads as STRINGS (names, labels,
/// GUI send/receive fields), where `inf` / `nan` text is an ordinary symbol.
fn string_arg(class: &str, pos: usize) -> bool {
    match class {
        "print" | "s" | "send" | "r" | "receive" | "s~" | "send~" | "r~" | "receive~"
        | "throw~" | "catch~" | "table" | "array" | "tabread" | "tabwrite" | "tabread~"
        | "tabread4~" | "tabwrite~" | "tabosc4~" | "tabplay~" | "tabreceive~" | "tabsend~"
        | "declare" | "bng" | "tgl" | "toggle" | "nbx" | "hsl" | "vsl" | "hslider" | "vslider"
        | "hradio" | "vradio" | "hdl" | "vdl" | "cnv" | "knob" | "my_numbox" | "my_canvas"
        | "rdb" | "radiobut" | "radiobutton" | "symbol" | "list" | "route" | "sel" | "select"
        | "pack" | "unpack" | "makefilename" | "t" | "trigger" => true,
        "delwrite~" | "delread~" | "delread4~" | "vd~" => pos == 0,
        _ => false,
    }
}

/// Arg positions (quotes: 5d0d5ee1:harness/testdata/ctlbin-cycle81/hvcc_quotes81.txt)
/// hvcc never reads, so never converts: a control binop's args after the first (pd2hv
/// PdBinopObject reads only `obj_args[0]`, K03; `div` reads only `$1`, K07) and every
/// `atan2` arg (libs/pd/atan2.pd has no `$1`, K14). `min` / `max` are not listed.
fn unread_arg(class: &str, pos: usize) -> bool {
    match class {
        "atan2" => true,
        "+" | "-" | "*" | "/" | "div" | "mod" | "%" | "pow" | ">" | "<" | ">=" | "<=" | "=="
        | "!=" | "&" | "|" | "&&" | "||" | "<<" | ">>" => pos >= 1,
        _ => false,
    }
}

/// Refuse `inf` / `nan` creation-arg TEXT where hvcc expects a
/// float (hvcc fails at generation; numeric overflow such as `1e39` stays a
/// number and is accepted). hvcc mode only: in the pd modes such a text is a symbol argument, as Pd types it, and
/// each class reads it as Pd does.
pub fn check_nonfinite_args(patch: &Patch) -> Result<(), String> {
    if patch.compat.follows_pd() {
        return Ok(());
    }
    for (idx, pos, tok) in &patch.nonfinite_args {
        let class = patch.node(*idx).map(|n| n.name.as_str()).unwrap_or("");
        if string_arg(class, *pos) || unread_arg(class, *pos) {
            continue;
        }
        return Err(format!(
            "`{}` (node {}) creation argument {} is the text `{}`: hvcc cannot convert inf / \
             nan text into a float (refused at generation), so pdlang refuses it",
            class,
            idx,
            pos + 1,
            tok
        ));
    }
    Ok(())
}

/// A parse failure. Carries the 1-based record number and a reason — we fail
/// loudly rather than mis-parse a record type we claim to support.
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
/// Node indices follow hvcc's reading of the box-index rule
/// ([`crate::pdtree::boxindex::x_record`]): every node-creating record advances the
/// 0-based ordinal (`#X obj`/`#X msg`/`#X floatatom`/`#X symbolatom`/`#X text`/
/// `#X restore` and any `#X <selector>` hvcc does not read), while `#N canvas`,
/// `#X connect`, `#X coords`, `#X array`, `#X declare`, `#X f` and `#A` rows do not. Records are split
/// on `;`; tokens on ASCII spaces. Blank segments (trailing newline after the
/// last `;`) are skipped. The first record MUST be `#N canvas`.
/// hvcc's `RE_WIDTH = re.compile(r", f \d+$")` (`PdParser.py:63`, applied in
/// `split_line:129` to every record before tokenising): Pd's box-width suffix
/// (`#X obj 15 10 loadbang, f 13`, `#X msg 15 33 hello, f 9`) is dropped.
/// (test-width.pd). A record without the suffix is returned unchanged.
pub(crate) fn strip_width(seg: &str) -> &str {
    if let Some(pos) = seg.rfind(", f ") {
        let tail = &seg[pos + 4..];
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            return &seg[..pos];
        }
    }
    seg
}

/// Split a patch's text into records at every `;` that is NOT escaped
/// (`\;`). hvcc's `PdParser.get_pd_line` ends a record at a line ending in `;` but
/// not `\;`, so a message box `hi hello \; param 1;` is ONE record whose body
/// carries the `\;` token (`PdMessageObject` splits it into local / remote parts).
/// A text without `\;` splits exactly as `text.split(';')` did before.
pub(crate) fn split_records(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut start = 0;
    for (i, &c) in b.iter().enumerate() {
        if c == b';' && !(i > 0 && b[i - 1] == b'\\') {
            out.push(&text[start..i]);
            start = i + 1;
        }
    }
    out.push(&text[start..]);
    out
}

/// An atom box's name field as Pd 0.56-5 reads it from a file (`gatom_unescapit`, src/g_text.c:627-631 at f009fd8d):
/// one leading `-` is dropped, so `-x` is the name `x`. `None` (the field is kept as written) for a field without a
/// leading `-`, for `-` (no name, the token every reader takes as none) and for `--` (Pd's name `-`, which no reader
/// can tell from none). A field's `#` is not this function's: the pd modes' `$` resolution has already bashed each `#`
/// of a field without the `-` to `$` and realised it (`pdtree`'s `Expander`), and a field with the `-` keeps its `#`.
fn pd_atom_name(t: &str) -> Option<String> {
    match t.strip_prefix('-') {
        Some(rest) if !rest.is_empty() && rest != "-" => Some(rest.to_string()),
        _ => None,
    }
}

/// libpd / pdlang mode: the label, receive and send fields of each `floatatom` / `symbolatom` / `listbox` box
/// (`body[4..=6]`, the record's atoms after x / y) read through [`pd_atom_name`], as Pd's `canvas_atom` reads them,
/// so every later reader sees Pd's name. The pd modes' load calls it once on the loaded patch
/// (`pdtree::load_patch_file_include`); hvcc mode keeps the fields verbatim, as pd2hv reads them.
pub fn pd_atom_names(p: &mut Patch) {
    for n in p.nodes.iter_mut().filter(|n| {
        n.kind == NodeKind::Placeholder
            && matches!(n.name.as_str(), "floatatom" | "symbolatom" | "listbox")
    }) {
        for t in n.body.iter_mut().skip(4).take(3) {
            if let Some(s) = pd_atom_name(t) {
                *t = s;
            }
        }
    }
}

/// [`parse_patch`] pinned to hvcc mode, for the unit tests that check hvcc's output (the default is
/// pdlang, so an hvcc-parity test names hvcc explicitly).
pub fn parse_patch_hvcc(text: &str) -> Result<Patch, ParseError> {
    parse_patch(text).map(hvcc_mode)
}

/// `p` in hvcc mode, for the unit tests that load a patch file and check hvcc's output.
pub fn hvcc_mode(mut p: Patch) -> Patch {
    p.compat = CompatMode::Hvcc;
    p
}

pub fn parse_patch(text: &str) -> Result<Patch, ParseError> {
    if let Some(p) = parse_nested(text)? {
        return Ok(p);
    }
    parse_flat(text)
}

/// Base of the node indices given to the nodes of the k-th flattened sub-patch
/// (`SUB_BASE * k + local ordinal`), far above any root ordinal.
pub const SUB_BASE: usize = 1 << 20;

/// The deepest canvas nesting a patch may have: the root is depth 1, each sub-patch or abstraction instance one more
/// than the canvas holding its box. The flattening and the DSP-order walk recurse once per level, so the limit bounds
/// the stack they need (docs/DESIGN-parser.md "Depth limits"); a deeper canvas is refused at its `#N canvas` record.
pub const MAX_CANVAS_DEPTH: u32 = 2048;

/// The most canvases a patch may have (the root, every sub-patch and every abstraction instance): the k-th flattened
/// canvas's nodes are numbered from `SUB_BASE * k`, and a node number must fit 32 bits (the lowering's node ids).
pub const MAX_CANVASES: usize = (u32::MAX as usize) / SUB_BASE;

/// The refusal of a canvas at nesting `depth` that is the `count`-th canvas of its file (both from 1), when it is past
/// [`MAX_CANVAS_DEPTH`] or [`MAX_CANVASES`].
pub(crate) fn canvas_limit(depth: u32, count: usize) -> Option<String> {
    if depth > MAX_CANVAS_DEPTH {
        Some(format!(
            "this canvas is nested {} deep (sub-patches and abstraction instances), more than pdlang's limit of {} \
             (MAX_CANVAS_DEPTH)",
            depth, MAX_CANVAS_DEPTH
        ))
    } else if count > MAX_CANVASES {
        Some(format!(
            "this canvas is canvas {} of the patch (sub-patches and abstraction instances), more than pdlang's \
             limit of {} (MAX_CANVASES)",
            count, MAX_CANVASES
        ))
    } else {
        None
    }
}

/// The signal -> control classes. A multi-canvas file that contains one of
/// them as an object flattens a sub-canvas that holds signal objects too (its `inlet~` is spliced
/// by [`splice_child`]); every other file keeps the historical eligibility rule, so its parse
/// is unchanged.
pub fn is_sigctl_class(c: &str) -> bool {
    c == "snapshot~" || c == "threshold~"
}

/// Does any `#X obj` record of `segs` (raw record texts) name a [`is_sigctl_class`]?
pub(crate) fn file_has_sigctl<'a>(segs: impl Iterator<Item = &'a str>) -> bool {
    segs.into_iter().any(|r| {
        let t: Vec<&str> = r.split_whitespace().collect();
        t.first() == Some(&"#X")
            && t.get(1) == Some(&"obj")
            && t.get(4).map(|c| is_sigctl_class(c)).unwrap_or(false)
    })
}

/// Splice one flattened child canvas into its parent's edges. `edges`: the
/// parent's edges; `cp_edges`: the child's own (already flattened) edges; `r_node`: the parent's
/// restore node; `inlets` / `outlets`: the child's let objects in x order; `is_sig_inlet(i)`: is
/// let object `i` an `inlet~`; `is_sig_src(i)`: does node `i` have a SIGNAL outlet 0. Returns the
/// new parent edge list (the child's edges appended after the parent's, as before).
///
/// A plain `inlet` is the control flattening's rule, unchanged: an edge into the sub-patch's inlet k is
/// replaced in place by the edges out of its k-th let object; an inner edge INTO a plain `inlet`
/// object is kept as it is. An `inlet~` (hvcc HIrInlet [L1-L3]): its outlet 1 is a
/// CONTROL outlet. When the parent connects a signal into inlet k, outlet 0 is a signal outlet: a
/// signal edge goes to outlet 0's edges and a message (into inlet k from the parent, or into the
/// `inlet~` object itself from inside the child) to outlet 1's edges, in the child's connect order.
/// With NO incident signal, a plain reading of HIrInlet makes outlet 0 a control outlet too, but hvcc
/// was measured NOT to send the message there (probe p53e: only outlet 1's print fires; one case): a
/// message into such an `inlet~` whose outlet 0 is wired is NOT expanded; the edge goes into the
/// `inlet~` object, which is kept (returned in the second list) so the control layer refuses it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn splice_child(
    edges: &[Edge],
    cp_edges: &[Edge],
    r_node: usize,
    inlets: &[usize],
    outlets: &[usize],
    is_sig_inlet: &dyn Fn(usize) -> bool,
    is_sig_src: &dyn Fn(usize) -> bool,
) -> (Vec<Edge>, Vec<usize>) {
    let out_of = |j: usize| -> Vec<(usize, usize)> {
        edges
            .iter()
            .filter(|e| e.src_node == r_node && e.src_outlet == j)
            .map(|e| (e.dst_node, e.dst_inlet))
            .collect()
    };
    let expand_dst = |d: usize, di: usize| -> Vec<(usize, usize)> {
        match outlets.iter().position(|&o| o == d) {
            Some(j) => out_of(j),
            None => vec![(d, di)],
        }
    };
    // Per inlet~ let index k: does the parent connect a signal into inlet k?
    let has_sig = |k: usize| -> bool {
        edges
            .iter()
            .any(|e| e.dst_node == r_node && e.dst_inlet == k && is_sig_src(e.src_node))
    };
    // The child edges a message into the inlet~ `il` (let index k) follows: outlet 1's, in
    // connect order; `None` when outlet 0 is wired and no signal comes in (hvcc's behaviour there
    // is measured for one case only, p53e: not modelled).
    let ctl_edges = |il: usize, k: usize| -> Option<Vec<&Edge>> {
        let o0_wired = cp_edges
            .iter()
            .any(|c| c.src_node == il && c.src_outlet == 0);
        if !has_sig(k) && o0_wired {
            return None;
        }
        Some(
            cp_edges
                .iter()
                .filter(|c| c.src_node == il && c.src_outlet == 1)
                .collect(),
        )
    };
    let mut keep: Vec<usize> = Vec::new();
    let mut child_edges: Vec<Edge> = Vec::new();
    for e in cp_edges {
        if inlets.contains(&e.src_node) {
            continue;
        }
        if let Some(k) = inlets.iter().position(|&i| i == e.dst_node) {
            if is_sig_inlet(e.dst_node) {
                // A message into the inlet~ object itself (HIrInlet.get_ir_on_message).
                let follow = match ctl_edges(e.dst_node, k) {
                    Some(f) => f,
                    None => {
                        keep.push(e.dst_node);
                        child_edges.push(e.clone());
                        continue;
                    }
                };
                for ce in follow {
                    for (d, di) in expand_dst(ce.dst_node, ce.dst_inlet) {
                        child_edges.push(Edge {
                            src_node: e.src_node,
                            src_outlet: e.src_outlet,
                            dst_node: d,
                            dst_inlet: di,
                        });
                    }
                }
                continue;
            }
        }
        for (d, di) in expand_dst(e.dst_node, e.dst_inlet) {
            child_edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: d,
                dst_inlet: di,
            });
        }
    }
    let mut new_edges: Vec<Edge> = Vec::new();
    for e in edges {
        if e.src_node == r_node {
            continue; // replaced by the child's edges into its outlets
        }
        if e.dst_node == r_node {
            if let Some(&il) = inlets.get(e.dst_inlet) {
                let follow: Vec<&Edge> = if is_sig_inlet(il) {
                    if is_sig_src(e.src_node) {
                        cp_edges
                            .iter()
                            .filter(|c| c.src_node == il && c.src_outlet == 0)
                            .collect()
                    } else {
                        match ctl_edges(il, e.dst_inlet) {
                            Some(f) => f,
                            None => {
                                keep.push(il);
                                new_edges.push(Edge {
                                    src_node: e.src_node,
                                    src_outlet: e.src_outlet,
                                    dst_node: il,
                                    dst_inlet: 0,
                                });
                                continue;
                            }
                        }
                    }
                } else {
                    cp_edges.iter().filter(|c| c.src_node == il).collect()
                };
                for ce in follow {
                    for (d, di) in expand_dst(ce.dst_node, ce.dst_inlet) {
                        new_edges.push(Edge {
                            src_node: e.src_node,
                            src_outlet: e.src_outlet,
                            dst_node: d,
                            dst_inlet: di,
                        });
                    }
                }
            }
            continue;
        }
        new_edges.push(e.clone());
    }
    new_edges.extend(child_edges);
    keep.sort_unstable();
    keep.dedup();
    (new_edges, keep)
}

/// Is node `n` (of a patch being flattened) a SIGNAL source on outlet 0? A `~` object
/// other than the signal -> control classes (whose outlets are messages) and `inlet~` (resolved by
/// the parent, never a source here).
pub fn sig_src_node(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && n.name.ends_with('~')
        && !is_sigctl_class(&n.name)
        && n.name != "inlet~"
}

/// The internal class of a sub-patch `inlet~` the S5 flattening KEEPS as
/// an identity signal node (hvcc keeps the sub-patch as a `__graph` whose inlet buffer IS the parent
/// source's, quotes sigsub [V1] [V12]). A Pd token has no space, so no `#X obj` can spell it.
pub const SIG_LET_IN: &str = "@let inlet~";
/// The kept sub-patch `outlet~` (its buffer IS the inner source's, [V12]).
pub const SIG_LET_OUT: &str = "@let outlet~";
/// The `outlet~` of a sub-patch that holds NO signal object: hvcc leaves such a sub-graph
/// out of the parent's signal order ([V14] `HeavyGraph.does_process_signal`), so its outlet buffers
/// stay hvcc's ZERO buffer. Kept as its own class so the lowering refuses any use of it (never
/// lowered as silence). hvcc mode only: Pd runs such a sub-patch, so the pd modes keep a [`SIG_LET_OUT`].
pub const SIG_LET_ZERO: &str = "@let outlet~ zero";

/// One of the S5 kept signal lets.
pub fn is_sig_let(name: &str) -> bool {
    name == SIG_LET_IN || name == SIG_LET_OUT || name == SIG_LET_ZERO
}

/// The internal inlet index an edge INTO a kept `inlet~` from inside its own canvas
/// is moved to (the parent's edges use inlet 0), so the lowering can refuse it by position.
pub const SIG_LET_INNER_INLET: usize = 1;

/// The S5 flattening: splice one flattened child canvas that holds signal lets into its
/// parent's edges. `inlets` / `outlets`: the child's let objects, `inlet` + `inlet~` x-ranked in ONE
/// sequence and `outlet` + `outlet~` in another (pd2hv `PdGraph.add_object`, [P5]); `is_sig(i)`: is
/// let object `i` an `inlet~` / `outlet~`. Returns (the new parent edge list, the let objects to drop).
///
/// * A plain `inlet` / `outlet` is the control flattening's rule (as [`splice_child`] without `inlet~`): an edge
///   into the box's inlet k is replaced IN PLACE by the edges out of the k-th let; the child's edges
///   into a plain `outlet` j are replaced by the parent's edges out of the box's outlet j (appended
///   with the child's edges); an inner edge into a plain `inlet` object is kept as it is.
/// * A signal let is KEPT (the caller renames it [`SIG_LET_IN`] / [`SIG_LET_OUT`]): every parent edge
///   into the box's inlet k / out of its outlet j is rewired IN PLACE to the let node (inlet 0 /
///   outlet 0), and the child's own edges from / into it stay. So the let's fan-in is ONE inlet list —
///   the parent's connections into the `__graph` inlet, folded in the parent, and the child's
///   connections into the `__outlet`, folded in the child, as hvcc's `cascade_expansion` does [V10] —
///   and the let passes its value through [V12]. An edge into an `inlet~` object from inside its own
///   canvas moves to [`SIG_LET_INNER_INLET`] (refused by the lowering in hvcc mode; the pd modes read it as
///   Pd does, [`pd_sig_let_messages`]).
/// * An `inlet~` with NO parent connection: hvcc removes its inner connections
///   (`_remove_unused_inlet_connections`, [V7]); it is dropped with them. With `pd` (libpd / pdlang
///   mode) one that a box inside its own canvas feeds is kept: Pd's `inlet~` then carries the float
///   that box sets (`inlet_float` stores `iu_floatsignalvalue`, src/m_obj.c; [`pd_sig_let_messages`]).
pub(crate) fn splice_child_s5(
    edges: &[Edge],
    cp_edges: &[Edge],
    r_node: usize,
    inlets: &[usize],
    outlets: &[usize],
    is_sig: &dyn Fn(usize) -> bool,
    pd: bool,
) -> (Vec<Edge>, Vec<usize>) {
    let out_of = |j: usize| -> Vec<(usize, usize)> {
        edges
            .iter()
            .filter(|e| e.src_node == r_node && e.src_outlet == j)
            .map(|e| (e.dst_node, e.dst_inlet))
            .collect()
    };
    // A child edge into a PLAIN outlet j becomes the parent's edges out of outlet j.
    let expand_dst = |d: usize, di: usize| -> Vec<(usize, usize)> {
        match outlets.iter().position(|&o| o == d) {
            Some(j) if !is_sig(d) => out_of(j),
            _ => vec![(d, di)],
        }
    };
    let fed = |k: usize| {
        edges
            .iter()
            .any(|e| e.dst_node == r_node && e.dst_inlet == k)
    };
    // Signal inlets the parent does not feed: dropped with their inner connections ([V7]).
    let dead: Vec<usize> = inlets
        .iter()
        .enumerate()
        .filter(|(k, &il)| {
            is_sig(il) && !fed(*k) && !(pd && cp_edges.iter().any(|e| e.dst_node == il))
        })
        .map(|(_, &il)| il)
        .collect();
    let mut child_edges: Vec<Edge> = Vec::new();
    for e in cp_edges {
        let src_plain_inlet = inlets.contains(&e.src_node) && !is_sig(e.src_node);
        if src_plain_inlet || dead.contains(&e.src_node) {
            continue;
        }
        if is_sig(e.dst_node) && inlets.contains(&e.dst_node) {
            if !dead.contains(&e.dst_node) {
                child_edges.push(Edge {
                    dst_inlet: SIG_LET_INNER_INLET,
                    ..e.clone()
                });
            }
            continue;
        }
        for (d, di) in expand_dst(e.dst_node, e.dst_inlet) {
            child_edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: d,
                dst_inlet: di,
            });
        }
    }
    let mut new_edges: Vec<Edge> = Vec::new();
    for e in edges {
        if e.src_node == r_node {
            if let Some(&ol) = outlets.get(e.src_outlet) {
                if is_sig(ol) {
                    new_edges.push(Edge {
                        src_node: ol,
                        src_outlet: 0,
                        dst_node: e.dst_node,
                        dst_inlet: e.dst_inlet,
                    });
                }
            }
            continue; // a plain outlet's edges come from the child's edges into it
        }
        if e.dst_node == r_node {
            if let Some(&il) = inlets.get(e.dst_inlet) {
                if is_sig(il) {
                    new_edges.push(Edge {
                        src_node: e.src_node,
                        src_outlet: e.src_outlet,
                        dst_node: il,
                        dst_inlet: 0,
                    });
                } else {
                    for ce in cp_edges.iter().filter(|c| c.src_node == il) {
                        for (d, di) in expand_dst(ce.dst_node, ce.dst_inlet) {
                            new_edges.push(Edge {
                                src_node: e.src_node,
                                src_outlet: e.src_outlet,
                                dst_node: d,
                                dst_inlet: di,
                            });
                        }
                    }
                }
            }
            continue;
        }
        new_edges.push(e.clone());
    }
    new_edges.extend(child_edges);
    let drop: Vec<usize> = inlets
        .iter()
        .chain(outlets.iter())
        .filter(|&&i| !is_sig(i) || dead.contains(&i))
        .copied()
        .collect();
    (new_edges, drop)
}

/// What a control source can send into a signal inlet ([`pd_sig_let_messages`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LetMsgKind {
    /// Only floats: Pd's `inlet_float` stores each in the inlet's scalar (`iu_floatsignalvalue`).
    Float,
    /// Never a float (a bang, a symbol, a list of two or more atoms, any other selector): Pd's `inlet_fwd`
    /// hands each to the `inlet~` object, whose right outlet sends it on unchanged (`vinlet_fwd`, src/g_io.c).
    NoFloat,
    /// Either, or not known at compile time.
    Any,
}

/// Does `n`'s outlet `o` carry a signal (into a kept `inlet~`)? A kept let's outlet 0 does, its outlet 1 (an
/// `inlet~`'s message outlet) does not; any other `~` object except the signal -> control classes does.
fn let_sig_src(n: &Node, o: usize) -> bool {
    if is_sig_let(&n.name) || n.name == "inlet~" {
        return o == 0;
    }
    n.kind == NodeKind::Object
        && n.name.ends_with('~')
        && !is_sigctl_class(&n.name)
        && n.name != "env~"
}

/// The [`LetMsgKind`] of a message box's body: each `,` part before any `;` is one message; a `$` or a `;`
/// makes it [`LetMsgKind::Any`]. A number is an atom `compat` reads as one ([`crate::pdlex::atom_float`]): in the pd
/// modes `inf` and `+5` are symbols.
pub(crate) fn msg_box_let_kind(compat: CompatMode, body: &[String]) -> LetMsgKind {
    if body.iter().any(|t| t.contains("\\;") || t.contains('$')) {
        return LetMsgKind::Any;
    }
    let s = body.join(" ");
    let parts: Vec<Vec<&str>> = s
        .split("\\,")
        .map(|p| p.split_whitespace().collect::<Vec<&str>>())
        .filter(|p| !p.is_empty())
        .collect();
    let number = |t: &str| {
        t.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+' || c == '.')
            && crate::pdlex::atom_float(compat, t).is_some()
    };
    let kind = |p: &[&str]| match p {
        [t] if number(t) => LetMsgKind::Float,
        [t, ..] if number(t) => LetMsgKind::NoFloat,
        ["float" | "list", ..] => LetMsgKind::Any,
        _ => LetMsgKind::NoFloat,
    };
    // An empty box sends a bang.
    let mut kinds = parts.iter().map(|p| kind(p));
    let first = kinds.next().unwrap_or(LetMsgKind::NoFloat);
    if kinds.all(|k| k == first) {
        first
    } else {
        LetMsgKind::Any
    }
}

/// The [`LetMsgKind`] of what `n` sends out of outlet `o`.
pub(crate) fn let_msg_kind(compat: CompatMode, n: &Node, o: usize) -> LetMsgKind {
    if is_sig_let(&n.name) || n.name == "inlet~" {
        // An `inlet~`'s message outlet: `vinlet_fwd` never sends a float (a float into the inlet sets its scalar).
        return if o == 1 {
            LetMsgKind::NoFloat
        } else {
            LetMsgKind::Any
        };
    }
    let bang_arg = |a: &Arg| matches!(a, Arg::Sym(s) if s == "b" || s == "bang");
    match (n.kind, n.name.as_str()) {
        (NodeKind::Object, "loadbang" | "bng" | "bang" | "b") => LetMsgKind::NoFloat,
        (NodeKind::Object, "t" | "trigger")
            if !n.args.is_empty() && n.args.iter().all(bang_arg) =>
        {
            LetMsgKind::NoFloat
        }
        (NodeKind::Placeholder, "msg") => msg_box_let_kind(compat, &n.body),
        _ => LetMsgKind::Any,
    }
}

/// libpd / pdlang mode: the messages into a kept sub-patch `inlet~` ([`SIG_LET_IN`]), from the parent (inlet 0) or
/// from a box inside its own canvas ([`SIG_LET_INNER_INLET`]; the `inlet~` object's own inlet forwards to the
/// canvas inlet, src/g_io.c `vinlet_newsig`), rewritten as Pd delivers them (src/m_obj.c `inlet_float`,
/// `inlet_fwd`; src/d_ugen.c fills an unconnected signal inlet from its scalar each block):
/// * a float sets the constant the inlet carries while no signal is connected to it: with no signal connection
///   the let becomes a `sig~ 0` (its scalar starts at 0) and every float edge goes into it, the last value wins;
///   with a signal connection the float is dropped (Pd stores a scalar nothing reads);
/// * any other message comes out of the `inlet~`'s right outlet unchanged: the edge into the let is replaced, in
///   place, by edges from its source to every receiver of that outlet (file order), and the outlet's edges go.
///
/// A source that may send both ([`LetMsgKind::Any`]) into a let whose right outlet is connected keeps its edges:
/// the control layer refuses it by name. Lets are visited in index order, so an outer let's forwarded messages
/// reach an inner let already rewired.
pub fn pd_sig_let_messages(p: &mut Patch) {
    let mut lets: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| n.name == SIG_LET_IN)
        .map(|n| n.index)
        .collect();
    lets.sort_unstable();
    for l in lets {
        let src_of = |p: &Patch, e: &Edge| p.nodes.iter().find(|n| n.index == e.src_node).cloned();
        let mut sig = false;
        let mut ctl: Vec<(usize, LetMsgKind)> = Vec::new();
        for (i, e) in p.edges.iter().enumerate() {
            if e.dst_node != l {
                continue;
            }
            let Some(s) = src_of(p, e) else { continue };
            if let_sig_src(&s, e.src_outlet) {
                sig |= e.dst_inlet == 0;
            } else if e.dst_inlet == 0 || e.dst_inlet == SIG_LET_INNER_INLET {
                ctl.push((i, let_msg_kind(p.compat, &s, e.src_outlet)));
            }
        }
        let fwd: Vec<(usize, usize)> = p
            .edges
            .iter()
            .filter(|e| e.src_node == l && e.src_outlet == 1)
            .map(|e| (e.dst_node, e.dst_inlet))
            .collect();
        if !fwd.is_empty() && ctl.iter().any(|c| c.1 == LetMsgKind::Any) {
            continue;
        }
        let mut edges = Vec::with_capacity(p.edges.len());
        for (i, e) in p.edges.iter().enumerate() {
            if e.src_node == l && e.src_outlet == 1 {
                continue;
            }
            match ctl.iter().find(|c| c.0 == i).map(|c| c.1) {
                None => edges.push(e.clone()),
                Some(LetMsgKind::NoFloat) => edges.extend(fwd.iter().map(|&(d, di)| Edge {
                    src_node: e.src_node,
                    src_outlet: e.src_outlet,
                    dst_node: d,
                    dst_inlet: di,
                })),
                Some(_) if !sig => edges.push(Edge {
                    dst_inlet: 0,
                    ..e.clone()
                }),
                Some(_) => {}
            }
        }
        p.edges = edges;
        if !sig && !ctl.is_empty() {
            if let Some(n) = p.nodes.iter_mut().find(|n| n.index == l) {
                n.name = "sig~".to_string();
                n.args = vec![Arg::Num(0.0)];
            }
        }
    }
}

/// One canvas while walking a nested patch.
struct Frame {
    /// Its raw records (the opening `#N canvas` first).
    recs: Vec<String>,
    /// Per local node ordinal: (x position, global file-order serial).
    meta: Vec<(i64, usize)>,
    /// Children, in the order of their `#X restore` in this canvas.
    kids: Vec<usize>,
    depth: u32,
    flattenable: bool,
    /// A `pd @hv_obj <type>` sub-patch: pd2hv returns a Heavy object
    /// of `<type>` and ignores its contents (`PdParser.py:302-320`), so this
    /// canvas is neither flattened nor checked.
    opaque: bool,
}

/// The `pd @hv_obj <type>` sub-patches pdlang collapses to one node
/// (named `@hv_obj <type>`, a class no `#X obj` record can spell because a Pd
/// token has no space): hvcc's `HLangUnop` control `log2` / `log10` (test-log2,
/// test-log10). Any other `@hv_obj` keeps the historical flat parse here; the
/// loader refuses a box of any other type as an hvcc IR object
/// (`pdtree::hv_ir_box`).
pub(crate) const HV_OBJ_COLLAPSED: &[&str] = &["log2", "log10"];

/// Flatten `pd <name>` sub-patches (`#N canvas` ... `#X restore x y pd
/// <name>`) into one graph the way hvcc's message dispatch sees them: an edge
/// into the sub-patch's inlet k is replaced IN PLACE by the edges out of its k-th
/// `inlet` object (inlets / outlets ordered by x position, `PdGraph` "set correct
/// let index by sorting on x position"; hv2ir `HeavyGraph.get_ir_on_message`
/// expands a graph inlet in place), and likewise for `outlet`. Only CONTROL
/// sub-patches are flattened (no `~` object, no array / graph-on-parent record,
/// a plain `pd` restore); `Ok(None)` for a flat patch or any other nesting, which
/// keeps the historical flat parse (byte-identical for every existing patch).
fn parse_nested(text: &str) -> Result<Option<Patch>, ParseError> {
    let recs: Vec<&str> = split_records(text);
    let canvases = recs
        .iter()
        .filter(|r| r.trim().starts_with("#N canvas"))
        .count();
    if canvases < 2 {
        return Ok(None);
    }
    // A file with a signal -> control class flattens signal sub-canvases too.
    let sigctl = file_has_sigctl(recs.iter().map(|r| strip_width(r.trim())));
    let mut frames: Vec<Frame> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut serial = 0usize;
    for (ri, raw) in recs.into_iter().enumerate() {
        let seg = strip_width(raw.trim());
        if seg.is_empty() {
            continue;
        }
        let toks: Vec<&str> = seg.split_whitespace().collect();
        if toks.first() == Some(&"#N") && toks.get(1) == Some(&"canvas") {
            let depth = stack.len() as u32 + 1;
            if let Some(reason) = canvas_limit(depth, frames.len() + 1) {
                return Err(ParseError {
                    record: ri + 1,
                    reason,
                });
            }
            frames.push(Frame {
                recs: vec![seg.to_string()],
                meta: Vec::new(),
                kids: Vec::new(),
                depth,
                flattenable: true,
                opaque: false,
            });
            stack.push(frames.len() - 1);
            continue;
        }
        let cur = match stack.last() {
            Some(c) => *c,
            None => return Ok(None),
        };
        if toks.first() == Some(&"#X") && toks.get(1) == Some(&"restore") {
            if stack.len() < 2 {
                return Ok(None);
            }
            let child = stack.pop().expect("child frame");
            let parent = *stack.last().expect("parent frame");
            if toks.get(4) != Some(&"pd") {
                return Ok(None);
            }
            if toks.get(5) == Some(&"@hv_obj") {
                let known = toks
                    .get(6)
                    .map(|t| HV_OBJ_COLLAPSED.contains(t))
                    .unwrap_or(false);
                if !known || toks.len() != 7 || !frames[child].kids.is_empty() {
                    return Ok(None);
                }
                frames[child].opaque = true;
            } else {
                frames[parent].kids.push(child);
            }
        }
        let f = &mut frames[cur];
        if toks.first() == Some(&"#X") {
            match toks.get(1).copied() {
                Some("coords") | Some("array") => {
                    if f.depth > 1 {
                        f.flattenable = false;
                    }
                }
                Some(sel) if !takes_node(sel, Reading::Hvcc) => {}
                _ => {
                    if toks.get(1) == Some(&"obj")
                        && toks
                            .get(4)
                            .map(|c| c.ends_with('~') && !(sigctl && *c != "outlet~"))
                            .unwrap_or(false)
                    {
                        f.flattenable = false;
                    }
                    let x = toks.get(2).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
                    f.meta.push((x, serial));
                    serial += 1;
                }
            }
        } else if toks.first() == Some(&"#A") && f.depth > 1 {
            f.flattenable = false;
        }
        // The restore record belongs to the PARENT canvas (its node).
        let owner = if toks.get(1) == Some(&"restore") {
            *stack.last().expect("parent frame")
        } else {
            cur
        };
        if owner != cur {
            // undo: the restore node's ordinal + serial belong to the parent.
            let m = frames[cur].meta.pop().expect("restore meta");
            frames[owner].meta.push(m);
        }
        frames[owner].recs.push(seg.to_string());
    }
    if stack.len() != 1 || frames.iter().any(|f| !f.opaque && !f.flattenable) {
        return Ok(None);
    }
    let mut next_base = 0usize;
    let flat = flatten_frame(&frames, 0, 0, &mut next_base)?;
    Ok(Some(flat))
}

/// Parse one canvas (its records as a standalone patch), recursively flatten its
/// children, and return it with global node indices (`base` + local ordinal).
fn flatten_frame(
    frames: &[Frame],
    fi: usize,
    base: usize,
    next_base: &mut usize,
) -> Result<Patch, ParseError> {
    let f = &frames[fi];
    let text = f.recs.join(";\n") + ";\n";
    let local = parse_flat_opts(&text, true)?;
    let g = |i: usize| base + i;
    let mut out = Patch {
        ignored_records: local.ignored_records,
        ..Patch::default()
    };
    for n in &local.nodes {
        let mut m = n.clone();
        m.index = g(n.index);
        out.nodes.push(m);
        if let Some((_, s)) = f.meta.get(n.index) {
            out.nesting.insert(g(n.index), (f.depth, *s));
        }
    }
    for (i, p, t) in &local.nonfinite_args {
        out.nonfinite_args.push((g(*i), *p, t.clone()));
    }
    let mut edges: Vec<Edge> = local
        .edges
        .iter()
        .map(|e| Edge {
            src_node: g(e.src_node),
            src_outlet: e.src_outlet,
            dst_node: g(e.dst_node),
            dst_inlet: e.dst_inlet,
        })
        .collect();
    // The restore nodes of this canvas, in order = its children, in order.
    let restores: Vec<usize> = local
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Placeholder && n.name == "restore")
        .map(|n| g(n.index))
        .collect();
    for (r_node, &child) in restores.iter().zip(f.kids.iter()) {
        *next_base += 1;
        let cbase = SUB_BASE * *next_base;
        let cp = flatten_frame(frames, child, cbase, next_base)?;
        // The canvas tree as pdtree's flattening records it (a file with no abstraction: every child a sub-patch).
        out.pd_canvases.insert(
            cbase / SUB_BASE,
            PdCanvas {
                parent: base / SUB_BASE,
                ordinal: *r_node - base,
                abstraction: false,
            },
        );
        out.pd_canvases
            .extend(cp.pd_canvases.iter().map(|(k, v)| (*k, *v)));
        // inlet / outlet objects of the child's own canvas, sorted by x (stable).
        // inlet / inlet~ share ONE x-ordered let sequence (PdGraph.add_object [L2]).
        let lets = |names: &[&str]| -> Vec<usize> {
            let mut v: Vec<(i64, usize)> = cp
                .nodes
                .iter()
                .filter(|n| {
                    n.kind == NodeKind::Object
                        && names.contains(&n.name.as_str())
                        && n.index >= cbase
                        && n.index < cbase + SUB_BASE
                })
                .map(|n| (frames[child].meta[n.index - cbase].0, n.index))
                .collect();
            v.sort_by_key(|p| p.0);
            v.into_iter().map(|p| p.1).collect()
        };
        let inlets = lets(&["inlet", "inlet~"]);
        let outlets = lets(&["outlet"]);
        let sig_inlet = |i: usize| cp.nodes.iter().any(|n| n.index == i && n.name == "inlet~");
        let sig_src = |i: usize| {
            out.nodes
                .iter()
                .chain(cp.nodes.iter())
                .any(|n| n.index == i && sig_src_node(n))
        };
        let (spliced, keep) = splice_child(
            &edges, &cp.edges, *r_node, &inlets, &outlets, &sig_inlet, &sig_src,
        );
        edges = spliced;
        let drop: Vec<usize> = inlets
            .iter()
            .chain(outlets.iter())
            .filter(|i| !keep.contains(i))
            .copied()
            .collect();
        out.nodes
            .extend(cp.nodes.into_iter().filter(|n| !drop.contains(&n.index)));
        out.nesting.extend(cp.nesting);
        out.nonfinite_args.extend(cp.nonfinite_args);
        out.ignored_records += cp.ignored_records;
    }
    out.edges = edges;
    Ok(out)
}

fn parse_flat(text: &str) -> Result<Patch, ParseError> {
    parse_flat_opts(text, false)
}

/// `nested`: the canvas records of a flattened patch (a `#X restore x y
/// pd @hv_obj <type>` record of [`HV_OBJ_COLLAPSED`] becomes the OBJECT node
/// `@hv_obj <type>`; in a flat parse it stays a `restore` placeholder).
fn parse_flat_opts(text: &str, nested: bool) -> Result<Patch, ParseError> {
    let mut patch = Patch::default();
    let mut node_index: usize = 0;
    let mut saw_canvas = false;

    // Records are ';'-terminated. Split on every unescaped ';' (an
    // escaped `\;` inside a message box stays in its record, as hvcc's
    // `get_pd_line`), trim each segment; a segment that is empty after trimming
    // (e.g. the tail after the final ';') is not a record.
    for (seg_no, raw) in split_records(text).into_iter().enumerate() {
        let seg = strip_width(raw.trim());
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
                // Only `#N canvas` is valid to OPEN the patch; a `.pd` begins
                // with it. A `#N canvas` is NOT a node (it does not advance the
                // ordinal); a nested one opens a sub-patch whose node is the
                // matching `#X restore`.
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
                let selector = match toks.get(1).copied() {
                    Some(s) => s,
                    None => {
                        return Err(ParseError {
                            record,
                            reason: "`#X` record with no selector".to_string(),
                        });
                    }
                };
                match selector {
                    "obj" => {
                        // #X obj <x> <y> [<class> args…]
                        // toks: [#X, obj, x, y, [class, args…]]
                        // An #X obj needs at least x/y; the class is OPTIONAL in
                        // Pd (a bare `#X obj x y;` is an empty placeholder object
                        // that still occupies a node index).
                        if toks.len() < 4 {
                            return Err(ParseError {
                                record,
                                reason: "`#X obj` missing x/y".to_string(),
                            });
                        }
                        let name = toks.get(4).copied().unwrap_or("").to_string();
                        if toks.len() > 5 {
                            for (pos, t) in toks[5..].iter().enumerate() {
                                if is_nonfinite_text(t) {
                                    patch
                                        .nonfinite_args
                                        .push((node_index, pos, (*t).to_string()));
                                }
                            }
                        }
                        // This parser reads the file as hvcc does (`Reading::Hvcc`): an argument is a number where
                        // Python's `float()` takes it, `inf` / `nan` / `+5` included. The tree types them per mode.
                        let args = if toks.len() > 5 {
                            toks[5..]
                                .iter()
                                .map(|t| match crate::pdlex::atom_float(CompatMode::Hvcc, t) {
                                    Some(n) => Arg::Num(n),
                                    None => Arg::Sym((*t).to_string()),
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        // A `dac~` keeps its raw arg tokens, because
                        // hvcc parses them with Python's `int()` (PdAudioIoObject.py:50),
                        // which refuses `2.0` / `1e0` that `f64` parsing would accept.
                        // `print` keeps its raw label token (hvcc's label is
                        // the arg TEXT: `print 1.50` prints `1.50:`).
                        // `adc~` keeps its raw channel tokens like `dac~`
                        // (the same PdAudioIoObject int() parse, quotes 5d0d5ee1:harness/testdata/adc-cycle61/hvcc_quotes.txt [P2]).
                        // `loadbang` and `r` / `receive __hv_init` keep
                        // their raw arg tokens too: hvcc's receiver priority is int() of the
                        // argument TEXT (quotes init J02, J06).
                        let body = if (name == "dac~"
                            || name == "adc~"
                            || name == "print"
                            || keeps_hv_init_raw(&name, toks.get(5).copied()))
                            && toks.len() > 5
                        {
                            toks[5..].iter().map(|t| (*t).to_string()).collect()
                        } else {
                            Vec::new()
                        };
                        patch.nodes.push(Node {
                            index: node_index,
                            kind: NodeKind::Object,
                            name,
                            args,
                            body,
                        });
                        node_index += 1;
                    }
                    "connect" => {
                        // #X connect <src-node> <src-outlet> <dst-node> <dst-inlet>
                        // An edge, NOT a node — does not advance the ordinal.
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
                    other if !takes_node(other, Reading::Hvcc) => {
                        // `#X coords` / `#X array` / `#X declare` / `#X f` — NOT nodes
                        // (`connect` is handled above). Tolerated-but-ignored,
                        // documented and counted. Does not advance the ordinal.
                        patch.ignored_records += 1;
                    }
                    "restore"
                        if nested
                            && toks.len() == 7
                            && toks[4] == "pd"
                            && toks[5] == "@hv_obj"
                            && HV_OBJ_COLLAPSED.contains(&toks[6]) =>
                    {
                        patch.nodes.push(Node {
                            index: node_index,
                            kind: NodeKind::Object,
                            name: format!("@hv_obj {}", toks[6]),
                            args: Vec::new(),
                            body: Vec::new(),
                        });
                        node_index += 1;
                    }
                    other => {
                        // Every OTHER `#X <class>` record is NODE-CREATING and
                        // advances the ordinal (hvcc's reading of the box-index rule,
                        // `pdtree::boxindex`): the box records `msg`/`floatatom`/
                        // `symbolatom`/`text`/`restore`, AND any record hvcc does not
                        // read (`listbox`, `scalar`, ...). We do not lower
                        // any of these yet, so they are kept as TRACKED
                        // PLACEHOLDER nodes (raw kind, empty args) — never
                        // silently skipped. This is what makes a later
                        // `#X connect` resolve to the correct endpoints in a
                        // mixed-node patch.
                        patch.nodes.push(Node {
                            index: node_index,
                            kind: NodeKind::Placeholder,
                            name: other.to_string(),
                            args: Vec::new(),
                            // A GUI atom's atoms too (its send / receive names), a list box's included.
                            body: if matches!(other, "msg" | "floatatom" | "symbolatom" | "listbox")
                            {
                                toks.iter().skip(4).map(|t| (*t).to_string()).collect()
                            } else {
                                Vec::new()
                            },
                        });
                        node_index += 1;
                    }
                }
            }
            "#A" => {
                // Array data rows — NOT a node, tolerated and counted.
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
        let kind = match n.kind {
            NodeKind::Object => "obj",
            NodeKind::Placeholder => "placeholder",
        };
        s.push_str(&format!(
            "  [{}] <{}> {} {}\n",
            n.index,
            kind,
            if n.name.is_empty() {
                "(empty)"
            } else {
                &n.name
            },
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

    /// Three modes; pdlang follows Pd like libpd, with an empty deviation table.
    #[test]
    fn compat_modes_and_deviation_table() {
        assert_eq!(CompatMode::parse("hvcc"), Some(CompatMode::Hvcc));
        assert_eq!(CompatMode::parse("libpd"), Some(CompatMode::Libpd));
        assert_eq!(CompatMode::parse("pdlang"), Some(CompatMode::Pdlang));
        assert_eq!(CompatMode::parse("pd"), None);
        assert_eq!(CompatMode::parse("pdlib"), None); // rename: keep (the old name, no alias)
        assert_eq!(CompatMode::default(), CompatMode::Pdlang);
        assert!(!CompatMode::Hvcc.follows_pd());
        assert!(CompatMode::Libpd.follows_pd());
        assert!(CompatMode::Pdlang.follows_pd());
        // The deviations, each on only in pdlang mode.
        assert_eq!(
            PDLANG_DEVIATIONS,
            &[
                Deviation {
                    name: "osc-1word",
                    kernel: "osc~"
                },
                Deviation {
                    name: "sample-clock",
                    kernel: "control queue / static schedule"
                },
                Deviation {
                    name: "vd-float",
                    kernel: "vd~ / delread4~"
                },
                Deviation {
                    name: "fft-float",
                    kernel: "fft~ / ifft~ / rfft~ / rifft~"
                },
                Deviation {
                    name: "minmax-nm",
                    kernel: "max~ / min~ / clip~"
                }
            ]
        );
        // minmax-nm, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("minmax-nm"));
        assert!(!CompatMode::Libpd.deviates("minmax-nm"));
        assert!(!CompatMode::Hvcc.deviates("minmax-nm"));
        // fft-float, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("fft-float"));
        assert!(!CompatMode::Libpd.deviates("fft-float"));
        assert!(!CompatMode::Hvcc.deviates("fft-float"));
        // vd-float, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("vd-float"));
        assert!(!CompatMode::Libpd.deviates("vd-float"));
        assert!(!CompatMode::Hvcc.deviates("vd-float"));
        // fma-fuse is no deviation: no mode deviates by it.
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!m.deviates("fma-fuse"));
        }
        assert!(CompatMode::Pdlang.deviates("sample-clock"));
        assert!(!CompatMode::Libpd.deviates("sample-clock"));
        assert!(!CompatMode::Hvcc.deviates("sample-clock"));
        assert!(CompatMode::Pdlang.deviates("osc-1word"));
        assert!(!CompatMode::Libpd.deviates("osc-1word"));
        assert!(!CompatMode::Hvcc.deviates("osc-1word"));
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!m.deviates("osc1word"));
        }
    }

    /// The three modes parse and `owl` does not (the OWL build is a device-flag build); only hvcc
    /// mode follows hvcc's rules, only the pd modes Pd's.
    #[test]
    fn three_modes_parse_and_hvcc_alone_follows_hvcc() {
        assert_eq!(CompatMode::parse("owl"), None);
        let all = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
        for m in ["hvcc", "libpd", "pdlang"] {
            assert!(CompatMode::parse(m).is_some(), "{m}");
        }
        let hvcc: Vec<bool> = all.iter().map(|m| m.follows_hvcc()).collect();
        let pd: Vec<bool> = all.iter().map(|m| m.follows_pd()).collect();
        assert_eq!(hvcc, [true, false, false]);
        assert_eq!(pd, [false, true, true]);
    }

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
    /// osc~880 idx 2) and the two connections. This all-`#X obj` patch must be
    /// the same under the all-`#X obj` index rule and the general one (both give
    /// identical indices because every node here is an `#X obj`).
    #[test]
    fn parses_test_osc_nodes_and_edges() {
        let p = parse_patch(TEST_OSC_PD).expect("test-osc.pd must parse");
        assert_eq!(p.nodes.len(), 3, "three object nodes");
        assert_eq!(p.nodes[0].index, 0);
        assert_eq!(p.nodes[0].kind, NodeKind::Object);
        assert_eq!(p.nodes[0].name, "dac~");
        assert!(p.nodes[0].args.is_empty(), "dac~ has no creation args");
        assert_eq!(p.nodes[1].index, 1);
        assert_eq!(p.nodes[1].kind, NodeKind::Object);
        assert_eq!(p.nodes[1].name, "osc~");
        assert_eq!(p.nodes[1].args, vec![Arg::Num(440.0)]);
        assert_eq!(p.nodes[2].index, 2);
        assert_eq!(p.nodes[2].kind, NodeKind::Object);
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
    /// silently mis-parse a record type we support).
    #[test]
    fn rejects_malformed_connect() {
        let bad = "#N canvas 0 0 1 1 10;\n#X obj 0 0 dac~;\n#X connect 0 x 0 0;\n";
        let err = parse_patch(bad).unwrap_err();
        assert!(err.reason.contains("not an integer"), "{}", err);
    }

    /// Non-node records (`#X coords`, `#X array`, `#A` rows) are tolerated,
    /// counted, and do NOT create a node or advance the ordinal.
    #[test]
    fn tolerates_non_node_records() {
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n\
             #X obj 0 0 dac~;\n\
             #X coords 0 1 1 0 20 20 1;\n",
        )
        .expect("should tolerate #X coords");
        assert_eq!(p.nodes.len(), 1, "coords is not a node");
        assert_eq!(p.nodes[0].name, "dac~");
        assert_eq!(p.ignored_records, 1);
    }

    /// The core correctness test. A MIXED-node patch declares a
    /// `#X msg` and a `#X floatatom` BEFORE the osc~/dac~ objects, so the osc~
    /// and dac~ objects sit at HIGHER indices than they would under an
    /// `#X obj`-only counting rule. The `#X connect` records must resolve to the
    /// correct osc~→dac~ endpoints under the corrected (all-node-creating) rule.
    ///
    /// Declaration order (correct Pd ordinal, every node-creating record counts):
    ///   [0] #X msg        (placeholder)
    ///   [1] #X floatatom  (placeholder)
    ///   [2] #X obj dac~
    ///   [3] #X obj osc~ 440
    ///   [4] #X obj osc~ 880
    /// Connections wire osc~440 (3) -> dac~ (2) inlet 0 and osc~880 (4) -> dac~
    /// (2) inlet 1.
    ///
    /// Under the OLD rule (only `#X obj` advances the ordinal) the msg+floatatom
    /// would be skipped, so dac~ would be index 0, osc~440 index 1, osc~880
    /// index 2 — and the `#X connect 3 0 2 0` / `#X connect 4 0 2 1` below would
    /// reference nodes 3 and 4 that DO NOT EXIST (only 0,1,2 were created),
    /// i.e. the old rule MIS-RESOLVES this patch. So this test genuinely
    /// exercises the index shift and would FAIL under an all-`#X obj` rule
    /// (it panics "5 nodes: left 3 right 5" there).
    #[test]
    fn mixed_node_patch_wires_correctly_under_index_shift() {
        let pd = "#N canvas 0 0 400 300 10;\n\
            #X msg 10 10 bang;\n\
            #X floatatom 10 40 5 0 0 0 - - -;\n\
            #X obj 10 70 dac~;\n\
            #X obj 10 100 osc~ 440;\n\
            #X obj 100 100 osc~ 880;\n\
            #X connect 3 0 2 0;\n\
            #X connect 4 0 2 1;\n";
        let p = parse_patch(pd).expect("mixed-node patch must parse");

        // Five node-creating records -> five nodes, indices 0..4 in order.
        assert_eq!(p.nodes.len(), 5, "msg+floatatom+dac~+osc~+osc~ = 5 nodes");

        // The two GUI atoms are tracked placeholders occupying indices 0 and 1 —
        // NOT skipped. This is exactly what shifts the objects' indices.
        assert_eq!(p.nodes[0].index, 0);
        assert_eq!(p.nodes[0].kind, NodeKind::Placeholder);
        assert_eq!(p.nodes[0].name, "msg");
        assert_eq!(p.nodes[1].index, 1);
        assert_eq!(p.nodes[1].kind, NodeKind::Placeholder);
        assert_eq!(p.nodes[1].name, "floatatom");

        // The objects are shifted to indices 2,3,4 by the two leading atoms.
        assert_eq!(p.nodes[2].kind, NodeKind::Object);
        assert_eq!(p.nodes[2].name, "dac~");
        assert_eq!(p.nodes[3].kind, NodeKind::Object);
        assert_eq!(p.nodes[3].name, "osc~");
        assert_eq!(p.nodes[3].args, vec![Arg::Num(440.0)]);
        assert_eq!(p.nodes[4].kind, NodeKind::Object);
        assert_eq!(p.nodes[4].name, "osc~");
        assert_eq!(p.nodes[4].args, vec![Arg::Num(880.0)]);

        // The connections must resolve to the SHIFTED object indices. The edge
        // endpoints land on the osc~/dac~ nodes exactly — proving the index
        // shift was honoured.
        assert_eq!(p.edges.len(), 2, "two connections");
        assert_eq!(
            p.edges[0],
            Edge {
                src_node: 3, // osc~ 440
                src_outlet: 0,
                dst_node: 2,  // dac~
                dst_inlet: 0, // L
            }
        );
        assert_eq!(
            p.edges[1],
            Edge {
                src_node: 4, // osc~ 880
                src_outlet: 0,
                dst_node: 2,  // dac~
                dst_inlet: 1, // R
            }
        );

        // And the endpoints the edges name are in fact the osc~/dac~ objects —
        // the wiring is semantically correct, not just index-consistent.
        assert_eq!(p.node(p.edges[0].src_node).unwrap().name, "osc~");
        assert_eq!(p.node(p.edges[0].dst_node).unwrap().name, "dac~");
        assert_eq!(p.node(p.edges[1].src_node).unwrap().name, "osc~");
        assert_eq!(p.node(p.edges[1].dst_node).unwrap().name, "dac~");

        // The GUI atoms are nodes, so nothing was "ignored".
        assert_eq!(p.ignored_records, 0);
    }

    /// An unrecognised object class is kept as an (unlowered) object node that
    /// occupies its index — never silently skipped — so connections around it
    /// still resolve. Here a `#X obj trigger` (a class pdlang does not lower,
    /// but still an `#X obj`) sits between dac~ and osc~.
    #[test]
    fn unrecognised_class_is_tracked_not_skipped() {
        let pd = "#N canvas 0 0 400 300 10;\n\
            #X obj 10 10 dac~;\n\
            #X obj 10 40 trigger bang;\n\
            #X obj 10 70 osc~ 440;\n\
            #X connect 2 0 0 0;\n";
        let p = parse_patch(pd).expect("must parse");
        assert_eq!(p.nodes.len(), 3, "dac~ + trigger + osc~ all occupy indices");
        // `trigger` is an #X obj, so it is an Object node (unlowered), index 1.
        assert_eq!(p.nodes[1].index, 1);
        assert_eq!(p.nodes[1].kind, NodeKind::Object);
        assert_eq!(p.nodes[1].name, "trigger");
        // osc~ is shifted to index 2 by the trigger object; the connect resolves.
        assert_eq!(p.nodes[2].name, "osc~");
        assert_eq!(p.edges[0].src_node, 2);
        assert_eq!(p.node(p.edges[0].src_node).unwrap().name, "osc~");
        assert_eq!(p.node(p.edges[0].dst_node).unwrap().name, "dac~");
    }

    /// A non-`#X obj` node record (`#X text` comment) IS a node and advances the
    /// ordinal — exercising the recognised-node-record branch (not just the
    /// unrecognised-class branch) as a Placeholder.
    #[test]
    fn text_comment_is_a_node() {
        let p = parse_patch(
            "#N canvas 0 0 1 1 10;\n\
             #X text 10 10 a comment;\n\
             #X obj 0 0 dac~;\n",
        )
        .expect("should parse");
        assert_eq!(p.nodes.len(), 2, "text comment + dac~");
        assert_eq!(p.nodes[0].kind, NodeKind::Placeholder);
        assert_eq!(p.nodes[0].name, "text");
        assert_eq!(p.nodes[1].kind, NodeKind::Object);
        assert_eq!(p.nodes[1].name, "dac~");
        assert_eq!(p.ignored_records, 0, "a comment is a node, not ignored");
    }

    /// An escaped `\;` stays inside its message record.
    #[test]
    fn escaped_semicolon_stays_in_msg() {
        let p =
            parse_patch("#N canvas 0 0 1 1 10;\n#X msg 0 0 hi \\; param 1;\n#X obj 0 0 print;\n")
                .unwrap();
        assert_eq!(p.nodes.len(), 2);
        assert_eq!(p.nodes[0].body, vec!["hi", "\\;", "param", "1"]);
        assert!(p.nesting.is_empty());
    }

    /// A control `pd` sub-patch is flattened (inlet edges spliced in
    /// place, x-sorted lets); a signal sub-patch keeps the historical flat parse.
    #[test]
    fn control_subpatch_flattened_signal_one_not() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#N canvas 0 0 1 1 sub 0;\n\
            #X obj 50 0 inlet;\n#X obj 5 0 inlet;\n#X obj 0 0 print;\n#X connect 0 0 2 0;\n\
            #X restore 0 0 pd sub;\n#X obj 0 0 print Z;\n#X connect 0 0 1 1;\n#X connect 0 0 2 0;\n";
        let p = parse_patch(pd).unwrap();
        assert!(p.nodes.iter().all(|n| n.name != "inlet"));
        let pr = p
            .nodes
            .iter()
            .find(|n| n.name == "print" && n.body.is_empty())
            .unwrap();
        assert_eq!(
            p.edges[0],
            Edge {
                src_node: 0,
                src_outlet: 0,
                dst_node: pr.index,
                dst_inlet: 0
            },
            "edge into inlet 1 (x=50) spliced in place, before the edge to print Z"
        );
        assert_eq!(p.nesting.get(&pr.index).map(|d| d.0), Some(2));
        let sig = pd.replace("#X obj 0 0 print;", "#X obj 0 0 osc~;");
        let q = parse_patch(&sig).unwrap();
        assert!(q.nesting.is_empty(), "signal sub-patch: legacy flat parse");
        assert_eq!(q, parse_flat(&sig).unwrap());
    }

    /// `pd @hv_obj log2` / `log10` collapse to ONE object node named
    /// `@hv_obj <type>` (pd2hv ignores the canvas contents); any other `@hv_obj`
    /// keeps the historical flat parse.
    #[test]
    fn hv_obj_log2_collapses_other_hv_obj_stays_flat() {
        let pd = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 3.7;\n\
            #N canvas 0 0 1 1 @hv_obj 0;\n#X obj 0 0 inlet;\n#X obj 0 0 outlet;\n#X connect 0 0 1 0;\n\
            #X restore 40 171 pd @hv_obj log2;\n#X obj 0 0 print;\n#X connect 0 0 1 0;\n\
            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";
        let p = parse_patch(pd).unwrap();
        let names: Vec<&str> = p.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["loadbang", "msg", "@hv_obj log2", "print"]);
        assert_eq!(p.nodes[2].kind, NodeKind::Object);
        assert_eq!(p.edges.len(), 3);
        assert_eq!(
            p.edges[2],
            Edge {
                src_node: 2,
                src_outlet: 0,
                dst_node: 3,
                dst_inlet: 0
            }
        );
        let other = pd.replace("@hv_obj log2", "@hv_obj __exp");
        let q = parse_patch(&other).unwrap();
        assert_eq!(
            q,
            parse_flat(&other).unwrap(),
            "unknown @hv_obj: flat parse"
        );
        let args = pd.replace("@hv_obj log2", "@hv_obj log2 3");
        let r = parse_patch(&args).unwrap();
        assert_eq!(
            r,
            parse_flat(&args).unwrap(),
            "@hv_obj with args: flat parse"
        );
        // a typed `#X obj x y @hv_obj log2` is the class `@hv_obj` (arg `log2`)
        let typed = "#N canvas 0 0 1 1 10;\n#X obj 0 0 @hv_obj log2;\n";
        assert_eq!(parse_patch(typed).unwrap().nodes[0].name, "@hv_obj");
    }
}

/// A sub-patch `inlet~` (its signal outlet 0 and its control outlet 1).
#[cfg(test)]
mod sigctl_front_tests {
    use super::*;

    fn edges(p: &Patch) -> Vec<(usize, usize, usize, usize)> {
        p.edges
            .iter()
            .map(|e| (e.src_node, e.src_outlet, e.dst_node, e.dst_inlet))
            .collect()
    }

    const SUB: &str = "#N canvas 0 0 100 100 10;\n#X msg 0 0 go;\n#X obj 50 0 phasor~ 375;\n\
        #N canvas 0 0 100 100 sub 0;\n#X obj 0 0 inlet~;\n#X obj 0 0 snapshot~;\n#X obj 0 0 print S;\n\
        #X obj 0 0 t b a;\n#X msg 0 0 in;\n#X connect 0 0 1 0;\n#X connect 0 1 3 0;\n#X connect 1 0 2 0;\n\
        #X connect 3 0 1 0;\n#X connect 4 0 0 0;\n#X restore 0 0 pd sub;\n\
        #X connect 0 0 2 0;\n#X connect 1 0 2 0;\n";

    /// With a signal into the inlet: the signal goes to outlet 0's edges (snapshot~), the parent's
    /// message and the inner message INTO the inlet~ object go to outlet 1's edges (t b a) only.
    #[test]
    fn inlet_tilde_signal_and_message_halves() {
        let p = parse_patch(SUB).unwrap();
        let b = SUB_BASE;
        let e = edges(&p);
        assert!(
            e.contains(&(1, 0, b + 1, 0)),
            "phasor~ -> snapshot~: {:?}",
            e
        );
        assert!(e.contains(&(0, 0, b + 3, 0)), "go -> t b a: {:?}", e);
        assert!(e.contains(&(b + 4, 0, b + 3, 0)), "in -> t b a: {:?}", e);
        assert!(
            !e.contains(&(0, 0, b + 1, 0)),
            "a message never takes outlet 0's signal edges"
        );
        assert!(
            !p.nodes.iter().any(|n| n.name == "inlet~"),
            "the let object is dropped"
        );
        // pdtree's production front end splices identically.
        assert_eq!(
            crate::pdtree::parse_patch_file("s.pd", SUB).map(|q| edges(&q)),
            Ok(e)
        );
    }

    /// Without a signal into the inlet (a plain reading: outlet 0 is a control outlet too; hvcc was
    /// measured not to use it, p53e), the message goes INTO the kept `inlet~`, which the control
    /// layer refuses.
    #[test]
    fn inlet_tilde_without_signal_is_kept_for_refusal() {
        let t = SUB.replace("#X connect 1 0 2 0;\n", "");
        let p = parse_patch(&t).unwrap();
        let b = SUB_BASE;
        let e = edges(&p);
        assert!(e.contains(&(0, 0, b, 0)), "go -> the kept inlet~: {:?}", e);
        assert!(
            e.contains(&(b + 4, 0, b, 0)),
            "in -> the kept inlet~: {:?}",
            e
        );
        assert!(p.nodes.iter().any(|n| n.name == "inlet~" && n.index == b));
        assert_eq!(
            crate::pdtree::parse_patch_file("s.pd", &t).map(|q| edges(&q)),
            Ok(e)
        );
    }

    /// A file without a signal -> control class keeps the flat parse of a signal sub-patch.
    #[test]
    fn gate_keeps_d3_elsewhere() {
        let t = SUB.replace("snapshot~", "osc~");
        assert!(parse_patch(&t).unwrap().nesting.is_empty(), "D3: flat");
        assert!(!parse_patch(SUB).unwrap().nesting.is_empty());
    }

    /// A message box `[inf(` / `[+5(` sends a symbol in the pd modes (Pd's float rule), a float in hvcc mode, where
    /// a number need not start with a digit, sign or `.` to be read (`+5`), but `inf` still is no number.
    #[test]
    fn msg_box_let_kind_types_atoms_per_mode() {
        let b = |s: &str| -> Vec<String> { s.split(' ').map(String::from).collect() };
        for m in [CompatMode::Libpd, CompatMode::Pdlang] {
            for s in ["inf", "+5", "nan", "-Infinity"] {
                assert_eq!(
                    msg_box_let_kind(m, &b(s)),
                    LetMsgKind::NoFloat,
                    "{} {:?}",
                    s,
                    m
                );
            }
            assert_eq!(msg_box_let_kind(m, &b("5")), LetMsgKind::Float);
            assert_eq!(msg_box_let_kind(m, &b("inf 2")), LetMsgKind::NoFloat);
        }
        let hv = |s: &str| msg_box_let_kind(CompatMode::Hvcc, &b(s));
        assert_eq!(hv("+5"), LetMsgKind::Float);
        assert_eq!(hv("5"), LetMsgKind::Float);
        assert_eq!(hv("inf"), LetMsgKind::NoFloat);
    }
}
