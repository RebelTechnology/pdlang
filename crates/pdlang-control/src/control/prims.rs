//! hvcc's control primitives: value / routing objects, `__symhash`, control tables, `__list`, message hashes.

use super::msg::{is_seq_msg_in, split_msg_in};
use super::{
    c_float_literal, c_int, cerr, is_list_store, plain_symbol, Arg, Edge, HashMap, MAtom, Node,
    NodeKind, Patch, HVCC_REJECTS, SYMBOL_HASH_ARG_REFUSAL, SYMBOL_HASH_ARG_REFUSAL_PD,
};
use pdlang_front::compat::{RefusalText, TableModel};
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdlex::atom_float;

// ---- value / routing / conversion objects --------
//
// docs/DESIGN-control-runtime.md section 11. Every Pd class below is
// lowered the way pd2hv lowers it: an abstraction of `libs/pd/<name>.pd`
// (`int change moses spigot swap clip mtof ftom dbtopow dbtorms powtodb
// rmstodb`, transcribed object for object and connection for connection
// below), a Python graph (`select`/`sel` = PdSelectObject, `route` =
// PdRouteObject, `unpack` = PdUnpackObject), or one heavy object (`f`/`float` =
// `libs/pd/f.pd` = `@hv_obj __var \$1`; `pack` = PdPackObject `__pack`; a `bng`
// with an input = `libs/pd/bng.pd` = `@hv_obj __cast_b`). The expansion is
// spliced into the graph the way hv2ir keeps connection order (an abstraction
// inlet's connections replace the outer connection IN PLACE, an inner
// connection to an outlet is replaced by the outer connections of that outlet
// in order), and the heavy primitives below are folded at the loadbang instant.

/// The synthetic heavy primitives (names no `#X obj` record can spell: a Pd
/// class name never contains a space).
pub(super) const HV_VAR: &str = "@hv __var";
pub(super) const HV_IF: &str = "@hv __if";
pub(super) const HV_SWITCH: &str = "@hv __switchcase";
pub(super) const HV_SLICE: &str = "@hv __slice";
pub(super) const HV_CAST_B: &str = "@hv __cast_b";
pub(super) const HV_PACK: &str = "@hv __pack";
pub(super) const HV_FLOOR: &str = "@hv __floor";
pub(super) const HV_CEIL: &str = "@hv __ceil";
/// The unconnected right inlet of `select` / `route` (PdSelectObject /
/// PdRouteObject `inlet_right`, nothing behind it): a message into it is dropped.
pub(super) const HV_UNUSED_INLET: &str = "@hv __inlet_right";
/// hvcc's `__list` (`libs/pd/list.pd` -> `@hv_obj __list \$1`,
/// `HvControlList.c`); its one arg is the `hvListType` name.
pub(super) const HV_LIST: &str = "@hv __list";
/// A `symbol <word>` that only ever feeds `list store` messages (symhash_ok):
/// hvcc's `__var` initialised with `cVar_init_s` (HV_MSG_HASH), banged.
pub(super) const HV_SYMHASH: &str = "@hv __symhash";
/// hvcc mode: a connected `symbolatom`, as hvcc builds it. libs/pd/symbolatom.pd is `inlet -> symbol $1 -> outlet`
/// with `$1` the class name, so it is a `__var` that `cVar_init_s` starts as hash(`symbolatom`): a bang outputs the
/// stored float or hash, a float is stored and the whole message forwarded, a symbol stores the hash of element 0 and
/// the whole message is forwarded. The simulation keeps its stored value in `Sim::pack_vals` (a float, or the hash
/// spelled `0x<HEX>`, the text hvcc's `print` gives it) and lowers a hash only toward print-only successors.
pub(super) const HV_SYMATOM: &str = "@hv __symatom";
/// The in-simulation spelling of HV_SYMHASH's output, a HASH atom (never printed:
/// only `list store` `send` may consume it). `<tag><symbol node>:<word>`.
pub(super) const HASH_TAG: &str = "\u{1}hvhash:";

/// A hash atom's (symbol node, word), if `a` is one.
pub(super) fn hash_atom(a: &MAtom) -> Option<(usize, &str)> {
    match a {
        MAtom::Sym(s) => {
            let r = s.strip_prefix(HASH_TAG)?;
            let (i, w) = r.split_once(':')?;
            Some((i.parse().ok()?, w))
        }
        _ => None,
    }
}

/// The refusal a hash atom gives anywhere but a `list store` `send` name, in the pd modes' words when `pd`.
pub(super) fn hash_refusal(node: usize, pd: bool) -> Diag {
    diag!(
        "control: `symbol` (node {}): {}",
        node,
        if pd {
            SYMBOL_HASH_ARG_REFUSAL_PD
        } else {
            SYMBOL_HASH_ARG_REFUSAL
        }
    )
    .at_node(NodeId::from_untyped(node), "symbol")
    .code(Code::SymbolValue)
    .id("SYMBOL_HASH_ARG_REFUSAL")
}

/// A `symbol <word>` (plain word, no inlet-1 edge) whose every outgoing edge goes to
/// inlet 0 of a plain message box (no `,` / `;`) whose every outgoing edge goes to inlet 0 of a
/// `list store`. Its hash can then reach only `list store` messages; the simulation refuses it
/// in every one except as a `send` name (HvControlList.c cList_store_send: a hash names the
/// receiver as the symbol's own hash would).
pub(super) fn symhash_ok(patch: &Patch, n: &Node) -> bool {
    if !(n.kind == NodeKind::Object
        && n.name == "symbol"
        && matches!(n.args.as_slice(), [Arg::Sym(w)] if plain_symbol(w)))
    {
        return false;
    }
    let outs: Vec<&Edge> = patch
        .edges
        .iter()
        .filter(|e| e.src_node == n.index)
        .collect();
    if outs.is_empty()
        || patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet != InletIdx::new(0))
    {
        return false;
    }
    outs.iter().all(|e| {
        let m = match patch.node(e.dst_node) {
            Some(m) => m,
            None => return false,
        };
        let mouts: Vec<&Edge> = patch
            .edges
            .iter()
            .filter(|x| x.src_node == m.index)
            .collect();
        e.src_outlet == OutletIdx::new(0)
            && e.dst_inlet == InletIdx::new(0)
            && m.kind == NodeKind::Placeholder
            && m.name == "msg"
            && !is_seq_msg_in(patch.compat, m)
            && !mouts.is_empty()
            && mouts.iter().all(|x| {
                x.dst_inlet == InletIdx::new(0)
                    && patch.node(x.dst_node).map(is_list_store).unwrap_or(false)
            })
    })
}

/// Rewrite every symhash_ok `symbol` to HV_SYMHASH (the same node index).
pub(super) fn symhash_rewrite(mut p: Patch) -> Patch {
    let ok: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| symhash_ok(&p, n))
        .map(|n| n.index.untyped())
        .collect();
    for n in p
        .nodes
        .iter_mut()
        .filter(|n| ok.contains(&n.index.untyped()))
    {
        n.name = HV_SYMHASH.to_string();
    }
    p
}
/// hvcc's `__random` (HvControlRandom.c), from libs/pd/random.pd's
/// `pd @hv_obj random`.
pub(super) const HV_RANDOM: &str = "@hv __random";
/// A user `random` under `-fcompat=libpd` / `pdlang`, Pd's object as one primitive
/// (x_misc.c:42-99, [`pd_random_step`]): inlet 0 bang / float / `seed f`, inlet 1 the range; arg 0 = the creation
/// arg (`x_f`). Never built in hvcc mode.
pub(super) const PD_RANDOM: &str = "@hv __pd_random";
/// A user `until` under `-fcompat=libpd` / `pdlang` on the static loadbang schedule, Pd's object as one primitive
/// (`x_connective.c` `until_bang` / `until_float` / `until_bang2`): inlet 0 a bang or a count, inlet 1 the stop.
/// The static Sim runs its loop as Pd's `while`, one round after another at one message depth, so a count is not
/// bounded by the Sim's recursion depth (the run-time queue builds `expand::pd_until_tmpl` instead). Never built in
/// hvcc mode.
pub(super) const PD_UNTIL: &str = "@hv __pd_until";
/// A user `list fromsymbol` under `-fcompat=libpd` / `pdlang`, Pd's object as one primitive (src/x_list.c
/// `list_fromsymbol_symbol`): a symbol in, the list of its bytes out (`Sim::pd_list_fromsymbol`). The static
/// schedule models it; the run-time queue refuses it ([`PD_LIST_SYM_QUEUE_REFUSAL`]). Never built in hvcc mode.
pub(super) const PD_LIST_FROMSYM: &str = "@hv __pd_list_fromsymbol";
/// A user `list tosymbol` under `-fcompat=libpd` / `pdlang`, Pd's object as one primitive (src/x_list.c
/// `list_tosymbol_list`): a list of character codes in, the symbol they spell out (`Sim::pd_list_tosymbol`). The
/// static schedule models it; the run-time queue refuses it ([`PD_LIST_SYM_QUEUE_REFUSAL`]). Never built in hvcc
/// mode.
pub(super) const PD_LIST_TOSYM: &str = "@hv __pd_list_tosymbol";
/// The run-time queue's refusal of a pd-mode `list fromsymbol` / `list tosymbol` ([`PD_LIST_FROMSYM`],
/// [`PD_LIST_TOSYM`]): the queue holds no run-time-length list and makes no symbol at run time.
pub(crate) const PD_LIST_SYM_QUEUE_REFUSAL: &str =
    "`list fromsymbol` / `list tosymbol` on the run-time queue (a list whose length is a run-time symbol's, or a \
     symbol made at run time) is not modelled; only the static loadbang schedule lowers them";
/// A user `mtof` / `ftom` / `dbtopow` / `dbtorms` / `powtodb` / `rmstodb` under
/// `-fcompat=libpd` / `pdlang`, Pd 0.56-5's x_acoustics function as one control unop primitive
/// ([`super::UnOp::PdMtof`] ..., [`super::pd_acoustic`]). Never built in hvcc mode. Named like the `@hv_obj log2`
/// unop (a name no `.pd` box can spell: it holds a space), not `@hv ...`: every path lowers it as a control unop.
pub(super) const PD_MTOF: &str = "@pd mtof";
pub(super) const PD_FTOM: &str = "@pd ftom";
pub(super) const PD_DBTOPOW: &str = "@pd dbtopow";
pub(super) const PD_DBTORMS: &str = "@pd dbtorms";
pub(super) const PD_POWTODB: &str = "@pd powtodb";
pub(super) const PD_RMSTODB: &str = "@pd rmstodb";
/// A `timer` under `-fcompat=libpd` / `pdlang` on the run-time queue, Pd's object as one
/// primitive (`x_time.c:350-405`, [`super::pd_timer_value`]): inlet 0 `timer_bang`, inlet 1 `timer_bang2`.
pub(super) const PD_TIMER: &str = "@hv __pd_timer";
/// A control `line` under `-fcompat=libpd` / `pdlang` on the run-time queue, Pd's object as
/// one primitive (`x_time.c`, [`super::pd_line_text`]): inlet 0 `line_float` / `stop` / `set`, inlet 1 `line_ft1`,
/// inlet 2 the grain, inlet 3 `line_tick` (its `__delay` clock).
pub(super) const PD_LINE: &str = "@hv __pd_line";
/// hvcc's `__tabread` / `__tabwrite` (HvControlTabread.c /
/// HvControlTabwrite.c) from libs/pd/tabread.pd / tabwrite.pd, and the length source
/// standing for tabread.pd's `symbol $1` -> `table $1 length` -> `system` chain (it always
/// names the creation-arg table and outputs `(float) hTable_getLength`); arg 0 = table name.
pub(super) const HV_TABREAD: &str = "@hv __tabread";
pub(super) const HV_TABWRITE: &str = "@hv __tabwrite";
pub(super) const HV_TABLEN: &str = "@hv __tablen";
/// The largest control table pdlang lowers (floats); hvcc has no bound.
pub const MAX_TABLE_LEN: u64 = 1 << 20;
/// The points of a `table` with no size or a size below 1 in libpd / pdlang mode (`table_donew`, `src/x_array.c`).
const PD_DEFAULT_TABLE_LEN: u64 = 100;

/// One control table as hvcc builds it: a `table NAME
/// [SIZE [@hv_table]]` object or an `#X array` record. `init` holds exactly `len` binary32
/// values: the `#A` values as hvcc's C literals (`{float(v)}f`), zero-padded to `len` (hvcc's
/// `hTable_init` / `hTable_initWithData` zero the buffer first). Under HV_SIMD_NONE (every oracle
/// column) `hTable_getSize` == `hTable_getLength` == `len`.
#[derive(Clone, Debug, PartialEq)]
pub struct TableDef {
    pub name: String,
    pub len: u32,
    pub init: Vec<f32>,
    /// `@hv_table` (hvcc's host API exposes it; pdlang does not).
    pub is_extern: bool,
}

/// The diagnostic prefix of a table shape pdlang refuses (hvcc's own verdict is named
/// after it where hvcc rejects the shape too).
pub(super) const TABLE_REFUSAL: &str = "control table";

/// Does `patch` use control tables (a `tabread` / `tabwrite` box or an `#X array`
/// record)? Only such a patch has its table declarations checked and stored (docs/STATE-ABI.md 4s).
pub fn uses_control_tables(patch: &Patch) -> bool {
    !patch.arrays.is_empty() || patch.nodes.iter().any(is_table_obj)
}

pub(super) fn is_table_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "tabread" | "tabwrite")
}

/// The table a `tabread` / `tabwrite` names (hvcc: `args["table"].split(" ")[0]`, after
/// `HeavyObject` cut a `NAME @hv_table` atom to NAME); `None` when it has no
/// single symbol arg or a space that is not exactly ` @hv_table` (its `symbol $1` would then
/// hold a different string than the name the table is found by — not modelled).
pub(super) fn table_ref(n: &Node) -> Option<String> {
    match n.args.as_slice() {
        [Arg::Sym(s)] => {
            let s = s.strip_suffix(" @hv_table").unwrap_or(s);
            if s.is_empty() || s.contains(' ') {
                None
            } else {
                Some(s.to_string())
            }
        }
        _ => None,
    }
}

/// `int(decimal.Decimal(text))` for an `#X array` SIZE atom ([P3]): truncation toward zero.
fn array_size(text: &str) -> Option<u64> {
    let v: f64 = text.parse().ok()?;
    if !v.is_finite() || v < 0.0 || v.trunc() > u64::MAX as f64 {
        return None;
    }
    Some(v.trunc() as u64)
}

/// Every control table of `patch` (the `#X array` records first, in file order, then
/// the `table` objects in node order), as hvcc builds them, except that the pd modes give an `#X array` the points
/// Pd holds ([`pd_array_points`]); a shape hvcc rejects, or one whose hvcc reading is not verified, is refused
/// (positioned, naming the cause).
pub fn table_defs(patch: &Patch) -> Result<Vec<TableDef>, Diag> {
    let mut defs: Vec<TableDef> = Vec::new();
    let mut add =
        |d: TableDef, at: &str| -> Result<(), Diag> {
            if d.is_extern
                && !d
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(diag!(
                    "{}: {} `{}`: an `@hv_table` name may only hold letters, digits and `_` \
                 (HLangTable: \"Table names may only contain alphanumeric characters or \
                 underscore\"); {}",
                    at,
                    TABLE_REFUSAL,
                    d.name,
                    HVCC_REJECTS
                )
                .code(Code::BadArgument));
            }
            if d.len as u64 > MAX_TABLE_LEN {
                return Err(diag!(
                    "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                    at,
                    TABLE_REFUSAL,
                    d.name,
                    d.len,
                    MAX_TABLE_LEN
                )
                .code(Code::BadArgument));
            }
            if defs.iter().any(|e| e.name == d.name) {
                return Err(diag!(
                "{}: {} `{}`: a second table of the same name (tables are one public namespace; \
                 hv2ir LocalVars.register_object raises \"already exists, and the new object is \
                 static or unique\"); {}",
                at, TABLE_REFUSAL, d.name, HVCC_REJECTS
            )
                .code(Code::TableAccess));
            }
            defs.push(d);
            Ok(())
        };
    for a in &patch.arrays {
        let mut parts = a.name.split(' ');
        let name = parts.next().unwrap_or("").to_string();
        let is_extern = parts.next() == Some("@hv_table");
        let size_refusal = || {
            format!(
                "{}: {} `{}`: the `#X array` size `{}` is not a non-negative number",
                a.at, TABLE_REFUSAL, name, a.size
            )
        };
        // The pd modes hold Pd's points, as the pd readers of the table do (a short array keeps its size); hvcc
        // mode reads pd2hv's length below. A refusal of the points waits for the name's.
        let pd_points = if patch.compat.rules().table_model() == TableModel::Pd {
            Some(match pd_array_points(&a.size, &a.values) {
                Ok(v) => Ok(v),
                Err(PdPointsErr::Size) => return Err(size_refusal().into()),
                // Pd reads a word (`inf`, `nan`) as a symbol, which `garray_list` (`src/g_array.c`) stores as 0
                // (`atom_getfloat`); a number past the float range is read as an infinity.
                Err(PdPointsErr::Value(v)) => Err(diag!(
                    "{}: {} `{}`: the `#A` value `{}` is not a finite number: vanilla Pd stores 0 for a word such \
                     as `inf` or `nan` and an infinity for a number past the float range, which pdlang's control \
                     tables do not take",
                    a.at, TABLE_REFUSAL, name, v
                ).code(Code::BadArgument)),
                Err(PdPointsErr::Len(k)) => Err(diag!(
                    "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                    a.at,
                    TABLE_REFUSAL,
                    name,
                    k,
                    MAX_TABLE_LEN
                ).code(Code::BadArgument)),
            })
        } else {
            None
        };
        let declared = match pd_points {
            Some(_) => 0,
            None => array_size(&a.size).ok_or_else(size_refusal)?,
        };
        if name.is_empty() || a.name.split(' ').count() > 2 || (!is_extern && a.name.contains(' '))
        {
            return Err(diag!(
                "{}: {} `{}`: an `#X array` name with a space (other than ` @hv_table`) is not \
                 supported",
                a.at,
                TABLE_REFUSAL,
                a.name
            ));
        }
        if let Some(points) = pd_points {
            let init = points?;
            add(
                TableDef {
                    name,
                    len: init.len() as u32,
                    init,
                    is_extern,
                },
                &a.at,
            )?;
            continue;
        }
        let mut init = Vec::with_capacity(a.values.len());
        for v in &a.values {
            let x: f64 = v.parse().unwrap_or(f64::NAN);
            if !x.is_finite() {
                return Err(diag!(
                    "{}: {} `{}`: the `#A` value `{}` is not finite (hvcc writes `{{float(v)}}f` into \
                     its C, which does not compile)",
                    a.at, TABLE_REFUSAL, name, v
                ).code(Code::BadArgument));
            }
            init.push(c_float_literal(x));
        }
        // hvcc mode: pd2hv's finalize_array, when it runs,
        // sets size = max(declared, n) but EXTENDS the values by `max(declared, n) - declared`
        // zeros (not up to the size); HLangTable then sets the length to the NUMBER OF VALUES when
        // there are any, else keeps the size. declared 3 + 4 values -> [v v v v 0] length 5;
        // declared 5 + 2 values -> [v v] length 2; no values -> declared zeros.
        let n = init.len() as u64;
        if a.finalized && declared != n {
            let extra = declared.max(n) - declared;
            if n + extra > MAX_TABLE_LEN {
                return Err(diag!(
                    "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                    a.at,
                    TABLE_REFUSAL,
                    name,
                    n + extra,
                    MAX_TABLE_LEN
                )
                .code(Code::BadArgument));
            }
            init.resize((n + extra) as usize, 0.0);
        }
        let len = if init.is_empty() {
            declared
        } else {
            init.len() as u64
        };
        if len > MAX_TABLE_LEN {
            return Err(diag!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                a.at,
                TABLE_REFUSAL,
                name,
                len,
                MAX_TABLE_LEN
            )
            .code(Code::BadArgument));
        }
        init.resize(len as usize, 0.0);
        add(
            TableDef {
                name,
                len: len as u32,
                init,
                is_extern,
            },
            &a.at,
        )?;
    }
    for n in &patch.nodes {
        if n.kind != NodeKind::Object || n.name != "table" {
            continue;
        }
        let at = format!("control: `table` (node {})", n.index);
        let name = match n.args.first() {
            Some(Arg::Sym(s)) if !s.contains(' ') => s.clone(),
            Some(Arg::Sym(s)) => {
                return Err(diag!(
                    "{}: {} `{}`: a `table` name with a space is not supported",
                    at,
                    TABLE_REFUSAL,
                    s
                )
                .at_node(n.index, "table"))
            }
            Some(Arg::Num(_)) => {
                let why = match patch.compat.rules().refusal_text() {
                    RefusalText::Hvcc => "hvcc's reading not verified",
                    RefusalText::PdMode => {
                        "vanilla Pd does not create a `table` whose name is a nonzero number: its name \
                         argument is a symbol, src/m_class.c `pd_typedmess`"
                    }
                };
                return Err(diag!(
                    "{}: {}: a numeric `table` name is not supported ({})",
                    at,
                    TABLE_REFUSAL,
                    why
                )
                .at_node(n.index, "table")
                .code(Code::BadArgument));
            }
            // A nameless `table` keeps its own refusal (\"except as an
            // unconnected box with a name\"; pd2hv: ERROR_MISSING_REQUIRED_ARGUMENT).
            None => continue,
        };
        // Pd's `table_new` (`src/x_array.c`) passes its float size (0 when absent) to an int parameter,
        // truncated toward zero, and makes a size below 1 a table of 100 points.
        // PdTableObject [P6]: size = int(arg 1), 0 when absent; extern iff arg 2 == @hv_table.
        let pd_model = patch.compat.rules().table_model() == TableModel::Pd;
        let len = match n.args.get(1) {
            None if pd_model => PD_DEFAULT_TABLE_LEN,
            Some(Arg::Num(v)) if pd_model && v.is_finite() => {
                // Pd reads the size as a binary32 atom.
                let t = (*v as f32).trunc();
                if t < 1.0 {
                    PD_DEFAULT_TABLE_LEN
                } else {
                    t as u64
                }
            }
            None => 0u64,
            Some(Arg::Num(v)) if v.is_finite() && *v >= 0.0 && v.fract() == 0.0 => *v as u64,
            // `table_new` is declared `A_DEFSYM, A_DEFFLOAT`: Pd does not create a `table` whose size is a symbol.
            Some(_) if pd_model => {
                return Err(diag!(
                    "{}: {} `{}`: a `table` size that is not a number is not supported in libpd / pdlang mode \
                     (vanilla Pd does not create the box)",
                    at, TABLE_REFUSAL, name
                ).at_node(n.index, "table").code(Code::BadArgument))
            }
            Some(_) => {
                return Err(diag!(
                    "{}: {} `{}`: a `table` size that is not a non-negative integer is not \
                     supported (hvcc's `int()` reading not verified)",
                    at, TABLE_REFUSAL, name
                ).at_node(n.index, "table").code(Code::BadArgument))
            }
        };
        let is_extern = match n.args.get(2) {
            None => false,
            Some(Arg::Sym(s)) if s == "@hv_table" && n.args.len() == 3 => true,
            Some(_) => {
                return Err(diag!(
                "{}: {} `{}`: `table` takes NAME [SIZE [@hv_table]] (other args are not verified)",
                at, TABLE_REFUSAL, name
            )
                .at_node(n.index, "table")
                .code(Code::BadArgument))
            }
        };
        if len > MAX_TABLE_LEN {
            return Err(diag!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                at,
                TABLE_REFUSAL,
                name,
                len,
                MAX_TABLE_LEN
            )
            .at_node(n.index, "table")
            .code(Code::BadArgument));
        }
        add(
            TableDef {
                name,
                len: len as u32,
                init: vec![0.0; len as usize],
                is_extern,
            },
            &at,
        )
        .map_err(|e| e.at_node(n.index, "table"))?;
    }
    Ok(defs)
}

/// Does the `tabread` / `tabwrite` `n` name a table of `defs` with at least one
/// element? (One that does not keeps its own refusal; hvcc rejects a missing
/// table too: "Cannot find table named ...".)
pub(super) fn table_resolves(n: &Node, defs: &[TableDef]) -> bool {
    match table_ref(n) {
        Some(t) => defs.iter().any(|d| d.name == t && d.len > 0),
        None => false,
    }
}

// ---- a list sent to a table's name ----
//
// Pd binds every `table` / `#X array` to its name; `garray_list` (g_array.c, `class_addlist`) writes a list sent
// there: the first atom is the start index (`int firstindex = atom_getfloat(argv)`), the rest go in from it, a
// negative start drops that many values, the end of the array clips. hvcc's `table` has no receiver (pd2hv
// PdTableObject: a `table` IR object with no name binding), so in hvcc mode such a send reaches nothing (unchanged).
//
// A name that a table and `receive` boxes share is one bind list in Pd (`pd_bind`, m_pd.c): a message sent there
// reaches its members newest-bound first, the table's method among the receives at the table's place in creation
// order (plan.rs `pd_table_bind_serial`). The static schedule (sim.rs) and the run-time queue (qsim.rs
// `send_to_name`) deliver it so: the receives created after the table, the table's write (the rules here,
// unchanged), the receives created before it. A float, a bang or a symbol writes nothing (`garray_list` returns on
// fewer than two atoms), so only the receives see it. docs/DESIGN-control-runtime.md, "A name bound by a table and
// receives".

/// A list sent at run time to a table's name, refused in libpd / pdlang mode.
pub(crate) const PD_TABLIST_RUNTIME_REFUSAL: &str =
    "a list sent to a table's name at run time or with a run-time value \
     (Pd's garray_list) is not supported in libpd / pdlang mode (only a list of constants at load)";
/// A write to a table whose name an in-patch receive shares, when the table's place in Pd's bind order is not known
/// (an `#X array` that `pd_table_bind_serial` cannot match to its graph: two arrays in one graph, an empty `[pd]`
/// sub-patch beside it).
pub(crate) const PD_TABLIST_ORDER_REFUSAL: &str =
    "a list sent to a name that is both a table and a `receive` \
     (Pd's bind order) is not supported in libpd / pdlang mode";
/// A start index C's `(int)` conversion leaves undefined.
pub(crate) const PD_TABLIST_INDEX_REFUSAL: &str =
    "a list sent to a table's name with a non-finite or out-of-range \
     start index (undefined in Pd's garray_list) is not supported";
/// A load-time write after a run-time read of the same table at load.
pub(crate) const PD_TABLIST_READ_REFUSAL: &str =
    "a list written to a table at load after a run-time read of that \
     table at load is not supported in libpd / pdlang mode";

/// Pd's `garray_list` on `tab`: `first` is the start index atom, `vals` the values after it. Writes
/// nothing for a start past the end or a negative start that drops every value.
pub(super) fn pd_garray_list(
    tab: &mut [f32],
    first: f32,
    vals: &[f32],
) -> Result<(), &'static str> {
    if !first.is_finite() || (first as f64) <= -2147483649.0 || (first as f64) >= 2147483648.0 {
        return Err(PD_TABLIST_INDEX_REFUSAL);
    }
    // C's `(int)` truncates toward zero, as Rust's `as`.
    let mut fi = first as i64;
    let mut v = vals;
    if fi < 0 {
        let skip = (-fi) as usize;
        if skip >= v.len() {
            return Ok(());
        }
        v = &v[skip..];
        fi = 0;
    }
    let fi = fi as usize;
    if fi >= tab.len() {
        return Ok(());
    }
    let k = v.len().min(tab.len() - fi);
    tab[fi..fi + k].copy_from_slice(&v[..k]);
    Ok(())
}

/// The static / timed simulation's view of a message sent to a table's name: `Some((first, vals))`
/// when Pd's `garray_list` writes it (a list of at least two atoms, an explicit `list` selector dropped; a
/// symbol element reads as 0, `atom_getfloat`). A bang, a single float or a message with another selector is
/// `None`: a bang and a float write nothing, a selector is a `garray` method (`const`, or a refusal by name: the
/// "Pd's `garray` method messages" section below).
pub(super) fn pd_table_list_atoms(msg: &[MAtom]) -> Option<(f32, Vec<f32>)> {
    let atoms = match msg {
        [MAtom::Sym(s), rest @ ..] if s == "list" => rest,
        _ => msg,
    };
    let first = match atoms.first() {
        Some(MAtom::F(v)) => *v,
        _ => return None,
    };
    if atoms.len() < 2 {
        return None;
    }
    let vals = atoms[1..]
        .iter()
        .map(|a| match a {
            MAtom::F(v) => *v,
            _ => 0.0,
        })
        .collect();
    Some((first, vals))
}
/// The `hvListType` names (`HvControlList.h:26-33`) a `list` sub-selector
/// may spell (`ControlList.get_C_init`: `HV_LIST_<type.upper()>`).
pub(super) const LIST_TYPES: [&str; 6] = ["append", "prepend", "split", "store", "trim", "length"];

// ---- hvcc's `__list` (HvControlList.c), op for op ----
//
// docs/DESIGN-control-runtime.md section 12. A message is a Vec<MAtom>
// (HvMessage elements: F = HV_MSG_FLOAT, Bang = HV_MSG_BANG, Sym / Stop =
// HV_MSG_SYMBOL; HV_MSG_HASH never reaches a list here: `__var` / `__pack`
// refuse symbols that would become hashes). Timestamps are irrelevant (the
// loadbang instant).

/// The symbol text of an element (`msg_isSymbol` + `msg_getSymbol`).
pub(super) fn sym_of(a: &MAtom) -> Option<&str> {
    match a {
        MAtom::Sym(s) => Some(s.as_str()),
        MAtom::Stop => Some("stop"),
        _ => None,
    }
}

/// A `__list` node's stored list at creation: `cList_init`'s lone bang, or (in the pd modes, Pd's
/// `list_prepend_new` / `list_append_new`, and `list_split_new`'s split point) the creation atoms after the type.
pub(super) fn list_initial(args: &[Arg]) -> Vec<MAtom> {
    let atoms: Vec<MAtom> = args
        .iter()
        .skip(1)
        .map(|a| match a {
            Arg::Num(v) => MAtom::F(*v as f32),
            Arg::Sym(s) if s == "stop" => MAtom::Stop,
            Arg::Sym(s) => MAtom::Sym(s.clone()),
        })
        .collect();
    if atoms.is_empty() {
        vec![MAtom::Bang]
    } else {
        atoms
    }
}

/// `aIsEmpty = (msg_getNumElements(a) == 1 && msg_isBang(a, 0))`.
fn list_is_empty(a: &[MAtom]) -> bool {
    a.len() == 1 && a[0] == MAtom::Bang
}

/// `cList_combine_lists` (HvControlList.c:43-69): a, then b, an "empty" (a lone
/// bang) side contributing nothing; nothing at all -> a bang.
pub(super) fn list_combine(a: &[MAtom], b: &[MAtom]) -> Vec<MAtom> {
    let mut n = Vec::new();
    if !list_is_empty(a) {
        n.extend_from_slice(a);
    }
    if !list_is_empty(b) {
        n.extend_from_slice(b);
    }
    if n.is_empty() {
        n.push(MAtom::Bang);
    }
    n
}

/// `cList_trim` (:72-94): a leading symbol `list` / `symbol` is dropped (a lone
/// one -> a bang); anything else passes unchanged.
pub(super) fn list_trim(m: &[MAtom]) -> Vec<MAtom> {
    match m.first().and_then(sym_of) {
        Some("list") | Some("symbol") => {
            if m.len() <= 1 {
                vec![MAtom::Bang]
            } else {
                m[1..].to_vec()
            }
        }
        _ => m.to_vec(),
    }
}

/// `cList_untrim` (:109-126) + `cList_wrap_symbol` (:97-106): a message whose
/// element 0 is a symbol gets `list` prepended, a lone symbol becomes
/// `symbol <s>`; anything else passes unchanged.
pub(super) fn list_untrim(m: &[MAtom]) -> Vec<MAtom> {
    if m.first().and_then(sym_of).is_some() {
        let tag = if m.len() == 1 { "symbol" } else { "list" };
        let mut n = vec![MAtom::Sym(tag.to_string())];
        n.extend_from_slice(m);
        n
    } else {
        m.to_vec()
    }
}

/// `cList_slice` (:129-158): elements `[start, end)` (`end < 0` counts from the
/// end, `numElements + 1 + end`); an empty / out-of-range slice -> a bang; a
/// slice starting with a symbol is tagged `symbol` (one element) or `list`.
pub(super) fn list_slice(m: &[MAtom], start: i64, end: i64) -> Vec<MAtom> {
    let ne = m.len() as i64;
    let end = if end < 0 { ne + 1 + end } else { end };
    if start >= end || start < 0 || start >= ne || end < 0 || end > ne {
        return vec![MAtom::Bang];
    }
    let part = &m[start as usize..end as usize];
    let mut n = Vec::new();
    if sym_of(&part[0]).is_some() {
        n.push(MAtom::Sym(
            if part.len() == 1 { "symbol" } else { "list" }.to_string(),
        ));
    }
    n.extend_from_slice(part);
    n
}

/// `(int) msg_getFloat(m, i)` where hvcc's read is defined: `i` in range, the
/// element a float (a bang reads `data.f` of `data.s = NULL`, i.e. 0.0f: both are
/// accepted) and the cast defined. `what` names the operand in the diagnostic.
pub(super) fn list_int_at(m: &[MAtom], i: usize, what: &str) -> Result<i32, Diag> {
    let f = match m.get(i) {
        Some(MAtom::F(v)) => *v,
        Some(MAtom::Bang) => 0.0,
        Some(_) => {
            return Err(diag!(
                "{}: hvcc reads a symbol element of the message as a float (its pointer bits, \
                 target-dependent), so it is not supported",
                what
            )
            .code(Code::HvccUndefined))
        }
        None => {
            return Err(diag!(
                "{}: hvcc reads element {} of a {}-element message, past its end \
                 (undefined), so it is not supported",
                what,
                i,
                m.len()
            )
            .code(Code::HvccUndefined))
        }
    };
    c_int(f).ok_or_else(|| {
        diag!(
            "{}: `(int) {}` is undefined in C, so it is not supported",
            what,
            f
        )
        .code(Code::HvccUndefined)
    })
}

/// i64 arithmetic of hvcc's `int` expressions, refused if it would overflow the
/// C `int` (undefined).
pub(super) fn list_i32(v: i64, what: &str) -> Result<i64, Diag> {
    if v < i32::MIN as i64 || v > i32::MAX as i64 {
        Err(diag!(
            "{}: the C `int` arithmetic overflows (undefined), so it is not supported",
            what
        )
        .code(Code::HvccUndefined))
    } else {
        Ok(v)
    }
}

/// A synthetic primitive node of the expansion.
pub(super) fn is_hv_prim(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.starts_with("@hv ")
}

/// The Pd classes lowered by the value-object expansion.
pub(crate) fn is_value_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object
        && matches!(
            n.name.as_str(),
            "f" | "float"
                | "symbol"
                | "i"
                | "int"
                | "change"
                | "moses"
                | "sel"
                | "select"
                | "route"
                | "spigot"
                | "swap"
                | "pack"
                | "unpack"
                | "clip"
                | "mtof"
                | "ftom"
                | "dbtopow"
                | "dbtorms"
                | "powtodb"
                | "rmstodb"
                // `libs/pd/list.pd` (`__list`) and `libs/pd/until.pd`.
                | "list"
                | "until"
                // libs/pd/stripnote.pd, random.pd, makenote.pd (verbatim text).
                | "stripnote"
                | "random"
                | "makenote"
        )
}

/// `hv_string_to_hash` (static/HvUtils.c:19-50, MurmurHash2, seed 0 ^ len) for
/// the ASCII strings pdlang passes (`plain_symbol`): `msg_getHash` of a symbol
/// element and `HeavyObject.get_hash` of a string case (the same algorithm).
pub fn hv_hash_str(s: &str) -> u32 {
    const N: u32 = 0x5bd1_e995;
    let b = s.as_bytes();
    let mut x: u32 = b.len() as u32;
    let mut i = 0;
    while b.len() - i >= 4 {
        let mut k = u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        k = k.wrapping_mul(N);
        k ^= k >> 24;
        k = k.wrapping_mul(N);
        x = x.wrapping_mul(N);
        x ^= k;
        i += 4;
    }
    let rest = b.len() - i;
    if rest >= 3 {
        x ^= (b[i + 2] as u32) << 16;
    }
    if rest >= 2 {
        x ^= (b[i + 1] as u32) << 8;
    }
    if rest >= 1 {
        x ^= b[i] as u32;
        x = x.wrapping_mul(N);
    }
    x ^= x >> 13;
    x = x.wrapping_mul(N);
    x ^= x >> 15;
    x
}

/// `msg_getHash(m, i)` (static/HvMessage.c:146-159): bang `0xFFFFFFFF`, a float
/// its binary32 bits, a symbol `hv_string_to_hash`.
pub(crate) fn atom_hash(a: &MAtom) -> u32 {
    match a {
        MAtom::Bang => 0xFFFF_FFFF,
        MAtom::F(v) => v.to_bits(),
        MAtom::Stop => hv_hash_str("stop"),
        MAtom::Sym(s) => hv_hash_str(s),
    }
}

/// A lone `symbol` atom into `del` / `delay`: hvcc's switchcase reads element 1 of a 1-element message
/// (`hv_assert(i < msg_getNumElements(m))` in msg_getHash, quotes fm7 [W2]; hvcc's reference build aborts).
/// hvcc mode only ([`del_is_stop`]).
pub(crate) const DEL_LONE_SYMBOL_REFUSAL: &str =
    "a lone `symbol` atom into `del` / `delay`: hvcc reads element 1 of a 1-element message \
     (past its end: hvcc's build stops on an assertion)";

/// A lone `symbol` atom into `sel` / `route` / `swap` (hvcc's switchcase, as `DEL_LONE_SYMBOL_REFUSAL`): the static
/// schedule (sim.rs) and the run-time queue (qsim.rs) refuse it with this one text, in hvcc mode only (the pd
/// modes read a float as a float and a bare `symbol` as the empty symbol, as Pd does).
pub(crate) const SWITCH_LONE_SYMBOL_REFUSAL: &str =
    "a lone `symbol` atom into `sel` / `route` / `swap`: hvcc reads element 1 of a 1-element message \
     (past its end: undefined)";

/// The element hvcc's generated `__switchcase` switches on (ControlSwitchcase.get_C_impl, quotes
/// fm7 [W1]): element 1 when element 0 hashes to "symbol" (a `symbol` symbol, or a float whose bits are that
/// hash), else element 0. `None` for an empty message; `Some(None)` for a lone `symbol` (hvcc asserts, [W2]).
/// hvcc's rule only: the pd modes switch on a float itself.
pub(crate) fn switchcase_key(msg: &[MAtom]) -> Option<Option<&MAtom>> {
    let first = msg.first()?;
    if atom_hash(first) == hv_hash_str("symbol") {
        Some(msg.get(1))
    } else {
        Some(Some(first))
    }
}

/// Does a message into `del` / `delay` inlet 0 stop it? hvcc mode (`pd` false): delay.pd's `__switchcase stop`
/// case (quotes [W1] [W5]), `Err` for a lone `symbol` (refused, hvcc asserts). The pd modes: Pd's `delay_stop`
/// method, a `stop` selector (src/x_time.c `delay_setup`); a float is a float, whatever its bits. A `symbol`
/// message never reaches it there ([`pd_no_symbol_class`]).
pub(super) fn del_is_stop(n: &Node, msg: &[MAtom], pd: bool) -> Result<bool, Diag> {
    if pd {
        return Ok(matches!(msg.first(), Some(MAtom::Stop)));
    }
    match switchcase_key(msg) {
        None => Ok(false),
        Some(None) => Err(cerr(n, DEL_LONE_SYMBOL_REFUSAL)),
        Some(Some(k)) => Ok(atom_hash(k) == hv_hash_str("stop")),
    }
}

/// The Pd class of a box lowered through a `__switchcase` whose class has no symbol, list or anything method
/// (`delay`, src/x_time.c `delay_setup`; `swap`, src/x_connective.c `swap_setup`), by the box's name: in the pd
/// modes a `symbol` message into its left inlet falls through `pd_defaultsymbol` to `pd_defaultanything`
/// (src/m_class.c), which posts [`pd_nomethod_words`] and sends nothing.
pub(crate) fn pd_no_symbol_class(name: &str) -> Option<&'static str> {
    match name {
        "del" | "delay" => Some("delay"),
        "swap" | "fswap" => Some("swap"),
        _ => None,
    }
}

/// Pd's `<class>: no method for '<sel>'` post (`pd_defaultanything`, src/m_class.c), as the words of an `error`
/// print.
pub(crate) fn pd_nomethod_words(class: &str, sel: &str) -> Vec<String> {
    vec![
        format!("{}:", class),
        "no".to_string(),
        "method".to_string(),
        "for".to_string(),
        format!("'{}'", sel),
    ]
}

/// Python's `float(token)` accepts digit-group underscores (`1_0` = 10) that
/// Rust's parse refuses: such a token's case hash would differ, so it is refused.
fn py_float_ambiguous(t: &str) -> bool {
    t.contains('_') && t.replace('_', "").parse::<f64>().is_ok()
}

/// One `__switchcase` case (PdSelectObject / PdRouteObject: `float(a)` where it
/// converts, else the string) -> its hash (`HeavyObject.get_hash`: a float is
/// `unpack("@I", pack("@f", float(x)))` = the f64 rounded to binary32 by a C
/// cast — NOT the decimal->f32 rounding of a message literal; a string its
/// MurmurHash2; `"bang"` is `0xFFFFFFFF`).
pub(super) fn case_hash(n: &Node, a: &Arg) -> Result<u32, Diag> {
    match a {
        Arg::Num(v) => {
            if !v.is_finite() || !((*v as f32).is_finite()) {
                return Err(cerr::<Diag>(
                    n,
                    &format!(
                        "a non-finite `{}` case `{}` (inf / nan text, or beyond binary32) is not \
                         supported (not verified against hvcc)",
                        n.name, v
                    ),
                )
                .code(Code::BadArgument));
            }
            Ok((*v as f32).to_bits())
        }
        Arg::Sym(s) if s == "bang" => Ok(0xFFFF_FFFF),
        // the empty symbol: a float case of a symbol-typed box in the pd modes (`desugar::pd_typed_cases`), which a
        // bare `symbol` message matches
        Arg::Sym(s) if s.is_empty() => Ok(hv_hash_str(s)),
        Arg::Sym(s) if py_float_ambiguous(s) => Err(cerr::<Diag>(
            n,
            &format!(
                "`{}` case `{}`: Python's float() reads it as a number but pdlang does not (digit \
                 underscores), so its hash is not verified",
                n.name, s
            ),
        )
        .code(Code::SymbolValue)),
        // a literal `$` (Pd's symbol `$0-rm-2`) is compared as written, as a run-time symbol's raw text is
        Arg::Sym(s) if super::msg::literal_dollar_symbol(s) => Ok(hv_hash_str(s)),
        Arg::Sym(s) => Err(cerr(
            n,
            &format!(
                "`{}` case `{}` (a `$`, backslash or quote) is not supported",
                n.name, s
            ),
        )),
    }
}

// ---- Pd's `route` with symbol arguments (libpd / pdlang mode) ----
//
// Pd 0.56-5 `src/x_connective.c`: `route_new` types the box by its first argument (`x_type`); with a symbol first,
// every case is a symbol (`atom_getsymbolarg`: a float argument is the empty symbol, which no message matches).
// `route_list` (a list, and through `pd_defaultbang` / `pd_defaultfloat` / `pd_defaultsymbol` a bang, a float and a
// symbol) routes by type: 2 or more atoms to a `list` case, none to `bang`, one float to `float` (`outlet_float`),
// one symbol to `symbol` (`outlet_symbol`), one pointer to `pointer` (no pdlang message holds a pointer), else
// `outlet_list` of the atoms on the reject outlet. `route_anything` matches the selector against the cases and sends
// the rest (`outlet_anything` when it starts with a symbol, else `outlet_list`), else the whole message on the reject
// outlet. The static schedule (sim.rs) and the run-time queue (symvals.rs) both decide through [`pd_route_types`].

/// How Pd's `route` sees one atom of a message: a bang, a float (constant or run-time), a symbol (`None`: a
/// run-time symbol, whose text is known only at run time), or `Bad` for an atom it cannot type (a hash atom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PdKind<'s> {
    Bang,
    Float,
    Sym(Option<&'s str>),
    Bad,
}

/// An atom of the simulation's messages, as [`pd_route_types`] reads and builds them.
pub(crate) trait PdRouteAtom: Clone {
    fn pd_kind(&self) -> PdKind<'_>;
    /// The symbol atom `s`.
    fn pd_sym(s: &str) -> Self;
    fn pd_bang() -> Self;
    /// The float 0 (a bare `float` message).
    fn pd_zero() -> Self;
}

impl PdRouteAtom for MAtom {
    fn pd_kind(&self) -> PdKind<'_> {
        match self {
            MAtom::Bang => PdKind::Bang,
            MAtom::F(_) => PdKind::Float,
            MAtom::Stop => PdKind::Sym(Some("stop")),
            MAtom::Sym(_) if hash_atom(self).is_some() => PdKind::Bad,
            MAtom::Sym(s) => PdKind::Sym(Some(s.as_str())),
        }
    }
    fn pd_sym(s: &str) -> Self {
        if s == "stop" {
            MAtom::Stop
        } else {
            MAtom::Sym(s.to_string())
        }
    }
    fn pd_bang() -> Self {
        MAtom::Bang
    }
    fn pd_zero() -> Self {
        MAtom::F(0.0)
    }
}

/// What a symbol-argument `route` does with one message ([`pd_route_types`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PdRoute<A> {
    /// An empty message: nothing reaches `route`.
    Nothing,
    /// The selector is a run-time symbol: `route_anything` decided at run time (the caller's own lowering).
    RunTimeSel,
    /// Outlet `i` sends the message: a case's own output (`i` < the case count; the case's `__slice` is passed by,
    /// the message is already what Pd's outlet sends) or the whole message on the reject outlet (`i` = the count).
    Out(usize, Vec<A>),
}

/// A `float` message whose argument is not a float (Pd: "bad arguments for message 'float'", no call).
pub(crate) const PD_ROUTE_FLOAT_ARG_REFUSAL: &str =
    "a `float` message whose argument is not a float into a symbol `route` (vanilla Pd posts \"bad arguments\") is \
     not lowered in libpd / pdlang mode";
/// A `pointer` message (Pd: "bad arguments" without a pointer atom; pdlang has none).
pub(crate) const PD_ROUTE_POINTER_REFUSAL: &str =
    "a `pointer` message into a symbol `route` (pdlang has no pointer atoms; vanilla Pd posts \"bad arguments\") is \
     not lowered in libpd / pdlang mode";
/// A hash atom (hvcc mode's `symbol` hash) into a pd-mode `route`.
pub(crate) const PD_ROUTE_ATOM_REFUSAL: &str =
    "a message whose atoms Pd's `route` cannot type (a symbol hash) into a symbol `route` is not lowered in libpd / \
     pdlang mode";

/// `n`'s refusal of a message [`pd_route_types`] / [`pd_route_key`] refuses with `why`, coded `bad-argument` for the
/// two Pd answers with "bad arguments".
pub(super) fn pd_route_refusal(n: &Node, why: &'static str) -> Diag {
    let d = cerr::<Diag>(n, why);
    if why == PD_ROUTE_FLOAT_ARG_REFUSAL || why == PD_ROUTE_POINTER_REFUSAL {
        d.code(Code::BadArgument)
    } else {
        d
    }
}

/// A message into the right inlet of a one-argument symbol `route` (Pd's `symbolinlet_new` replaces the case) where
/// the box is hvcc's template: on the static schedule (the run-time queue lowers it, `symvals.rs` `PD_ROUTE1`).
pub(crate) const PD_ROUTE_SYM1_IN1_REFUSAL: &str =
    "a message into the right inlet of a one-argument symbol `route` (vanilla Pd's symbol inlet replaces the case) \
     is not lowered in libpd / pdlang mode";

/// Is synthetic node `node` (by `origin`, the expansion's node -> the user's box and class) part of a `route` with
/// one symbol case (Pd gives it a symbol inlet, which hvcc's template ends in an `__inlet_right` sink)?
pub(crate) fn is_sym_route1(
    p: &super::Patch,
    origin: &HashMap<usize, (usize, String)>,
    node: usize,
) -> bool {
    let Some((org, class)) = origin.get(&node) else {
        return false;
    };
    class == "route"
        && origin.iter().any(|(i, (o, _))| {
            o == org
                && p.node(NodeId::from_untyped(*i)).is_some_and(|x| {
                    x.name.starts_with(HV_SWITCH) && matches!(x.args.as_slice(), [Arg::Sym(_)])
                })
        })
}

/// `outlet_list` of `atoms` as the simulation spells it: an empty list is a bang, a list led by a float its atoms,
/// one symbol `symbol s` (Pd's `print` and every lowered consumer read a one-symbol list as that), and a longer list
/// led by a symbol `list` then its atoms.
fn pd_list_spelling<A: PdRouteAtom>(atoms: &[A]) -> Vec<A> {
    match atoms.first().map(|a| a.pd_kind()) {
        None => vec![A::pd_bang()],
        Some(PdKind::Sym(_)) if atoms.len() == 1 => vec![A::pd_sym("symbol"), atoms[0].clone()],
        Some(PdKind::Sym(_)) => {
            let mut v = vec![A::pd_sym("list")];
            v.extend_from_slice(atoms);
            v
        }
        _ => atoms.to_vec(),
    }
}

/// Pd's `route` with a symbol first argument (`cases`, the box's arguments) on `msg` (section comment above).
pub(crate) fn pd_route_types<A: PdRouteAtom>(
    cases: &[Arg],
    msg: &[A],
) -> Result<PdRoute<A>, &'static str> {
    let k = cases.len();
    let case = |name: &str| {
        cases
            .iter()
            .position(|a| matches!(a, Arg::Sym(s) if s == name))
    };
    if msg.iter().any(|a| a.pd_kind() == PdKind::Bad) {
        return Err(PD_ROUTE_ATOM_REFUSAL);
    }
    let Some(first) = msg.first() else {
        return Ok(PdRoute::Nothing);
    };
    // The message as `route_list` receives it: a list's atoms (the typed selectors become lists, Pd's
    // `pd_typedmess` and the default methods), or `route_anything` for any other selector.
    let atoms: Vec<A> = match first.pd_kind() {
        PdKind::Bang => Vec::new(),
        PdKind::Float => msg.to_vec(),
        PdKind::Sym(None) => return Ok(PdRoute::RunTimeSel),
        PdKind::Sym(Some("bang")) => Vec::new(),
        PdKind::Sym(Some("list")) => msg[1..].to_vec(),
        PdKind::Sym(Some("float")) => match msg.get(1) {
            None => vec![A::pd_zero()],
            Some(a) if a.pd_kind() == PdKind::Float => vec![a.clone()],
            Some(_) => return Err(PD_ROUTE_FLOAT_ARG_REFUSAL),
        },
        PdKind::Sym(Some("symbol")) => match msg.get(1) {
            Some(a) if matches!(a.pd_kind(), PdKind::Sym(_)) => vec![a.clone()],
            _ => vec![A::pd_sym("")],
        },
        PdKind::Sym(Some("pointer")) => return Err(PD_ROUTE_POINTER_REFUSAL),
        PdKind::Sym(Some(sel)) => {
            let rest = &msg[1..];
            return Ok(match case(sel) {
                // `outlet_anything` of a symbol-led rest is the rest as spelled; `outlet_list` of none a bang
                Some(i) if rest.is_empty() => PdRoute::Out(i, vec![A::pd_bang()]),
                Some(i) => PdRoute::Out(i, rest.to_vec()),
                None => PdRoute::Out(k, msg.to_vec()),
            });
        }
        PdKind::Bad => return Err(PD_ROUTE_ATOM_REFUSAL),
    };
    let hit = match atoms.as_slice() {
        // 2 or more atoms: `list` (`outlet_anything` when a symbol leads, else `outlet_list`: the atoms either way)
        [_, _, ..] => case("list").map(|i| (i, atoms.clone())),
        [] => case("bang").map(|i| (i, vec![A::pd_bang()])),
        [a] => match a.pd_kind() {
            PdKind::Float => case("float").map(|i| (i, vec![a.clone()])),
            PdKind::Sym(_) => case("symbol").map(|i| (i, vec![A::pd_sym("symbol"), a.clone()])),
            PdKind::Bang | PdKind::Bad => return Err(PD_ROUTE_ATOM_REFUSAL),
        },
    };
    Ok(match hit {
        Some((i, m)) => PdRoute::Out(i, m),
        None => PdRoute::Out(k, pd_list_spelling(&atoms)),
    })
}

/// What a one-case symbol `route` whose case is set at run time does with one message ([`pd_route_key`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PdRouteKey<A> {
    /// An empty message: nothing reaches `route`.
    Nothing,
    /// The selector is a run-time symbol: `route_anything` compares it with the case at run time.
    RunTimeSel,
    /// The case word the message is keyed by (its selector, or a list's type word), what the case outlet sends when
    /// the case is that word, and what the reject outlet sends otherwise.
    Keyed {
        key: String,
        hit: Vec<A>,
        rej: Vec<A>,
    },
}

/// A one-case symbol `route` on `msg` with its case unknown until run time (Pd's `symbolinlet_new` on the case,
/// `route_new`): `route_anything` keys a message by its selector, `route_list` a list by its type (`list` for 2 or
/// more atoms, `bang` for none, `float` or `symbol` for one). The two outcomes are [`pd_route_types`]'s with the key
/// as the one case and with no case.
pub(crate) fn pd_route_key<A: PdRouteAtom>(msg: &[A]) -> Result<PdRouteKey<A>, &'static str> {
    let key = match msg.first().map(|a| a.pd_kind()) {
        None => return Ok(PdRouteKey::Nothing),
        Some(PdKind::Sym(None)) => return Ok(PdRouteKey::RunTimeSel),
        Some(PdKind::Bad) => return Err(PD_ROUTE_ATOM_REFUSAL),
        Some(PdKind::Bang) => "bang",
        Some(PdKind::Float) if msg.len() > 1 => "list",
        Some(PdKind::Float) => "float",
        Some(PdKind::Sym(Some("list"))) => match &msg[1..] {
            [] => "bang",
            [_, _, ..] => "list",
            [a] => match a.pd_kind() {
                PdKind::Float => "float",
                PdKind::Sym(_) => "symbol",
                PdKind::Bang | PdKind::Bad => return Err(PD_ROUTE_ATOM_REFUSAL),
            },
        },
        // `bang`, `float` and `symbol` are keyed by their own word, as is any other selector
        Some(PdKind::Sym(Some(sel))) => sel,
    }
    .to_string();
    let only = |cases: &[Arg]| match pd_route_types(cases, msg)? {
        PdRoute::Out(0, m) => Ok(m),
        _ => Err("a one-case `route` outcome that is not an outlet's (internal)"),
    };
    let hit = only(&[Arg::Sym(key.clone())])?;
    let rej = only(&[])?;
    Ok(PdRouteKey::Keyed { key, hit, rej })
}

// ---- vanilla Pd's reading `array` subcommands ----
//
// Pd 0.56-5's `array` (pure-data f009fd8d src/x_array.c, the archive of docs/TOOLCHAIN.md): `arrayobj_new` makes
// `array define` (also `array d`, or `array` with no symbol first), `array size`, `array sum`, `array get`, `array set`,
// `array quantile`, `array random`, `array max` or `array min`. In libpd / pdlang mode pdlang lowers the ones that READ
// a table nothing writes (`array define` as a declaration, `size`, `sum`, `get`, `max`, `min`) on the run-time queue
// (qsim.rs `QSim::pd_array_q`); docs/DESIGN-control-runtime.md section 49. hvcc mode keeps the class refused.
// `array quantile` / `array random` walk the table's cells (`QSim::pd_array_walk_q`, section 55).

/// An `array` subcommand pdlang lowers in libpd / pdlang mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PdArrayOp {
    Define,
    Size,
    Sum,
    Get,
    Max,
    Min,
    /// `array set` (x_array.c:663-683), which writes its table at run time.
    Set,
    /// `array quantile` (x_array.c:687-715): a float into inlet 0 outputs the index of the
    /// weighted quantile; inlet 1 the onset, inlet 2 the count.
    Quantile,
    /// `array random` (x_array.c:717-756): a bang (or a float, which sets the onset first)
    /// draws a quantile with its own seeded state; `seed f` sets the state; inlet 1 the count.
    Random,
}

impl PdArrayOp {
    /// The subcommand as Pd spells it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            PdArrayOp::Define => "define",
            PdArrayOp::Size => "size",
            PdArrayOp::Sum => "sum",
            PdArrayOp::Get => "get",
            PdArrayOp::Max => "max",
            PdArrayOp::Min => "min",
            PdArrayOp::Set => "set",
            PdArrayOp::Quantile => "quantile",
            PdArrayOp::Random => "random",
        }
    }

    /// The walks over the points at a run-time value (`array quantile`, `array random`), built
    /// over the table's cells (a run-time-written table's, else a copy of the read-only one).
    pub(crate) fn is_walk(self) -> bool {
        matches!(self, PdArrayOp::Quantile | PdArrayOp::Random)
    }

    /// The range operations (`array_rangeop_new`: inlet 0 bang / float = onset, inlet 1 the count, inlet 2 the name).
    pub(crate) fn is_range(self) -> bool {
        matches!(
            self,
            PdArrayOp::Sum | PdArrayOp::Get | PdArrayOp::Max | PdArrayOp::Min
        )
    }
}

/// A built `array` box, resolved: its subcommand, its table's name, the creation onset and count (a range
/// operation's `x_onset` / `x_n`, 0 and -1 when absent) and the table's points as Pd holds them after the load.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PdArraySpec {
    pub(crate) op: PdArrayOp,
    pub(crate) table: String,
    pub(crate) onset: f32,
    pub(crate) count: f32,
    pub(crate) data: Vec<f32>,
}

/// Is `n` an `array` box?
pub(crate) fn is_pd_array_box(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name == "array"
}

/// The common tail of every `array` refusal.
pub(crate) const PD_ARRAY_NOT_LOWERED: &str = "is not lowered in libpd / pdlang mode";

/// `array set` writes a table at run time. `array set` is lowered; this is the
/// refusal of its one box shape that Pd itself does not build, a connection from its outlet.
pub(crate) const PD_ARRAY_SET_REFUSAL: &str =
    "`array set` with a connection from its outlet (Pd's `array set` has no outlet: Pd fails the connection and posts \
     an error) is not lowered in libpd / pdlang mode";
/// A message into a pd-mode `array quantile` / `array random` that Pd does not take (or posts an
/// error for): anything but a float into `quantile`'s inlet 0, a bang, a float or a constant `seed f` into `random`'s
/// inlet 0, a float into an onset or count inlet.
pub(crate) const PD_ARRAY_WALK_MSG_REFUSAL: &str = "a message other than a float into `array quantile`'s inlet 0, a bang, a \
     float or a constant `seed f` into `array random`'s inlet 0, or a float into an onset or count inlet";
/// A float into `array size` resizes its table. A constant one is lowered; this is
/// the refusal of a resize value that may not be a finite compile-time constant.
pub(crate) const PD_ARRAY_RESIZE_REFUSAL: &str =
    "a float into `array size` that may not be a finite compile-time constant (it resizes its table, \
     `garray_resize_long`; only a message box of one number into inlet 0 is lowered) is not lowered in libpd / \
     pdlang mode";
/// `array define -k` keeps contents Pd saved after the box, which pdlang does not read.
pub(crate) const PD_ARRAY_KEEP_REFUSAL: &str =
    "`array define -k` (the contents Pd saves after the box are not read by pdlang) is not lowered in libpd / pdlang \
     mode";
/// A connection from `array define`'s outlet (a bang outputs a pointer to its table).
pub(crate) const PD_ARRAY_POINTER_REFUSAL: &str =
    "a connection from `array define`'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / \
     pdlang mode";
/// A message into `array define` other than a bang (Pd forwards it to the table, which it may write).
pub(crate) const PD_ARRAY_DEFINE_MSG_REFUSAL: &str =
    "a message into `array define` other than a bang (Pd forwards it to its table, which it may write or resize) is \
     not lowered in libpd / pdlang mode";

/// The subcommand text of `n` for diagnostics (`define` for a box with no symbol first).
pub(crate) fn pd_array_sub_name(n: &Node) -> String {
    match n.args.first() {
        Some(Arg::Sym(s)) if s == "d" || s == "define" => "define".to_string(),
        Some(Arg::Sym(s)) => s.clone(),
        _ => "define".to_string(),
    }
}

/// A refusal naming `array <sub>`.
pub(crate) fn pd_array_refusal<T: From<Diag>>(n: &Node, why: &str) -> T {
    T::from(diag!(
        "`array {}` {} {}",
        pd_array_sub_name(n),
        why,
        PD_ARRAY_NOT_LOWERED
    ))
}

/// Pd's `(int) f` of a t_float as libpd's x86-64 build computes it (`cvttss2si`): the truncation inside the
/// int range, INT_MIN for NaN and every value outside it.
pub(crate) fn pd_cvtt_i32(f: f32) -> i32 {
    if (-2147483648.0..2147483648.0).contains(&f) {
        f as i32
    } else {
        i32::MIN
    }
}

/// `array_rangeop_getrange` (x_array.c:553-593) for a table of `len` points: the onset (`(int) x_onset`,
/// clamped to 0 .. len) and the item count (`x_n < 0`: the rest; else `(int) x_n`, cut at the end; a negative count
/// runs no item). Pd adds `nitem + arrayonset` in `int`; pdlang adds without overflow (a count within `len` of 2^31
/// would wrap there and read past the table, undefined in Pd), so such a count reads to the end.
pub fn pd_array_range(len: usize, onset: f32, count: f32) -> (usize, usize) {
    let n = len as i64;
    let o = (pd_cvtt_i32(onset) as i64).clamp(0, n);
    let k = if count < 0.0 {
        n - o
    } else {
        let k = pd_cvtt_i32(count) as i64;
        if k + o > n {
            n - o
        } else {
            k
        }
    };
    (o as usize, k.max(0) as usize)
}

/// `array_sum_bang` as libpd's `-ffast-math -O3` x_array.o computes it
/// (its disassembly): a double sum of the `k` points from `o`, output as a float. Up to 6
/// points: in order from 0.0. More: gcc's vector loop keeps two double lanes over groups of 4 points (lane 0 adds
/// points 0 + 2 of each group, lane 1 points 1 + 3; the first group's sum is added to 0.0, except when the group count
/// is 3 mod 4, where it is taken as it is), then lane 1 + lane 0, then the remaining 0-3 points in order.
pub fn pd_array_sum(d: &[f32], o: usize, k: usize) -> f32 {
    let x = &d[o..o + k];
    if k <= 6 {
        let mut s = 0.0f64;
        for v in x {
            s += *v as f64;
        }
        return s as f32;
    }
    let g = k / 4;
    let init = if g % 4 == 3 { -0.0f64 } else { 0.0f64 };
    let (mut a0, mut a1) = (init, init);
    for j in 0..g {
        a0 += x[4 * j] as f64 + x[4 * j + 2] as f64;
        a1 += x[4 * j + 1] as f64 + x[4 * j + 3] as f64;
    }
    let mut s = a1 + a0;
    for v in &x[4 * g..] {
        s += *v as f64;
    }
    s as f32
}

/// `array_max_bang` / `array_min_bang` (x_array.c:778-840) as libpd's x_array.o computes them: from
/// -1e30 (max) / 1e30 (min) and index -1, in order; the index moves on a strictly greater (smaller) point, the value
/// is `maxss` / `minss` of it. Returns (value, index) as the floats Pd outputs.
pub fn pd_array_extreme(d: &[f32], o: usize, k: usize, max: bool) -> (f32, f32) {
    let mut best: f32 = if max { -1e30 } else { 1e30 };
    let mut besti: i64 = -1;
    for (i, v) in d[o..o + k].iter().enumerate() {
        let v = *v;
        if max {
            if v > best {
                besti = (i + o) as i64;
            }
            best = if best > v { best } else { v };
        } else {
            if v < best {
                besti = (i + o) as i64;
            }
            best = if best < v { best } else { v };
        }
    }
    (best, besti as f32)
}

/// `array_quantile_float` (x_array.c:697-715) as libpd's `-ffast-math -O3` x_array.o
/// computes it (its disassembly, the same order as the C): the double sum, in order, of
/// the positive points of the `k` from `o` (a NaN point is not positive), times `(double) f`; then over the first
/// `k - 1` points, each positive point subtracted, the walk stops at the first `i` where the sum is below 0 (a NaN
/// sum never is). Returns `i` as the float Pd outputs: relative to the onset, `k - 1` when the walk does not stop, 0
/// for `k <= 1`.
pub fn pd_array_quantile(d: &[f32], o: usize, k: usize, f: f32) -> f32 {
    let x = &d[o..o + k];
    let mut sum = 0.0f64;
    for v in x {
        if *v > 0.0 {
            sum += *v as f64;
        }
    }
    sum *= f as f64;
    let mut i = 0usize;
    while i + 1 < k {
        if x[i] > 0.0 {
            sum -= x[i] as f64;
        }
        if sum < 0.0 {
            break;
        }
        i += 1;
    }
    i as f32
}

/// The `array random` boxes of `patch` in Pd's creation order (file order, a sub-patch's
/// contents where its `#N canvas` block is, as `random_boxes`).
pub(crate) fn pd_array_random_boxes(patch: &Patch) -> Vec<usize> {
    let mut v: Vec<(usize, usize)> = patch
        .nodes
        .iter()
        .filter(|n| {
            is_pd_array_box(n) && pd_array_sub(n).map(|(op, _)| op) == Ok(PdArrayOp::Random)
        })
        .map(|n| {
            (
                patch
                    .nesting
                    .get(&n.index)
                    .map(|x| x.1)
                    .unwrap_or(n.index.untyped()),
                n.index.untyped(),
            )
        })
        .collect();
    v.sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}

/// Is `n` an `array` box of subcommand `op` that names `table`?
fn names_table(n: &Node, table: &str) -> bool {
    n.args
        .iter()
        .any(|a| matches!(a, Arg::Sym(s) if s == table))
}

/// Pd's `atom_getfloat` of a binbuf atom (`strtod`, then a t_float); `None` when not finite.
fn pd_text_f32(text: &str) -> Option<f32> {
    let v: f64 = text.parse().ok()?;
    let f = v as f32;
    f.is_finite().then_some(f)
}

/// Why [`pd_array_points`] builds no table; each caller words its own refusal.
enum PdPointsErr<'a> {
    /// The SIZE atom is not a finite number.
    Size,
    /// More points than [`MAX_TABLE_LEN`].
    Len(u64),
    /// A kept `#A` value that is not a finite number.
    Value(&'a str),
}

/// The points vanilla Pd holds for an `#X array` of SIZE atom `size` and `#A` values `values` after loading the
/// patch: `graph_array` (`src/g_array.c`) makes `(int)SIZE` points, 100 when <= 0, and `garray_list` stores the values
/// from point 0, dropping those past the size; the rest stay 0.
fn pd_array_points<'a>(size: &str, values: &'a [String]) -> Result<Vec<f32>, PdPointsErr<'a>> {
    let size = pd_text_f32(size)
        .map(pd_cvtt_i32)
        .ok_or(PdPointsErr::Size)?;
    let k = if size <= 0 { 100 } else { size as u64 };
    if k > MAX_TABLE_LEN {
        return Err(PdPointsErr::Len(k));
    }
    let mut v = Vec::with_capacity(k as usize);
    for t in values.iter().take(k as usize) {
        v.push(pd_text_f32(t).ok_or(PdPointsErr::Value(t))?);
    }
    v.resize(k as usize, 0.0);
    Ok(v)
}

/// The subcommand of `array` box `n` and its arguments after it, or the refusal.
fn pd_array_sub(n: &Node) -> Result<(PdArrayOp, &[Arg]), Diag> {
    let (op, rest) = match n.args.first() {
        Some(Arg::Sym(s)) => {
            let op = match s.as_str() {
                "d" | "define" => PdArrayOp::Define,
                "size" => PdArrayOp::Size,
                "sum" => PdArrayOp::Sum,
                "get" => PdArrayOp::Get,
                "max" => PdArrayOp::Max,
                "min" => PdArrayOp::Min,
                "set" => PdArrayOp::Set,
                "quantile" => PdArrayOp::Quantile,
                "random" => PdArrayOp::Random,
                other => {
                    return Err(diag!(
                        "`array {}` (Pd: \"array {}: unknown function\", no object) {}",
                        other,
                        other,
                        PD_ARRAY_NOT_LOWERED
                    ))
                }
            };
            (op, &n.args[1..])
        }
        _ => (PdArrayOp::Define, &n.args[..]),
    };
    Ok((op, rest))
}

/// The table name, creation onset and count of `array` box `n` as Pd's constructors read its arguments
/// (`array_define_new`, `array_size_new`, `array_rangeop_new`), or the refusal of a shape pdlang does not build: a
/// `-s` / `-f` struct field, `-k`, no name, a `$` / quoted name, or an argument Pd ignores with a warning (its console
/// post would enter the trace; in libpd / pdlang mode `desugar::drop_extra_bus_words` drops such an argument first,
/// with a warning, when the box without it is one this function builds).
pub(crate) fn pd_array_args(n: &Node) -> Result<(PdArrayOp, String, f32, f32), Diag> {
    let (op, mut a) = pd_array_sub(n)?;
    let mut size = 100f32;
    if op == PdArrayOp::Define {
        while let Some(Arg::Sym(s)) = a.first() {
            if !s.starts_with('-') {
                break;
            }
            match s.as_str() {
                "-k" => return Err(PD_ARRAY_KEEP_REFUSAL.into()),
                "-yrange" | "-pix"
                    if matches!(a.get(1), Some(Arg::Num(_)))
                        && matches!(a.get(2), Some(Arg::Num(_))) =>
                {
                    a = &a[3..];
                }
                _ => {
                    return Err(pd_array_refusal(
                        n,
                        &format!("with the flag `{}` (Pd: \"unknown flag\")", s),
                    ))
                }
            }
        }
    } else if matches!(a.first(), Some(Arg::Sym(s)) if s.starts_with('-')) {
        return Err(pd_array_refusal(
            n,
            "with a flag (`-s` / `-f`: a struct's array field)",
        ));
    }
    let name = match a.first() {
        Some(Arg::Sym(s)) if plain_symbol(s) => s.clone(),
        Some(Arg::Sym(_)) => {
            return Err(pd_array_refusal(
                n,
                "whose table name holds a `$`, a quote or a backslash",
            ))
        }
        _ => {
            return Err(pd_array_refusal::<Diag>(
                n,
                if op == PdArrayOp::Define {
                    "with no table name (Pd names it `table<k>`, which no reader can name)"
                } else {
                    "with no table name (Pd's box then finds no table)"
                },
            )
            .code(Code::NoTableName))
        }
    };
    a = &a[1..];
    let mut nums = [0f32, -1f32];
    let max_nums = match op {
        PdArrayOp::Define => 1,
        PdArrayOp::Size => 0,
        _ => 2,
    };
    let mut k = 0;
    while k < max_nums {
        match a.first() {
            Some(Arg::Num(v)) => {
                if op == PdArrayOp::Define {
                    size = *v as f32;
                } else {
                    nums[k] = *v as f32;
                }
                a = &a[1..];
                k += 1;
            }
            _ => break,
        }
    }
    if !a.is_empty() {
        return Err(pd_array_refusal(
            n,
            "with an extra argument (Pd ignores it and posts a warning)",
        ));
    }
    let count = if op == PdArrayOp::Define {
        size
    } else {
        nums[1]
    };
    Ok((op, name, nums[0], count))
}

/// The table `name` as Pd holds it after loading the patch, read by `array` box `reader`, or the refusal:
/// exactly one `#X array` (Pd's size: `(int)SIZE`, 100 when <= 0; its `#A` values from point 0, the rest 0), `table
/// NAME [SIZE]` (`(int)SIZE` zeros, 100 when < 1 or absent) or `array define NAME [SIZE]` (the same rule) of the
/// patch, that nothing writes or addresses (a `tabwrite` / `tabwrite~` / `tabsend~` / `soundfiler` naming it, a
/// message box naming it, a `send` to it).
/// A table a control `tabwrite` / `array set` writes ([`pd_ctl_writer_table`]) is accepted
/// when `writable` (the reader is `array define`, `array size` or `array set`; every
/// `array` box, the range operations reading its cells); its contents are then the load-time ones the run-time cells
/// start from.
fn pd_array_data(
    patch: &Patch,
    reader: &Node,
    name: &str,
    writable: bool,
) -> Result<Vec<f32>, Diag> {
    pd_array_data_skip(patch, reader, name, writable, None)
}

/// [`pd_array_data`] that does not count node `skip` (the one `tabsend~` of a table [`pd_sendtab_init`] lists) as a
/// writer of the table.
fn pd_array_data_skip(
    patch: &Patch,
    reader: &Node,
    name: &str,
    writable: bool,
    skip: Option<usize>,
) -> Result<Vec<f32>, Diag> {
    let tref = |why: String| {
        Diag::from(pd_reader_refusal(
            reader,
            &format!("over table `{}`: {}", name, why),
        ))
    };
    for m in patch
        .nodes
        .iter()
        .filter(|m| Some(m.index.untyped()) != skip)
    {
        // A `tabwrite` a constant `set` points at the table writes it too.
        if pd_ctl_writes(patch, m, name) {
            if writable {
                continue;
            }
            return Err(tref(format!(
                "`{}` (node {}) may write it (a run-time `array {}` over a table written at run time is not built \
                 yet)",
                pd_writer_label(m),
                m.index,
                pd_array_sub_name(reader)
            )));
        }
        let writes = match m.kind {
            NodeKind::Object => {
                (matches!(
                    m.name.as_str(),
                    "tabwrite" | "tabwrite~" | "tabsend~" | "soundfiler"
                ) && names_table(m, name))
                    || (matches!(m.name.as_str(), "s" | "send")
                        && matches!(m.args.first(), Some(Arg::Sym(s)) if s == name)
                        // A send of a table a `const` writes writes its run-time cells too (`QStmt::Fill`).
                        && !((writable || skip.is_some()) && pd_table_send_writes_cells(patch, m, name)))
            }
            // A `set NAME` message re-targets a box; it writes nothing.
            NodeKind::Placeholder => m.name == "msg" && pd_msg_may_write(patch, m, name),
        };
        if writes {
            let e = tref(format!(
                "`{}` (node {}) may write it (a second writer, `tabwrite~` / `tabsend~` / `soundfiler` / a message or \
                 `send` to the table, of a table written at run time is not built yet)",
                m.name, m.index
            ))
            .code(Code::TableAccess);
            // A send the desugaring made of a message box's `;` part: the message box is the writer the user wrote.
            return Err(match patch.pd_send_parts.get(&m.index) {
                Some(&b) => e.send_part_of(m.index, b),
                None => e,
            });
        }
    }
    let mut found: Vec<Vec<f32>> = Vec::new();
    let cap = |k: u64| -> Result<(), Diag> {
        if k > MAX_TABLE_LEN {
            Err(diag!(
                "{} points is more than the {} pdlang lowers",
                k,
                MAX_TABLE_LEN
            )
            .code(Code::BadArgument))
        } else {
            Ok(())
        }
    };
    for a in &patch.arrays {
        if a.name != name {
            if a.name.split(' ').next() == Some(name) {
                return Err(tref(
                    "an `#X array` name with a space is not lowered".to_string(),
                ));
            }
            continue;
        }
        let v = pd_array_points(&a.size, &a.values).map_err(|e| match e {
            PdPointsErr::Size => tref(format!(
                "the `#X array` size `{}` is not a number Pd sizes",
                a.size
            ))
            .code(Code::BadArgument),
            PdPointsErr::Len(k) => tref(format!(
                "{} points is more than the {} pdlang lowers",
                k, MAX_TABLE_LEN
            ))
            .code(Code::BadArgument),
            PdPointsErr::Value(t) => tref(format!("the `#A` value `{}` is not a finite number", t))
                .code(Code::BadArgument),
        })?;
        found.push(v);
    }
    for t in &patch.nodes {
        if t.kind != NodeKind::Object {
            continue;
        }
        let size = if t.name == "table" {
            if !matches!(t.args.first(), Some(Arg::Sym(s)) if s == name) {
                continue;
            }
            match t.args.get(1..) {
                Some([]) | None => 0,
                Some([Arg::Num(f)]) => pd_cvtt_i32(*f as f32),
                Some(_) => {
                    return Err(tref(
                        "`table` takes NAME [SIZE] (other arguments are not lowered)".to_string(),
                    ))
                }
            }
        } else if is_pd_array_box(t) {
            match pd_array_args(t) {
                Ok((PdArrayOp::Define, tn, _, sz)) if tn == name => pd_cvtt_i32(sz),
                _ => continue,
            }
        } else {
            continue;
        };
        let k = if size < 1 { 100 } else { size as u64 };
        cap(k).map_err(|e| super::coded_as(tref(e.text().to_string()), &e))?;
        found.push(vec![0.0; k as usize]);
    }
    let data = match found.len() {
        1 => found.pop().unwrap_or_default(),
        0 => {
            return Err(tref(
                "no `#X array`, `table` or `array define` of that name in the patch (Pd: \"couldn't find named \
                 array\")"
                    .to_string(),
            )
            .code(Code::TableAccess))
        }
        k => {
            return Err(tref(format!(
                "{} tables have that name (Pd warns \"multiply defined\"; which one it finds is not modelled)",
                k
            )))
        }
    };
    // libpd / pdlang mode's control `tabread` reads Pd's contents too (`QSim::pd_tab_q`), not hvcc's
    // (`table_defs`).
    Ok(data)
}

/// The load-time contents (Pd's) of table `name` that libpd / pdlang mode's control `tabread`
/// box `reader` reads when nothing writes it at run time, or the refusal naming the reader (as [`pd_array_data`]).
pub(crate) fn pd_table_contents(
    patch: &Patch,
    reader: &Node,
    name: &str,
) -> Result<Vec<f32>, Diag> {
    pd_array_data(patch, reader, name, false)
}

/// Is table `name` written by no object (`tabwrite`, `array set`, `tabwrite~`, `tabsend~`, `soundfiler`),
/// so that only a list sent to its name (a `send` or a message box, the loadbang `garray_list` fold) fills it?
pub(crate) fn pd_table_list_written_only(patch: &Patch, name: &str) -> bool {
    !patch.nodes.iter().any(|m| {
        m.kind == NodeKind::Object
            && (pd_ctl_writes(patch, m, name)
                || (matches!(
                    m.name.as_str(),
                    "tabwrite" | "tabwrite~" | "tabsend~" | "soundfiler"
                ) && names_table(m, name)))
    })
}

/// May the source of edge `e` send only bangs (so the `array` box it feeds never sets its onset)?
pub(crate) fn pd_bang_only_src(patch: &Patch, e: &Edge) -> bool {
    let Some(s) = patch.node(e.src_node) else {
        return false;
    };
    match s.kind {
        NodeKind::Object => match s.name.as_str() {
            "loadbang" | "metro" | "bng" | "del" | "delay" => true,
            // A matching outlet of `select` sends a bang; the last one (the rejection outlet) passes its input.
            "sel" | "select" => e.src_outlet < OutletIdx::new(s.args.len()),
            "t" | "trigger" => matches!(
                s.args.get(e.src_outlet.index()),
                Some(Arg::Sym(a)) if a == "b" || a == "bang"
            ),
            _ => false,
        },
        NodeKind::Placeholder => s.name == "msg" && s.body.len() == 1 && s.body[0] == "bang",
    }
}

/// May a float reach the onset (inlet 0) of range operation `n`? Then the queue keeps `x_onset` in a cell.
/// `array set`'s onset is its float inlet 1 (`array_set_new`: `onsetin` 1, x_array.c:665-666); any
/// message into it.
pub(crate) fn pd_array_onset_dyn(patch: &Patch, n: &Node) -> bool {
    let op = pd_array_sub(n).map(|(op, _)| op);
    // A list into inlet 0 of `array quantile` / `array random` sets its onset / count too
    // (`obj_list` hands elements 1.. to the inlets after inlet 0): a float source into inlet 0 makes both run-time.
    let list0 = || {
        patch.edges.iter().any(|e| {
            e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && !pd_bang_only_src(patch, e)
        })
    };
    if op == Ok(PdArrayOp::Quantile) && list0() {
        return true;
    }
    // `array quantile`'s onset is its float inlet 1 too (`onsetin` 1, x_array.c:687-693).
    if op == Ok(PdArrayOp::Set) || op == Ok(PdArrayOp::Quantile) {
        return patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1));
    }
    patch.edges.iter().any(|e| {
        e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && !pd_bang_only_src(patch, e)
    })
}

/// Does a message reach the count (inlet 1) of range operation `n`? `array set` has no count
/// inlet (`nin` 0).
pub(crate) fn pd_array_count_dyn(patch: &Patch, n: &Node) -> bool {
    let op = pd_array_sub(n).map(|(op, _)| op);
    if op == Ok(PdArrayOp::Set) {
        return false;
    }
    // `array quantile`'s count is inlet 2; a list into inlet 0 of a walk sets it too.
    let k = if op == Ok(PdArrayOp::Quantile) { 2 } else { 1 };
    let walk = matches!(op, Ok(o) if o.is_walk());
    patch.edges.iter().any(|e| {
        e.dst_node == n.index
            && (e.dst_inlet == InletIdx::new(k)
                || (walk && e.dst_inlet == InletIdx::new(0) && !pd_bang_only_src(patch, e)))
    })
}

/// The most points of a table whose range operation takes a run-time count (its results are a
/// (len + 1)^2 constant table).
pub(crate) const PD_ARRAY_RANGE_MAX_LEN: usize = 255;

/// `array` box `n` resolved for libpd / pdlang mode, or the refusal naming its subcommand:
/// its arguments, its table (`pd_array_data`), its connections (into the name inlet other than the constant `symbol
/// NAME` re-targets [`pd_array_names`] builds; from `array define`'s pointer outlet; out of range), `array get` with a
/// run-time onset or count (its list length would vary), a run-time count over a table of more than
/// [`PD_ARRAY_RANGE_MAX_LEN`] points. A box's canvas does not matter: it runs at message time, between DSP ticks,
/// wherever it sits (a `block~` / `switch~` canvas keeps its region's checks). The spec is over the box's own table; every
/// table a re-target can point it at is checked the same way ([`pd_array_specs`]).
pub(crate) fn pd_array_spec(patch: &Patch, n: &Node) -> Result<PdArraySpec, Diag> {
    let mut specs = pd_array_specs(patch, n)?;
    Ok(specs.swap_remove(0))
}

/// The inlet and outlet counts of an `array` subcommand's box (x_array.c's constructors).
fn pd_array_io(op: PdArrayOp) -> (usize, usize) {
    match op {
        PdArrayOp::Define => (1, 1),
        PdArrayOp::Size => (2, 1),
        PdArrayOp::Max | PdArrayOp::Min => (3, 2),
        PdArrayOp::Set => (3, 0),
        // `array quantile`: f, onset, count, name; `array random`: draw, count, name.
        PdArrayOp::Quantile => (4, 1),
        _ => (3, 1),
    }
}

/// The table-name inlet of an `array` subcommand: its last inlet, Pd's `symbolinlet_new` on the box's name
/// (x_array.c:412, :547); `array define` has none.
pub(crate) fn pd_array_name_inlet(op: PdArrayOp) -> Option<InletIdx> {
    match op {
        PdArrayOp::Define => None,
        _ => Some(InletIdx::new(pd_array_io(op).0 - 1)),
    }
}

/// `array` box `n` resolved for libpd / pdlang mode over each table it can be pointed at ([`pd_array_names`]: its
/// own first), or the first refusal naming its subcommand (as [`pd_array_spec`]; each candidate table is checked as
/// the box's own would be). A name that reaches the box at run time ([`pd_array_name_rt`]) adds no table here: the
/// queue builds those once its id analysis exists ([`pd_array_specs_rt`]).
pub(crate) fn pd_array_specs(patch: &Patch, n: &Node) -> Result<Vec<PdArraySpec>, Diag> {
    pd_array_specs_rt(patch, n, &|_| false)
}

/// [`pd_array_specs`] over the declared tables `rt_ok` accepts too, when a name reaches the box at run time.
pub(crate) fn pd_array_specs_rt(
    patch: &Patch,
    n: &Node,
    rt_ok: &dyn Fn(&str) -> bool,
) -> Result<Vec<PdArraySpec>, Diag> {
    let (op, _, onset, count) = pd_array_args(n)?;
    let (n_in, n_out) = pd_array_io(op);
    for e in &patch.edges {
        if op == PdArrayOp::Set && e.src_node == n.index {
            return Err(PD_ARRAY_SET_REFUSAL.into());
        }
        if (e.dst_node == n.index && e.dst_inlet >= InletIdx::new(n_in))
            || (e.src_node == n.index && e.src_outlet >= OutletIdx::new(n_out))
        {
            return Err(pd_array_refusal(
                n,
                &format!(
                    "with a connection from node {} outlet {} to node {} inlet {}, out of its range ({} inlet(s), {} \
                     outlet(s))",
                    e.src_node, e.src_outlet, e.dst_node, e.dst_inlet, n_in, n_out
                ),
            ));
        }
        if op == PdArrayOp::Define && e.src_node == n.index {
            return Err(Diag::from(PD_ARRAY_POINTER_REFUSAL).code(Code::TableAccess));
        }
    }
    pd_array_names_rt(patch, n, rt_ok)?
        .0
        .into_iter()
        .map(|t| pd_array_spec_on(patch, n, op, t, onset, count))
        .collect()
}

/// [`pd_array_specs`] over one table, `table`: the box's own or one a `symbol` into its name inlet points it at.
fn pd_array_spec_on(
    patch: &Patch,
    n: &Node,
    op: PdArrayOp,
    table: String,
    onset: f32,
    count: f32,
) -> Result<PdArraySpec, Diag> {
    // The range operations read a table written at run time from its cells too.
    let writable = true;
    // A resizing `array size` names a signal object over its table first.
    if op == PdArrayOp::Size && pd_resizer_table(patch, n).is_some() {
        if let Some(w) = pd_resize_sig_refusal(patch, n, &table) {
            return Err(w.into());
        }
    }
    let data = pd_array_data(patch, n, &table, writable)?;
    // A table `array size` resizes at run time is held in cells too, and so is one a
    // host-loaded `soundfiler read -resize` sizes (its block).
    let written = patch
        .nodes
        .iter()
        .any(|m| pd_ctl_writes(patch, m, table.as_str()))
        || pd_resizer_tables(patch).contains(&table)
        || super::soundfiler::host_resized(patch, &table);
    if op == PdArrayOp::Set && data.len() > PD_MTAB_MAX_LEN {
        return Err(
            pd_array_refusal::<Diag>(n, &pd_mtab_cap_why(&table, data.len()))
                .code(Code::BadArgument),
        );
    }
    // A walk over a read-only table reads a copy of it in queue cells.
    if op.is_walk() && !written && data.len() > PD_MTAB_MAX_LEN {
        return Err(
            pd_array_refusal::<Diag>(n, &pd_mtab_cap_why(&table, data.len()))
                .code(Code::BadArgument),
        );
    }
    if op == PdArrayOp::Get && (pd_array_onset_dyn(patch, n) || pd_array_count_dyn(patch, n)) {
        return Err(pd_array_refusal(
            n,
            "with a run-time onset or count (a float into inlet 0 or 1: the length of its list then varies)",
        ));
    }
    // A table a host-loaded `soundfiler read -resize` sizes has its length only at run time: with a creation count
    // c >= 0 the list has one of the c + 1 lengths 0 ..= c (`QSim::pd_array_get_host_q`); with a negative count (the
    // rest of the table) its length is the table's, unbounded.
    if op == PdArrayOp::Get && super::soundfiler::host_resized(patch, &table) {
        let why = |w: String| {
            Err(pd_array_refusal(
                n,
                &format!(
                    "over table `{}`, whose length a host-loaded `soundfiler read -resize` sets at load, {}",
                    table, w
                ),
            ))
        };
        if count < 0.0 {
            return why(
                "with no count or a negative one (the list's length is then the table's run-time length)"
                    .to_string(),
            );
        }
        let c = pd_cvtt_i32(count).max(0) as usize;
        if c > PD_ARRAY_RANGE_MAX_LEN {
            return why(format!(
                "with a count of {} points (more than the {} pdlang lowers in one list)",
                c, PD_ARRAY_RANGE_MAX_LEN
            ));
        }
        if pd_cvtt_i32(onset).max(0) as usize + c >= 1 << 24 {
            return why(format!(
                "with an onset and count past 2^24 points (onset {}, count {})",
                onset, c
            ));
        }
        return Ok(PdArraySpec {
            op,
            table,
            onset,
            count,
            data,
        });
    }
    if op == PdArrayOp::Get {
        let (_, k) = pd_array_range(data.len(), onset, count);
        if k == 0 {
            return Err(pd_array_refusal(
                n,
                "over an empty range (Pd outputs an empty list)",
            ));
        }
        if written && k > PD_ARRAY_RANGE_MAX_LEN {
            return Err(pd_array_refusal(
                n,
                &format!(
                    "over table `{}`, written at run time, with a range of {} points (more than the {} pdlang \
                     lowers in one list)",
                    table, k, PD_ARRAY_RANGE_MAX_LEN
                ),
            ));
        }
    }
    // A table written at run time is read by a loop over its cells (no constant result table): no cap.
    if op.is_range()
        && !written
        && pd_array_count_dyn(patch, n)
        && data.len() > PD_ARRAY_RANGE_MAX_LEN
    {
        return Err(pd_array_refusal(
            n,
            &format!(
                "with a run-time count over a table of {} points (more than the {} pdlang lowers with one)",
                data.len(),
                PD_ARRAY_RANGE_MAX_LEN
            ),
        ));
    }
    Ok(PdArraySpec {
        op,
        table,
        onset,
        count,
        data,
    })
}

/// The first `array` box of `patch` pdlang does not lower in libpd / pdlang mode, with its refusal.
pub(crate) fn pd_array_shape_refusal(patch: &Patch) -> Option<(&Node, Diag)> {
    patch
        .nodes
        .iter()
        .filter(|n| is_pd_array_box(n))
        .find_map(|n| pd_array_spec(patch, n).err().map(|w| (n, w)))
}

// ---- a constant `symbol NAME` re-targets an `array` subcommand box ----
//
// Pd 0.56-5 (pure-data f009fd8d src/x_array.c): a named `array size` / `sum` / `get` / `set` / `quantile` / `random`
// / `max` / `min` box makes its last inlet a symbol inlet on its table name (`symbolinlet_new(&x->x_tc.tc_obj,
// &x->x_tc.tc_sym)`, :412 and :547; m_obj.c `symbolinlet_symbol` only stores the name, anything else is "inlet:
// expected 'symbol' but got ..."). Every operation looks the table up by that name (`array_client_getbuf`,
// :285-300) and, with no such table, posts "array: couldn't find named array" and does nothing. In libpd / pdlang mode
// the tables a box can be pointed at are its own and every table a `symbol NAME` in a message box wired to its name
// inlet names; a cell holds the current one and each operation dispatches on it (`QSim::pd_array_q`).
// docs/DESIGN-control-runtime.md section 60.

/// The tables libpd / pdlang-mode `array` box `n` can read or write: its own (first) and, in order, every other
/// table a `symbol NAME` message in a message box wired to its table-name inlet names (`array define`: its own only).
/// With a name that reaches the inlet at run time ([`pd_array_name_rt`]) every declared table is a candidate here (the
/// writers' view; the queue narrows them, [`pd_array_names_rt`]).
/// The refusal, naming the box, of a message box there that is not a list of messages, of a message there
/// other than `symbol NAME`, of a `symbol` with no argument or with an argument that is not one constant plain
/// symbol (or a `$k`), of one naming no table of the patch, or of a box with more than one table one of which `array
/// size` resizes at run time (not built).
pub(crate) fn pd_array_names(patch: &Patch, n: &Node) -> Result<Vec<String>, Diag> {
    pd_array_names_rt(patch, n, &|_| true).map(|(v, _)| v)
}

/// Does a name reach the table-name inlet of libpd / pdlang-mode `array` box `n` at run time: a connection into it
/// from an object other than a message box, or a message box's `symbol $k`? Its tables are then the declared tables
/// the queue's id analysis names ([`pd_array_names_rt`]).
pub(crate) fn pd_array_name_rt(patch: &Patch, n: &Node) -> bool {
    is_pd_array_box(n)
        && pd_array_names_rt(patch, n, &|_| false)
            .map(|(_, rt)| rt)
            .unwrap_or(false)
}

/// The table-name inlet of `array` box `n` when a name reaches it at run time ([`pd_array_name_rt`]).
pub(crate) fn pd_array_rt_name_inlet(patch: &Patch, n: &Node) -> Option<InletIdx> {
    if !pd_array_name_rt(patch, n) {
        return None;
    }
    pd_array_args(n)
        .ok()
        .and_then(|(op, _, _, _)| pd_array_name_inlet(op))
}

/// [`pd_array_names`] for a box a name reaches at run time: the tables box `n` can point at, and whether a name
/// reaches its table-name inlet at run time (an object other than a message box wired to it, or a message box's
/// `symbol $k`). With one, every declared table `rt_ok` accepts (the queue passes the tables its id analysis can name)
/// is a candidate after the constant ones.
pub(crate) fn pd_array_names_rt(
    patch: &Patch,
    n: &Node,
    rt_ok: &dyn Fn(&str) -> bool,
) -> Result<(Vec<String>, bool), Diag> {
    let (op, own, _, _) = pd_array_args(n)?;
    let mut out = vec![own];
    let mut rt = false;
    let Some(ni) = pd_array_name_inlet(op) else {
        return Ok((out, false));
    };
    let refuse = |why: String| Err(pd_array_refusal(n, &why));
    for e in patch
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == ni)
    {
        let src = patch.node(e.src_node);
        if !matches!(src, Some(s) if s.kind == NodeKind::Placeholder && s.name == "msg") {
            rt = true;
            continue;
        }
        let sp = src.and_then(|s| split_msg_in(patch.compat, s).ok());
        let Some(sp) = sp else {
            return refuse(format!(
                "with a connection from node {} into its table-name inlet {}, which is a message box that is not a \
                 list of messages",
                e.src_node, ni
            ));
        };
        for l in &sp.local {
            match l.as_slice() {
                [s, x] if s == "symbol" && pd_dollar_arg_tok(x) => rt = true,
                [s, x] if s == "symbol" && plain_symbol(x) && atom_float(patch.compat, x).is_none() => {
                    if !pd_table_defined(patch, x) {
                        return refuse(format!(
                            "with a `symbol` naming `{}`, no table of the patch, into its table-name inlet {} \
                             (message box node {}; Pd posts \"array: couldn't find named array '{}'\" on its next \
                             operation)",
                            x, ni, e.src_node, x
                        ));
                    }
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
                [s] if s == "symbol" => {
                    return refuse(format!(
                        "with a `symbol` with no argument into its table-name inlet {} (message box node {}; Pd \
                         then looks for a table of the empty name)",
                        ni, e.src_node
                    ))
                }
                [s, x, ..] if s == "symbol" && atom_float(patch.compat, x).is_some() => {
                    return refuse(format!(
                        "with a `symbol` whose first argument is a number into its table-name inlet {} (message box \
                         node {}; Pd reads it as the empty symbol, then looks for a table of the empty name)",
                        ni, e.src_node
                    ))
                }
                [s, ..] if s == "symbol" => {
                    return refuse(format!(
                        "with a `symbol` whose argument is not one constant plain symbol into its table-name inlet \
                         {} (message box node {})",
                        ni, e.src_node
                    ))
                }
                _ => {
                    return Err(pd_array_refusal::<Diag>(
                        n,
                        &format!(
                            "with a message other than `symbol NAME` into its table-name inlet {} (message box \
                             node {}; Pd: \"inlet: expected 'symbol' but got ...\")",
                            ni, e.src_node
                        ),
                    )
                    .code(Code::NoMethod))
                }
            }
        }
    }
    if rt {
        for t in pd_declared_tables(patch) {
            if rt_ok(&t) && !out.contains(&t) {
                out.push(t);
            }
        }
    }
    if out.len() > 1 {
        let rsz = pd_resizer_tables(patch);
        if let Some(t) = out.iter().find(|t| rsz.contains(*t)) {
            return refuse(format!(
                "re-targeted by a `symbol` over table `{}`, which `array size` resizes at run time (a re-targeted box \
                 over a resized table is not built)",
                t
            ));
        }
    }
    Ok((out, rt))
}

/// Is message box `m` a box of constant `symbol` messages (every local message starts with `symbol`, no remote part)
/// whose every connection goes into the table-name inlet of an `array` box? Such a box only re-targets those boxes
/// ([`pd_array_names`] reads its names) and writes no table.
fn pd_arrname_box(patch: &Patch, m: &Node) -> bool {
    if m.kind != NodeKind::Placeholder || m.name != "msg" {
        return false;
    }
    let Ok(sp) = split_msg_in(patch.compat, m) else {
        return false;
    };
    if !sp.remote.is_empty()
        || sp.local.is_empty()
        || !sp
            .local
            .iter()
            .all(|l| l.first().map(|t| t.as_str()) == Some("symbol"))
    {
        return false;
    }
    let mut outs = patch
        .edges
        .iter()
        .filter(|e| e.src_node == m.index)
        .peekable();
    outs.peek().is_some()
        && outs.all(|e| {
            patch
                .node(e.dst_node)
                .filter(|d| is_pd_array_box(d))
                .and_then(|d| pd_array_sub(d).ok())
                .and_then(|(op, _)| pd_array_name_inlet(op))
                == Some(e.dst_inlet)
        })
}

// ---- tables control objects write at run time ----
//
// In libpd / pdlang mode a table that a control `tabwrite NAME` (pure-data f009fd8d src/d_array.c:912-967) or `array
// set NAME` (src/x_array.c:663-683) writes is built as run-time queue state: a run of queue cells holding Pd's
// load-time contents, written by `tabwrite` / `array set` and read by a control `tabread` and `array size`
// (docs/DESIGN-control-runtime.md section 50). hvcc mode is unchanged.

/// The most points of a table written at run time (each point is one f32 word of the queue's state block).
pub(crate) const PD_MTAB_MAX_LEN: usize = 65536;

/// The cap's refusal reason.
pub(crate) fn pd_mtab_cap_why(name: &str, len: usize) -> String {
    format!(
        "over table `{}`: {} points is more than the {} a table written at run time may hold (one state word each)",
        name, len, PD_MTAB_MAX_LEN
    )
}

/// The table control box `n` writes at run time, if any: `tabwrite NAME` or `array set NAME...` (a plain
/// name; any other shape is refused by [`pd_mtab_init`] / [`pd_array_spec`]).
pub(crate) fn pd_ctl_writer_table(n: &Node) -> Option<&str> {
    if n.kind != NodeKind::Object {
        return None;
    }
    if n.name == "tabwrite" {
        return match n.args.first() {
            Some(Arg::Sym(s)) => Some(s.as_str()),
            _ => None,
        };
    }
    if is_pd_array_box(n) && matches!(n.args.first(), Some(Arg::Sym(s)) if s == "set") {
        return match n.args.get(1) {
            Some(Arg::Sym(s)) if !s.starts_with('-') => Some(s.as_str()),
            _ => None,
        };
    }
    None
}

// ---- a constant `set` re-targets a control table box ----
//
// Pd 0.56-5 (pure-data f009fd8d src/d_array.c): `tabread_set` (:823), `tabread4_set` (:891) and `tabwrite_set`
// (:946) only store the new name (`A_SYMBOL`); `tabread_float` (:804), `tabread4_float` (:855) and `tabwrite_float`
// (:924) look the table up by that name on every float (`pd_findbyclass`), posting "no such array" and doing nothing
// when there is none. In libpd / pdlang mode the tables a box can be pointed at are its own and every table a `set`
// in a message box wired to its inlet 0 names; a cell holds the current one and each float dispatches on it
// (`QSim::pd_tab_q`). docs/DESIGN-control-runtime.md section 57.

/// Is there a table (an `#X array`, a `table NAME` or an `array define NAME`) called `name` in the patch
/// (one Pd's `pd_findbyclass(name, garray_class)` can find)?
pub(crate) fn pd_table_defined(patch: &Patch, name: &str) -> bool {
    patch.arrays.iter().any(|a| a.name == name) || patch.nodes.iter().any(|t| {
        t.kind == NodeKind::Object
            && ((t.name == "table" && matches!(t.args.first(), Some(Arg::Sym(s)) if s == name))
                || (is_pd_array_box(t)
                    && matches!(pd_array_args(t), Ok((PdArrayOp::Define, tn, _, _)) if tn == name)))
    })
}

/// May message box `m` write table `name` (a body token is the name), other than
/// as the argument of a local `set NAME` message (which re-targets a table box and writes nothing) or of a box of
/// `symbol` messages into `array` name inlets ([`pd_arrname_box`], which re-target those boxes)?
fn pd_msg_may_write(patch: &Patch, m: &Node, name: &str) -> bool {
    if pd_arrname_box(patch, m) {
        return false;
    }
    let tok = m
        .body
        .iter()
        .any(|t| t == name || t.trim_start_matches(';') == name || t.trim_end_matches(',') == name);
    if !tok {
        return false;
    }
    match split_msg_in(patch.compat, m) {
        Ok(sp) if sp.remote.is_empty() => sp
            .local
            .iter()
            .any(|l| !(l.len() == 2 && l[0] == "set") && l.iter().any(|t| t == name)),
        _ => true,
    }
}

/// Is message box `m` a box of constant `set` messages (every local
/// message starts with `set`, no remote part) whose every connection goes into inlet 0 of a signal table object that
/// a `set` re-targets — a `tabread~` / `tabread4~` reader or a `tabwrite~` writer? Such a box
/// re-targets those objects ([`pd_tab_set_names`] reads its names) and sends them nothing else. A box may target a
/// mix (each edge checked), but every edge must reach a `set`-re-targeted signal object's inlet 0.
pub fn pd_sigset_box(patch: &Patch, m: &Node) -> bool {
    if m.kind != NodeKind::Placeholder || m.name != "msg" {
        return false;
    }
    let Ok(sp) = split_msg_in(patch.compat, m) else {
        return false;
    };
    if !sp.remote.is_empty()
        || sp.local.is_empty()
        || !sp
            .local
            .iter()
            .all(|l| l.first().map(|t| t.as_str()) == Some("set"))
    {
        return false;
    }
    let mut outs = patch
        .edges
        .iter()
        .filter(|e| e.src_node == m.index)
        .peekable();
    outs.peek().is_some()
        && outs.all(|e| {
            e.dst_inlet == InletIdx::new(0)
                && patch
                    .node(e.dst_node)
                    .map(|d| {
                        d.kind == NodeKind::Object
                            && matches!(d.name.as_str(), "tabread~" | "tabread4~" | "tabwrite~")
                    })
                    .unwrap_or(false)
        })
}

/// The tables a libpd / pdlang-mode control `tabread` / `tabread4` / `tabwrite` box `n` can
/// read or write: its own (first) and, in order, every other table a `set NAME` message in a message box wired to its
/// inlet 0 names. Empty when `n` names no table. The refusal, naming the box, of a `set` there with no argument, with
/// an argument that is not one constant plain symbol, naming no table of the patch (Pd posts "no such array" on the
/// next float), or of a box with more than one table one of which `array size` resizes at run time (not built).
pub fn pd_tab_set_names(patch: &Patch, n: &Node) -> Result<Vec<String>, Diag> {
    pd_tab_names_impl(patch, n, None, true).map(|(v, _)| v)
}

/// Is `t` a message-box argument `$k` (a run-time argument of the incoming message)?
fn pd_dollar_arg_tok(t: &str) -> bool {
    t.strip_prefix('$')
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) && d != "0")
}

/// Every table the patch declares (`#X array`, `table`, `array define`), sorted: the names Pd's `pd_findbyclass(name,
/// garray_class)` can find.
pub(crate) fn pd_declared_tables(patch: &Patch) -> Vec<String> {
    let mut v: Vec<String> = patch.arrays.iter().map(|a| a.name.clone()).collect();
    for t in &patch.nodes {
        if t.kind != NodeKind::Object {
            continue;
        }
        if t.name == "table" {
            if let Some(Arg::Sym(s)) = t.args.first() {
                v.push(s.clone());
            }
        } else if is_pd_array_box(t) {
            if let Ok((PdArrayOp::Define, tn, _, _)) = pd_array_args(t) {
                v.push(tn);
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

/// [`pd_tab_set_names`] for the control readers and the writer, which also take a `set $k` (a run-time table name):
/// the tables box `n` can point at, and whether a `set $k` message box is wired to its inlet 0. With one, every
/// declared table `rt_ok` accepts (the queue passes the tables its id analysis can name) is a candidate after the
/// constant ones. `resize_check` refuses a box with more than one table one of which `array size` resizes (the
/// queue's lowering is not built for it); a caller that only asks which tables the box may write passes `false`. The
/// signal readers call [`pd_tab_set_names`], which refuses a `set $k` as before.
pub fn pd_tab_set_names_rt(
    patch: &Patch,
    n: &Node,
    rt_ok: &dyn Fn(&str) -> bool,
    resize_check: bool,
) -> Result<(Vec<String>, bool), Diag> {
    pd_tab_names_impl(patch, n, Some(rt_ok), resize_check)
}

/// The shared body of [`pd_tab_set_names`] and [`pd_tab_set_names_rt`]. A libpd / pdlang-mode signal reader
/// (`tabread~` / `tabread4~`) also takes the constant `set` shapes that leave it with no array, as Pd's `arrayvec_set`
/// (src/d_array.c) runs them: a `set` with no argument (Pd unsets the name, no post), a `set` with a float argument
/// ("expected symbolic array name, got number instead", the name left empty) and a `set` naming no table of the patch
/// ("NAME: no such array" at the `set`). Each puts the empty name `""` (Pd's `&s_`) among the candidates, once, where
/// the first such `set` is: the queue's selector stores its index and the signal side reads 0 there while no array is
/// bound (`tabread_tilde_perform`). The control readers, `tabwrite` and `tabwrite~` keep their refusals of those shapes.
fn pd_tab_names_impl(
    patch: &Patch,
    n: &Node,
    rt_ok: Option<&dyn Fn(&str) -> bool>,
    resize_check: bool,
) -> Result<(Vec<String>, bool), Diag> {
    let own = match n.args.first() {
        Some(Arg::Sym(s)) => s.clone(),
        _ => return Ok((Vec::new(), false)),
    };
    let refuse = |why: String| Err(cerr(n, &pd_reader_refusal(n, &why)));
    let sig_reader = patch.compat.rules().table_model() == TableModel::Pd
        && n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "tabread~" | "tabread4~");
    let mut out = vec![own];
    let mut rt = false;
    let unset = |out: &mut Vec<String>| {
        if !out.iter().any(|t| t.is_empty()) {
            out.push(String::new());
        }
    };
    for e in patch
        .edges
        .iter()
        .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
    {
        let Some(s) = patch.node(e.src_node) else {
            continue;
        };
        if s.kind != NodeKind::Placeholder || s.name != "msg" {
            continue;
        }
        let Ok(sp) = split_msg_in(patch.compat, s) else {
            continue;
        };
        for l in &sp.local {
            if l.first().map(|t| t.as_str()) != Some("set") {
                continue;
            }
            match l.as_slice() {
                [_] if sig_reader => unset(&mut out),
                [_, x] if sig_reader && atom_float(patch.compat, x).is_some() => unset(&mut out),
                [_, x] if sig_reader && plain_symbol(x) && !pd_table_defined(patch, x) => {
                    unset(&mut out)
                }
                [_] => {
                    let why = format!(
                        "with a `set` with no argument (message box node {}; Pd: bad arguments for message `set`)",
                        s.index
                    );
                    return Err(cerr::<Diag>(n, &pd_reader_refusal(n, &why)).code(Code::BadArgument));
                }
                [_, x] if plain_symbol(x) && atom_float(patch.compat, x).is_none() => {
                    if !pd_table_defined(patch, x) {
                        return Err(cerr::<Diag>(
                            n,
                            &pd_reader_refusal(
                                n,
                                &format!(
                                    "with a `set` naming `{}`, no table of the patch (message box node {}; Pd posts \
                                     \"{}: no such array\" on its next float)",
                                    x, s.index, x
                                ),
                            ),
                        )
                        .code(Code::TableAccess));
                    }
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
                [_, x] if rt_ok.is_some() && pd_dollar_arg_tok(x) => rt = true,
                _ => {
                    return refuse(format!(
                        "with a `set` whose argument is not one constant plain symbol (message box node {})",
                        s.index
                    ))
                }
            }
        }
    }
    if let (true, Some(ok)) = (rt, rt_ok) {
        for t in pd_declared_tables(patch) {
            if ok(&t) && !out.contains(&t) {
                out.push(t);
            }
        }
    }
    if resize_check && out.len() > 1 {
        let rsz = pd_resizer_tables(patch);
        if let Some(t) = out.iter().find(|t| rsz.contains(*t)) {
            return refuse(format!(
                "re-targeted by a `set` over table `{}`, which `array size` resizes at run time (a re-targeted box \
                 over a resized table is not built)",
                t
            ));
        }
    }
    Ok((out, rt))
}

/// Does control box `m` write table `name` at run time: its own table ([`pd_ctl_writer_table`]) or, for a
/// `tabwrite`, one a constant `set` points it at ([`pd_tab_set_names`]); for an `array set`, one a constant `symbol`
/// into its name inlet points it at ([`pd_array_names`])?
pub(crate) fn pd_ctl_writes(patch: &Patch, m: &Node, name: &str) -> bool {
    pd_ctl_writer_table(m) == Some(name)
        || (m.kind == NodeKind::Object
            && m.name == "tabwrite"
            && pd_tab_set_names_rt(patch, m, &|_| true, false)
                .map(|(v, _)| v.iter().any(|t| t == name))
                .unwrap_or(false))
        || (pd_ctl_writer_table(m).is_some()
            && is_pd_array_box(m)
            && pd_array_names(patch, m)
                .map(|v| v.iter().any(|t| t == name))
                .unwrap_or(false))
}

/// A writer's label for diagnostics (`tabwrite`, `array set`).
pub(crate) fn pd_writer_label(n: &Node) -> String {
    if is_pd_array_box(n) {
        format!("array {}", pd_array_sub_name(n))
    } else {
        n.name.clone()
    }
}

/// A refusal naming reader / writer box `n` (`array <sub>` for an `array` box, else its class).
pub(crate) fn pd_reader_refusal(n: &Node, why: &str) -> String {
    if is_pd_array_box(n) {
        pd_array_refusal(n, why)
    } else {
        format!("`{}` {} {}", n.name, why, PD_ARRAY_NOT_LOWERED)
    }
}

/// The signal-rate and control classes that read a table by name and are not built over a table written
/// at run time. `tabread~` / `tabread4~` are built
/// (they read the table's queue cells, lower eval/tabsig.rs `mtab_buf`). `tabosc4~` /
/// `tabplay~` too. The control `tabread4` (it reads the cells, `QE::Cell4`). `tabreceive~`
/// is built too: it copies the table's current points each tick of its canvas from the cells (lower eval/tabsig.rs
/// `pd_tabrecv`). What is left are the second writers of a table a control object writes.
const PD_MTAB_UNBUILT_READERS: &[&str] = &["tabwrite~", "tabsend~", "soundfiler"];

/// Every table a control `tabwrite` / `array set` writes at run time in libpd / pdlang mode,
/// with its contents as Pd holds them after the load (`pd_array_data`: one `#X array` with its `#A` values, the rest
/// 0; `table NAME [SIZE]` / `array define NAME [SIZE]` zeros, 100 points when SIZE is absent or < 1), or the refusal
/// of the first shape that is not built, naming it: a `tabwrite` with no table name, a `$` / quoted name, an extra
/// argument, a connection out of its two inlets or from it; a table of more than
/// [`PD_MTAB_MAX_LEN`] points; a written table that a second writer (`tabwrite~` / `tabsend~` / `soundfiler`) also
/// writes (the signal readers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` / `tabreceive~` and the control
/// `tabread4` are built), or a message / `send` addresses other than the sends of a table a `const` writes
/// ([`pd_table_send_writes_cells`]). A table a `const` message box sends to ([`pd_const_tables`]) is listed too, its
/// send the writer. (`array set`'s own shape is `pd_array_spec`'s, checked before the queue is built.)
pub fn pd_mtab_init(patch: &Patch) -> Result<HashMap<String, Vec<f32>>, Diag> {
    let mut out: HashMap<String, Vec<f32>> = HashMap::new();
    // The tables `array size` resizes at run time, their constant sizes checked first.
    let rsz = pd_resize_lens(patch)?;
    for n in &patch.nodes {
        if n.kind != NodeKind::Object {
            continue;
        }
        let is_tw = n.name == "tabwrite";
        if is_tw {
            let refuse = |why: &str| Err(cerr(n, &pd_reader_refusal(n, why)));
            match n.args.as_slice() {
                [Arg::Sym(s)] if plain_symbol(s) => {}
                [Arg::Sym(_)] => {
                    return refuse("whose table name holds a `$`, a quote or a backslash");
                }
                [] => {
                    return refuse("with no table name (Pd's box then finds no table)")
                        .map_err(|e: Diag| e.code(Code::NoTableName))
                }
                _ => {
                    return refuse("with an argument other than one table name")
                        .map_err(|e: Diag| e.code(Code::NoTableName))
                }
            }
            for e in &patch.edges {
                if e.src_node == n.index {
                    return refuse(&format!(
                        "with a connection from its outlet {} (Pd's `tabwrite` has no outlet)",
                        e.src_outlet
                    ));
                }
                if e.dst_node == n.index && e.dst_inlet > InletIdx::new(1) {
                    return refuse(&format!(
                        "with a connection into its inlet {} (it has two)",
                        e.dst_inlet
                    ));
                }
            }
        }
        // A control `tabread` / `tabread4` / `tabwrite`'s `set` messages are checked here
        // (`pd_tab_set_names`); a `tabwrite` writes every table a `set` points it at.
        if matches!(n.name.as_str(), "tabread" | "tabread4") {
            pd_tab_set_names_rt(patch, n, &|_| true, false)?;
        }
        // An `array set` writes every table a constant `symbol` into its name inlet points it at.
        let names: Vec<String> = if let Some(reads) = super::soundfiler::HostRead::of(n) {
            // A host-loaded `soundfiler` writes each table its reads name, during `pdlang_init`.
            let mut v: Vec<String> = reads.into_iter().flat_map(|r| r.tables).collect();
            v.dedup();
            v
        } else if is_tw {
            pd_tab_set_names_rt(patch, n, &|_| true, false)?.0
        } else if is_pd_array_box(n) && pd_ctl_writer_table(n).is_some() {
            pd_array_names(patch, n).map_err(|w| cerr::<Diag>(n, w.text()))?
        } else {
            match pd_ctl_writer_table(n) {
                Some(t) => vec![t.to_string()],
                None => match pd_resizer_table(patch, n) {
                    Some(t) => vec![t],
                    None => continue,
                },
            }
        };
        for name in names {
            pd_mtab_add(patch, n, name, &rsz, &mut out)?;
        }
    }
    // A table a `const` message box sends to is written at run time too, by the send ([`pd_const_tables`]); one a
    // `tabsend~` writes is [`pd_sendtab_init`]'s.
    for name in pd_const_tables(patch) {
        if pd_tabsends(patch, &name).next().is_some() {
            continue;
        }
        let Some(s) = patch
            .nodes
            .iter()
            .find(|s| pd_const_sender(patch, s, &name))
        else {
            continue;
        };
        pd_mtab_add(patch, s, name, &rsz, &mut out)?;
    }
    Ok(out)
}

/// [`pd_mtab_init`]'s entry for table `name`, written at run time by box `n`.
fn pd_mtab_add(
    patch: &Patch,
    n: &Node,
    name: String,
    rsz: &HashMap<String, PdResize>,
    out: &mut HashMap<String, Vec<f32>>,
) -> Result<(), Diag> {
    {
        // The writer's canvas does not matter: a control write runs at message time, between DSP ticks, so a signal
        // reader sees the same points wherever the writer's box sits (in a sub-patch, an abstraction, beside a signal
        // sub-patch). A host-loaded `soundfiler` writes during `pdlang_init`, before any tick.
        if out.contains_key(&name) {
            return Ok(());
        }
        let data = pd_array_data(patch, n, &name, true)
            .map_err(|w| super::coded_as(cerr(n, w.text()), &w))?;
        // A table only a host-loaded `soundfiler` writes is a block of its own (the host writes its points; the queue
        // block holds none of them), up to the readers' limit.
        let host_only = super::soundfiler::HostRead::of(n).is_some()
            && !patch.nodes.iter().any(|w| {
                w.index != n.index
                    && (pd_ctl_writer_table(w) == Some(name.as_str())
                        || pd_resizer_table(patch, w).as_deref() == Some(name.as_str()))
            });
        let cap = if host_only {
            super::MAX_TABLE_LEN as usize
        } else {
            PD_MTAB_MAX_LEN
        };
        if data.len() > cap {
            return Err(cerr::<Diag>(
                n,
                &pd_reader_refusal(n, &pd_mtab_cap_why(&name, data.len())),
            )
            .code(Code::BadArgument));
        }
        // A resized table's cells hold its capacity (the largest size it can take); the
        // points past its load length start at 0. A signal reader over it reads its length cell; `pd_resize_lens`
        // refused every other signal object over it.
        let mut data = data;
        if let Some(r) = rsz.get(&name) {
            data.resize(r.cap(), 0.0);
        }
        if let Some(r) = patch.nodes.iter().find(|r| {
            r.kind == NodeKind::Object
                && PD_MTAB_UNBUILT_READERS.contains(&r.name.as_str())
                && names_table(r, &name)
        }) {
            return Err(cerr(
                r,
                &pd_reader_refusal(
                    r,
                    &format!(
                        "over table `{}`, which `{}` (node {}) writes at run time (over a table written at run time, \
                         a second writer `tabwrite~` / `tabsend~` / `soundfiler` is not built yet)",
                        name,
                        pd_writer_label(n),
                        n.index
                    ),
                ),
            ));
        }
        out.insert(name, data);
    }
    Ok(())
}

// ---- a table one `tabsend~` writes, read by a control `tabread` ----
//
// Pd 0.56-5 (src/d_array.c at f009fd8d, `tabsend_perform`): at each run of its canvas a `tabsend~` stores `n = min(N,
// points)` samples of its input into points 0 .. n - 1 (N the canvas's block length), a sample `PD_BIGORSMALL` flags as
// 0; the points from n on keep their values. A control `tabread` runs at message time, between DSP ticks, so it reads
// the points the sender stored at the last run of its canvas (the load-time points before the first). In libpd /
// pdlang mode such a table is queue cells, as a table a control object writes is ([`pd_mtab_init`]): the queue's
// `tabread` reads them, and the sender's lowering stores its samples there at each run of its canvas (its plan entry
// [`pd_mtab_send_key`]). docs/DESIGN-control-runtime.md, the last section.

/// The `tabsend~` boxes of the patch whose one argument is table `name`.
fn pd_tabsends<'a>(patch: &'a Patch, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
    patch.nodes.iter().filter(move |m| {
        m.kind == NodeKind::Object
            && m.name == "tabsend~"
            && matches!(m.args.as_slice(), [Arg::Sym(s)] if s == name)
    })
}

/// Does a control `tabread` name table `name` as its own table?
fn pd_tabread_names(patch: &Patch, name: &str) -> bool {
    patch.nodes.iter().any(|m| {
        m.kind == NodeKind::Object
            && m.name == "tabread"
            && matches!(m.args.as_slice(), [Arg::Sym(s)] if s == name)
    })
}

/// The node of the one `tabsend~` that writes table `name`, when a control `tabread` reads the table by its own
/// argument (libpd / pdlang mode): the table is then queue cells the sender stores into ([`pd_sendtab_init`] refused
/// every other writer). `None` for every other table, and for one that two `tabsend~` boxes name.
pub fn pd_sendtab_sender(patch: &Patch, name: &str) -> Option<usize> {
    if patch.compat.rules().table_model() == TableModel::Hvcc || !pd_tabread_names(patch, name) {
        return None;
    }
    let mut s = pd_tabsends(patch, name);
    match (s.next(), s.next()) {
        (Some(n), None) => Some(n.index.untyped()),
        _ => None,
    }
}

/// The key under which [`QueuePlan::mtabs`] lists `(key, the table's first cell, 0)` for the `tabsend~` `sender` that
/// stores into the cells of a table a control `tabread` reads ([`pd_sendtab_sender`]): the sender's lowering stores
/// its samples there. A Pd symbol holds no NUL byte, so the key names no table.
pub fn pd_mtab_send_key(sender: usize) -> String {
    format!("\u{0}tabsend~ {}", sender)
}

/// Every table that one `tabsend~` writes and a control `tabread` reads by its own argument (libpd / pdlang mode),
/// with its contents as Pd holds them after the load (as [`pd_mtab_init`]'s), or the refusal naming the first shape
/// that is not built: two `tabsend~` boxes of the table, a `tabsend~` beside another writer or addresser (a control
/// `tabwrite` / `array set`, which [`pd_mtab_init`] names first, a `tabwrite~`, a `soundfiler`, a message box or a
/// `send` to the table other than the sends of a table a `const` writes, [`pd_table_send_writes_cells`], which write the
/// cells at message time), a control `tabread4` over the table, or a table of more than [`PD_MTAB_MAX_LEN`] points. (The
/// `array` readers of such a table are refused by [`pd_array_spec`], the signal readers other than `tabreceive~` by
/// the lowering.)
pub fn pd_sendtab_init(patch: &Patch) -> Result<HashMap<String, Vec<f32>>, Diag> {
    let mut out: HashMap<String, Vec<f32>> = HashMap::new();
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return Ok(out);
    }
    for r in patch
        .nodes
        .iter()
        .filter(|r| r.kind == NodeKind::Object && r.name == "tabread")
    {
        let name = match r.args.as_slice() {
            [Arg::Sym(s)] => s.as_str(),
            _ => continue,
        };
        if out.contains_key(name) {
            continue;
        }
        let senders: Vec<&Node> = pd_tabsends(patch, name).collect();
        let Some(s) = senders.first() else {
            continue;
        };
        let refuse = |at: &Node, why: String| Err(cerr(at, &pd_reader_refusal(at, &why)));
        if let Some(t) = senders.get(1) {
            return refuse(
                r,
                format!(
                    "over table `{}`, which `tabsend~` (node {}) and `tabsend~` (node {}) both write (a table two \
                     `tabsend~` objects write is not built)",
                    name, s.index, t.index
                ),
            );
        }
        for m in patch.nodes.iter().filter(|m| m.index != s.index) {
            let other = match m.kind {
                NodeKind::Object => {
                    pd_ctl_writes(patch, m, name)
                        || (matches!(m.name.as_str(), "tabwrite~" | "soundfiler")
                            && names_table(m, name))
                        || (matches!(m.name.as_str(), "s" | "send")
                            && matches!(m.args.first(), Some(Arg::Sym(t)) if t == name)
                            // A send of a table a `const` writes is one more writer of the cells, at message time.
                            && !pd_table_send_writes_cells(patch, m, name))
                }
                NodeKind::Placeholder => m.name == "msg" && pd_msg_may_write(patch, m, name),
            };
            if other {
                let what = if m.kind == NodeKind::Placeholder {
                    "a message box".to_string()
                } else {
                    format!("`{}`", pd_writer_label(m))
                };
                return refuse(
                    r,
                    format!(
                        "over table `{}`, which `tabsend~` (node {}) writes at run time and {} (node {}) may write \
                         too (a table a `tabsend~` writes beside another writer is not built)",
                        name, s.index, what, m.index
                    ),
                );
            }
            if m.kind == NodeKind::Object && m.name == "tabread4" && names_table(m, name) {
                return refuse(
                    m,
                    format!(
                        "over table `{}`, which `tabsend~` (node {}) writes at run time (over such a table only a \
                         control `tabread` is built)",
                        name, s.index
                    ),
                );
            }
        }
        let data = pd_array_data_skip(patch, r, name, false, Some(s.index.untyped()))
            .map_err(|w| super::coded_as(cerr(r, w.text()), &w))?;
        if data.len() > PD_MTAB_MAX_LEN {
            let why = pd_mtab_cap_why(name, data.len());
            return Err(cerr::<Diag>(r, &pd_reader_refusal(r, &why)).code(Code::BadArgument));
        }
        out.insert(name.to_string(), data);
    }
    Ok(out)
}

// ---- Pd's `garray` method messages sent to a table's name ----
//
// Pd binds every `table` / `#X array` to its name, so a message sent there (a `;` part of a message box, `[s NAME]`,
// `[send NAME]`) runs the `garray` method of its selector at message time (`src/g_array.c` at f009fd8d ~1382-1426).
// `const [g]` (`garray_const` ~942) sets every point to `g` (0 with none); `normalize [f]` (`garray_normalize` ~1036)
// scales every point by `f / max |point|` ([`pd_garray_normalize`]; `f` a constant or a message-time `$1`, 1 for
// one of 0 or less). In libpd / pdlang mode a table that a
// `[const ...(` or `[normalize ...(` message box sends to ([`pd_const_tables`]) is run-time queue cells, as a table a
// control `tabwrite` writes ([`pd_mtab_init`]), and the queue runs the method on them when the message arrives
// (`QStmt::Fill`, `QStmt::Normalize`); every other selector into a table something reads is refused by name
// ([`pd_garray_method_refusal`]). A list is Pd's `garray_list`, above.

/// The selectors of the `garray` methods the queue runs on a table's run-time cells ([`pd_const_sender`]).
const PD_CELL_METHODS: &[&str] = &["const", "normalize"];

/// Is `n` a `[s NAME]` / `[send NAME]` of table `name` that a message box starting with `const` or `normalize` feeds
/// (its inlet 1 unconnected)? Such a send is one more writer of the table's run-time cells, in message order.
pub fn pd_const_sender(patch: &Patch, n: &Node, name: &str) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "s" | "send")
        && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
        && !patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet != InletIdx::new(0))
        && patch.edges.iter().any(|e| {
            e.dst_node == n.index
                && patch.node(e.src_node).is_some_and(|m| {
                    m.kind == NodeKind::Placeholder
                        && m.name == "msg"
                        && m.body
                            .first()
                            .is_some_and(|h| PD_CELL_METHODS.contains(&h.as_str()))
                })
        })
}

/// Pd's `garray_normalize` (`src/g_array.c` ~1036 at f009fd8d) on the points `pts`: a factor `f` of 0 or less is 1;
/// when the largest `|point|` (read as a double) is above 0, every point is multiplied by the double `f / max` and
/// stored back as a float; else the points stay.
pub fn pd_garray_normalize(pts: &mut [f32], f: f32) {
    let f = if f <= 0.0 { 1.0 } else { f };
    let maxv = pts.iter().fold(0.0f64, |m, v| {
        let v = f64::from(*v);
        let m = if v > m { v } else { m };
        if -v > m {
            -v
        } else {
            m
        }
    });
    if maxv > 0.0 {
        let r = f64::from(f) / maxv;
        for v in pts.iter_mut() {
            *v = (f64::from(*v) * r) as f32;
        }
    }
}

/// Is `n` a `[s NAME]` / `[send NAME]` of table `name` (its inlet 1 unconnected) that writes the table's run-time cells:
/// the table has a `const` send ([`pd_const_sender`]) and is no load-time fill ([`pd_loadfill_of`])? Every message such
/// a send carries is lowered at message time or refused by name (`QSim::pd_garray_method_q`), so it is no second writer.
pub fn pd_table_send_writes_cells(patch: &Patch, n: &Node, name: &str) -> bool {
    n.kind == NodeKind::Object
        && matches!(n.name.as_str(), "s" | "send")
        && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
        && !patch
            .edges
            .iter()
            .any(|e| e.dst_node == n.index && e.dst_inlet != InletIdx::new(0))
        && patch.nodes.iter().any(|s| pd_const_sender(patch, s, name))
        && pd_loadfill_of(patch, name).is_none()
}

/// The value table `name` holds from the first tick when the only messages sent to it are `const` from message
/// boxes fed by `[loadbang]` alone, through `[s NAME]` / `[send NAME]` boxes that all send the same value: `loadbang`
/// runs before the first DSP tick, so no reader sees the loaded points. `None` when no such send names the table or
/// one of them is anything else (a message that is not `const`, a second source, another sender).
pub fn pd_loadfill_of(patch: &Patch, name: &str) -> Option<f32> {
    let mut value: Option<f32> = None;
    for n in patch.nodes.iter().filter(|n| {
        n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "s" | "send")
            && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
    }) {
        let mut fed = false;
        for e in patch.edges.iter().filter(|e| e.dst_node == n.index) {
            let m = patch.node(e.src_node)?;
            let v = match m.body.as_slice() {
                [c] if c == "const" => 0.0,
                [c, a] if c == "const" => pd_text_f32(a)?,
                _ => return None,
            };
            if e.dst_inlet != InletIdx::new(0)
                || m.kind != NodeKind::Placeholder
                || m.name != "msg"
                || value.is_some_and(|w| w.to_bits() != v.to_bits())
            {
                return None;
            }
            let mut starts = false;
            for f in patch.edges.iter().filter(|f| f.dst_node == m.index) {
                let l = patch.node(f.src_node)?;
                if l.kind != NodeKind::Object
                    || l.name != "loadbang"
                    || f.dst_inlet != InletIdx::new(0)
                {
                    return None;
                }
                starts = true;
            }
            if !starts {
                return None;
            }
            value = Some(v);
            fed = true;
        }
        if !fed {
            return None;
        }
    }
    value
}

/// The tables (libpd / pdlang mode) that a `const` message box sends to ([`pd_const_sender`]) and something reads
/// ([`pd_table_read`]), other than a load-time fill ([`pd_loadfill_of`], whose table keeps its constant points): their
/// points are run-time queue cells that the `const` fills. Empty in hvcc mode.
pub fn pd_const_tables(patch: &Patch) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return out;
    }
    for n in &patch.nodes {
        let Some(Arg::Sym(name)) = n.args.first() else {
            continue;
        };
        if out.contains(name)
            || !pd_const_sender(patch, n, name)
            || !pd_table_defined(patch, name)
            || !pd_table_read(patch, name)
            || pd_loadfill_of(patch, name).is_some()
        {
            continue;
        }
        out.push(name.clone());
    }
    out
}

/// Does an object other than a writer or a send name table `name`: a control or signal reader (`tabread`,
/// `tabread4`, `tabread~`, `tabread4~`, `tabosc4~`, `tabplay~`, `tabreceive~`) or an `array` box (Pd's `array get`,
/// `array sum`, ... read it)?
pub(crate) fn pd_table_read(patch: &Patch, name: &str) -> bool {
    patch.nodes.iter().any(|m| {
        m.kind == NodeKind::Object
            && (matches!(
                m.name.as_str(),
                "tabread"
                    | "tabread4"
                    | "tabread~"
                    | "tabread4~"
                    | "tabosc4~"
                    | "tabplay~"
                    | "tabreceive~"
            ) || is_pd_array_box(m))
            && m.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
    })
}

/// The refusal of a `garray` method message other than a list or `const` (`normalize`, `sinesum`, `resize`, `read`,
/// ...) sent to table `name`, which something reads: Pd changes the table's points at message time, which is not
/// modelled.
pub(crate) fn pd_garray_method_refusal(sel: &str, name: &str) -> String {
    format!(
        "a `{}` message sent to table `{}` {} is not lowered in libpd / pdlang mode (a list and `const` are)",
        sel, name, PD_GARRAY_METHOD_WHY
    )
}

/// The refusal of a `normalize` sent to table `name` (which something reads) whose factor is not one float (a
/// constant or a run-time value): a symbol or a second atom.
pub(crate) fn pd_normalize_arg_refusal(name: &str) -> String {
    format!(
        "a `normalize` message sent to table `{}` {} with a factor other than one float (a symbol, a second atom) \
         is not lowered in libpd / pdlang mode",
        name, PD_GARRAY_METHOD_WHY
    )
}

/// The refusal of a `sinesum` / `cosinesum` (selector `sel`) of size `n` sent to table `name`, which something reads,
/// when `n` is no power of two: Pd rounds it down to `rounded` points and posts "rounding to `rounded` points" to the
/// console (`garray_dofo`, `src/g_array.c` ~969), a line the patch's print trace would hold.
pub(crate) fn pd_garray_round_refusal(sel: &str, name: &str, n: i64, rounded: i64) -> String {
    format!(
        "a `{}` message sent to table `{}` {} is not lowered in libpd / pdlang mode: its size {} is no power of two, so \
         Pd rounds it to {} points and posts \"rounding to {} points\" to the console",
        sel, name, PD_GARRAY_METHOD_WHY, n, rounded, rounded
    )
}

/// The size a `sinesum` / `cosinesum` whose atoms are `args` asks for, when it is no power of two and Pd rounds it
/// (`garray_dofo`: a float truncated to a long, 0 is 4096, then `1 << ilog2(n)`): `(n, rounded)`. `None` for a size
/// Pd keeps, a missing or non-constant size, or one past what `ilog2`'s `int` takes.
fn pd_dofo_rounding(args: &[Option<f32>]) -> Option<(i64, i64)> {
    let n = (*args.first()?)?;
    if !n.is_finite() || args.len() < 2 {
        return None;
    }
    let n = match n as i64 {
        0 => 4096,
        k => k,
    };
    if n > i64::from(i32::MAX) || (n > 0 && (n as u64).is_power_of_two()) {
        return None;
    }
    // Pd's `ilog2` is 0 for a size of 0 or less, so such a size rounds to 1 point.
    let rounded = if n <= 0 {
        1
    } else {
        1i64 << (63 - n.leading_zeros())
    };
    Some((n, rounded))
}

/// The refusal of `garray` method `sel` (atoms `args`, `None` for one that is no constant float) sent to table
/// `name`, which something reads: [`pd_garray_round_refusal`] for a `sinesum` / `cosinesum` whose size Pd rounds,
/// else [`pd_garray_method_refusal`].
pub(crate) fn pd_garray_refusal_of(sel: &str, name: &str, args: &[Option<f32>]) -> String {
    if matches!(sel, "sinesum" | "cosinesum") {
        if let Some((n, rounded)) = pd_dofo_rounding(args) {
            return pd_garray_round_refusal(sel, name, n, rounded);
        }
    }
    pd_garray_method_refusal(sel, name)
}

/// The part of every [`pd_garray_method_refusal`] that names the cause (the plan's diagnostic check finds it).
pub(crate) const PD_GARRAY_METHOD_WHY: &str =
    "(Pd's garray method changes the table's points at message time)";

/// The part of every [`pd_tabconst_runtime_refusal`] that names the cause.
pub(crate) const PD_TABCONST_RUNTIME_WHY: &str = "a `const` sent at run time to table";

/// The refusal of a `const` whose argument is not one constant float (a run-time value, a symbol, a second atom).
pub(crate) const PD_TABCONST_ARG_REFUSAL: &str =
    "a `const` sent to a table's name with an argument other than one constant float (a run-time value, a symbol, a \
     second atom) is not lowered in libpd / pdlang mode";

/// The refusal of a `const` that reaches a table whose points are not run-time cells, after the load (a table a
/// `tabsend~` writes and no control `tabread` reads, a table the `const` reaches from a box other than a message box
/// starting with `const`, a table `array size` resizes at run time).
pub(crate) fn pd_tabconst_runtime_refusal(name: &str) -> String {
    format!(
        "{} `{}` is not lowered in libpd / pdlang mode here (it is for a table a \
         `[const ...(` message box sends to through `[s NAME]` or a `;` part, a load-time table or one a control \
         `tabwrite` / `array set` or one `tabsend~` with a control `tabread` writes, not resized at run time)",
        PD_TABCONST_RUNTIME_WHY, name
    )
}

// ---- `array size` with a float resizes its table ----
//
// Pd 0.56-5 (pure-data f009fd8d src/x_array.c:425 `array_size_float`): a float into a named `array size` calls
// `garray_resize_long(y, f)` (src/g_array.c:1327): `n < 1` -> 1, the same size returns, else `array_resize` (:65)
// keeps the old points and zeroes the new ones from the old length up. In libpd / pdlang mode a table whose every
// resize value is a compile-time constant is held in cells sized to its capacity (the largest of its load length and
// those sizes) with its run-time length in one more cell (`QSim::pd_resize_q`); every control reader and writer runs
// once per length the table can take (`QSim::pd_by_len`). docs/DESIGN-control-runtime.md section 56. A signal
// `tabread~` / `tabread4~` / `tabosc4~` over it reads the length cell each sample (section 61).

/// The signal objects that read or write a table by name and are not built over a table resized at run time, each
/// with the reason ([`pd_resize_sig_refusal`]). `tabread~`, `tabread4~` and `tabosc4~` are built: they read the
/// table's length cell (docs/DESIGN-control-runtime.md section 61).
pub(crate) const PD_RESIZE_SIG_CLASSES: &[(&str, &str)] = &[
    (
        "tabplay~",
        "(a `tabplay~` over a table resized at run time is not built: its play end and its done bang follow the \
         table's current length, which is not modelled)",
    ),
    (
        "tabwrite~",
        "(a `tabwrite~` over a table resized at run time is not built: its recording is cut at the table's current \
         length, which is not modelled)",
    ),
    (
        "tabreceive~",
        "(a `tabreceive~` over a table resized at run time is not built: it copies the table's first `min(length, \
         64)` points each tick, and the length changes)",
    ),
    (
        "tabsend~",
        "(a `tabsend~` over a table resized at run time is not built: it writes the table's first `min(length, 64)` \
         points each tick, and the length changes)",
    ),
];

/// The reason a `tabosc4~` over a resized table is refused at a length Pd's `tabosc4_tilde_set` rejects.
pub(crate) const PD_RESIZE_TABOSC_LEN_WHY: &str =
    "(Pd's `tabosc4~` needs a power of 2 plus three points: at any other length it posts an error and outputs zeros)";

/// The reason a `tabosc4~` over a resized table is refused beside an object whose state Pd's DSP restart changes.
pub(crate) const PD_RESIZE_TABOSC_DSP_WHY: &str =
    "(Pd rebuilds its whole DSP chain when a table a `tabosc4~` reads is resized, `canvas_update_dsp`: that restarts a \
     re-blocked or switched sub-patch's buffers and bangs `pd-dsp-stopped` / `pd-dsp-started`, which is not modelled)";

/// The key under which [`QueuePlan::mtabs`] lists the length cell of table `name` when `array size` resizes it at
/// run time: `(key, cell, 1)`, after the table's own entry. A Pd symbol holds no NUL byte, so the key names no
/// table; a signal reader over the table finds its current length there.
pub fn pd_mtab_len_key(name: &str) -> String {
    format!("\u{0}len {}", name)
}

/// Does Pd's `tabosc4_tilde_set` accept a table of `p` points (`p - 3` a power of two)?
fn pd_tabosc_len_ok(p: u32) -> bool {
    p > 3 && (p - 3).is_power_of_two()
}

/// A table `array size` resizes at run time: the first resizing box, the load length and every length
/// it can take (sorted, distinct, the load length among them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PdResize {
    pub(crate) node: usize,
    pub(crate) load: usize,
    pub(crate) lens: Vec<u32>,
}

impl PdResize {
    /// The table's capacity: its largest length.
    pub(crate) fn cap(&self) -> usize {
        self.lens.iter().copied().max().unwrap_or(1) as usize
    }
}

/// The size `garray_resize_long` gives a table for the float `f` (finite): `(long) f` truncates toward
/// zero (x86-64 `cvttss2si`), then `n < 1` -> 1. A value beyond the i64 range is far above every cap: it saturates.
pub(crate) fn pd_resize_len(f: f32) -> u64 {
    let n = f as i64;
    if n < 1 {
        1
    } else {
        n as u64
    }
}

/// The table `array size` box `n` resizes at run time, if any: a plain-named `array size` with a
/// connection into inlet 0 from a source that may send something other than a bang.
pub(crate) fn pd_resizer_table(patch: &Patch, n: &Node) -> Option<String> {
    if !is_pd_array_box(n) {
        return None;
    }
    let (op, name, _, _) = pd_array_args(n).ok()?;
    if op != PdArrayOp::Size {
        return None;
    }
    patch
        .edges
        .iter()
        .any(|e| {
            e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && !pd_bang_only_src(patch, e)
        })
        .then_some(name)
}

/// Every table some `array size` resizes at run time.
pub(crate) fn pd_resizer_tables(patch: &Patch) -> std::collections::HashSet<String> {
    patch
        .nodes
        .iter()
        .filter_map(|n| pd_resizer_table(patch, n))
        .collect()
}

/// The constant float a message box `s` sends (one number, nothing else), if it is one.
fn pd_const_msg_float(s: &Node) -> Option<f32> {
    if s.kind != NodeKind::Placeholder || s.name != "msg" {
        return None;
    }
    match s.body.as_slice() {
        [t] => pd_text_f32(t),
        _ => None,
    }
}

/// The refusal of a signal object that reads or writes table `name`, which `array size` box `n` resizes at run
/// time, when its class is one [`PD_RESIZE_SIG_CLASSES`] lists.
fn pd_resize_sig_refusal(patch: &Patch, n: &Node, name: &str) -> Option<String> {
    let (s, why) = patch.nodes.iter().find_map(|s| {
        let c = PD_RESIZE_SIG_CLASSES
            .iter()
            .find(|(c, _)| s.kind == NodeKind::Object && *c == s.name && names_table(s, name))?;
        Some((s, c.1))
    })?;
    Some(pd_reader_refusal(
        s,
        &format!(
            "(node {}) over table `{}`, which `array size` (node {}) resizes at run time {}",
            s.index, name, n.index, why
        ),
    ))
}

/// The refusal of a `tabosc4~` over a table `r` resizes at run time, if any. Pd's `garray_resize_long` calls
/// `canvas_update_dsp` for a table a `tabosc4~` reads (`garray_usedindsp`, src/d_osc.c:531, src/g_array.c:1338): every
/// object's dsp method runs again. The lowered objects keep their state through that, except a re-blocked or
/// switched sub-patch (`vinlet_dsp` / `voutlet_dsp` reset their buffer positions, src/g_io.c) and the
/// `pd-dsp-stopped` / `pd-dsp-started` bangs (src/g_canvas.c:1477, :1488): a patch with `block~`, `switch~` or a
/// `receive` of those names is refused, naming it. A length Pd's `tabosc4~` rejects is refused too.
fn pd_resize_tabosc_refusal(patch: &Patch, name: &str, r: &PdResize) -> Option<String> {
    let s = patch
        .nodes
        .iter()
        .find(|s| s.kind == NodeKind::Object && s.name == "tabosc4~" && names_table(s, name))?;
    let head = format!(
        "(node {}) over table `{}`, which `array size` (node {}) resizes",
        s.index, name, r.node
    );
    if let Some(l) = r.lens.iter().find(|l| !pd_tabosc_len_ok(**l)) {
        return Some(cerr(
            s,
            &pd_reader_refusal(
                s,
                &format!("{} to {} points {}", head, l, PD_RESIZE_TABOSC_LEN_WHY),
            ),
        ));
    }
    let dsp = patch.nodes.iter().find(|m| {
        m.kind == NodeKind::Object
            && (matches!(m.name.as_str(), "block~" | "switch~")
                || (matches!(m.name.as_str(), "r" | "receive")
                    && m.args.iter().any(|a| {
                        matches!(a, Arg::Sym(t) if t == "pd-dsp-started" || t == "pd-dsp-stopped")
                    })))
    })?;
    Some(cerr(
        s,
        &pd_reader_refusal(
            s,
            &format!(
                "{} at run time, in a patch with `{}` (node {}) {}",
                head, dsp.name, dsp.index, PD_RESIZE_TABOSC_DSP_WHY
            ),
        ),
    ))
}

/// Every table `array size` resizes at run time in libpd / pdlang mode, with the lengths it
/// can take, or the refusal of the first shape not built, naming the resizing box: a source into its inlet 0 that is
/// neither bang-only nor a message box of one finite number ([`PD_ARRAY_RESIZE_REFUSAL`]), a capacity above
/// [`PD_MTAB_MAX_LEN`], or the table's own refusal ([`pd_array_spec`]'s).
pub(crate) fn pd_resize_lens(patch: &Patch) -> Result<HashMap<String, PdResize>, Diag> {
    let mut out: HashMap<String, PdResize> = HashMap::new();
    for n in &patch.nodes {
        let Some(name) = pd_resizer_table(patch, n) else {
            continue;
        };
        let mut sizes: Vec<u64> = Vec::new();
        if let Some(w) = pd_resize_sig_refusal(patch, n, &name) {
            return Err(cerr(n, &w));
        }
        for e in patch.edges.iter().filter(|e| {
            e.dst_node == n.index && e.dst_inlet == InletIdx::new(0) && !pd_bang_only_src(patch, e)
        }) {
            match patch.node(e.src_node).and_then(pd_const_msg_float) {
                Some(f) => sizes.push(pd_resize_len(f)),
                None => return Err(cerr(n, PD_ARRAY_RESIZE_REFUSAL)),
            }
        }
        let spec = pd_array_spec(patch, n).map_err(|w| super::coded_as(cerr(n, w.text()), &w))?;
        let r = out.entry(name.clone()).or_insert_with(|| PdResize {
            node: n.index.untyped(),
            load: spec.data.len(),
            lens: vec![spec.data.len() as u32],
        });
        for k in sizes {
            if k > PD_MTAB_MAX_LEN as u64 {
                return Err(cerr(
                    n,
                    &pd_array_refusal::<String>(
                        n,
                        &format!(
                            "resizing table `{}` to {} points (more than the {} a table resized at run time may \
                             hold, one state word each)",
                            name, k, PD_MTAB_MAX_LEN
                        ),
                    ),
                ));
            }
            r.lens.push(k as u32);
        }
        r.lens.sort_unstable();
        r.lens.dedup();
    }
    let mut names: Vec<&String> = out.keys().collect();
    names.sort_unstable_by_key(|t| out[*t].node);
    for t in names {
        if let Some(w) = pd_resize_tabosc_refusal(patch, t, &out[t]) {
            return Err(w.into());
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "arrname_tests.rs"]
mod arrname_tests;
#[cfg(test)]
#[path = "arrsize_tests.rs"]
mod arrsize_tests;
#[cfg(test)]
#[path = "arrsizesig_tests.rs"]
mod arrsizesig_tests;

#[cfg(test)]
#[path = "nestwrite_tests.rs"]
mod nestwrite_tests;
#[cfg(test)]
#[path = "sigset_tests.rs"]
mod sigset_tests;
#[cfg(test)]
#[path = "tabreceive_tests.rs"]
mod tabreceive_tests;
#[cfg(test)]
#[path = "tabsend_tests.rs"]
mod tabsend_tests;
#[cfg(test)]
#[path = "tabsendread_tests.rs"]
mod tabsendread_tests;
#[cfg(test)]
#[path = "tabset_tests.rs"]
mod tabset_tests;
#[cfg(test)]
#[path = "tabwset_tests.rs"]
mod tabwset_tests;
