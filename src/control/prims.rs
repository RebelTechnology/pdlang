//! hvcc's control primitives: value / routing objects, `__symhash`, control tables, `__list`, message hashes.

use super::*;

// ---- cycle 43 (w2-ctlvalue): value / routing / conversion objects --------
//
// docs/DESIGN-control-runtime.md section 11; hvcc quotes in
// harness/evidence/ctlvalue-cycle43/hvcc_C_quotes.txt. Every Pd class below is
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
/// Cycle 44: hvcc's `__list` (`libs/pd/list.pd` -> `@hv_obj __list \$1`,
/// `HvControlList.c`); its one arg is the `hvListType` name.
pub(super) const HV_LIST: &str = "@hv __list";
/// Cycle 52: a `symbol <word>` that only ever feeds `list store` messages (symhash_ok):
/// hvcc's `__var` initialised with `cVar_init_s` (HV_MSG_HASH), banged.
pub(super) const HV_SYMHASH: &str = "@hv __symhash";
/// Cycle 52: the in-simulation spelling of HV_SYMHASH's output, a HASH atom (never printed:
/// only `list store` `send` may consume it). `<tag><symbol node>:<word>`.
pub(super) const HASH_TAG: &str = "\u{1}hvhash:";

/// Cycle 52: a hash atom's (symbol node, word), if `a` is one.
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

/// Cycle 52: the refusal a hash atom gives anywhere but a `list store` `send` name.
pub(super) fn hash_refusal(node: usize) -> String {
    format!(
        "control: `symbol` (node {}): {}",
        node, SYMBOL_HASH_ARG_REFUSAL
    )
}

/// Cycle 52: a `symbol <word>` (plain word, no inlet-1 edge) whose every outgoing edge goes to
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
            .any(|e| e.dst_node == n.index && e.dst_inlet != 0)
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
        e.src_outlet == 0
            && e.dst_inlet == 0
            && m.kind == NodeKind::Placeholder
            && m.name == "msg"
            && !is_seq_msg(m)
            && !mouts.is_empty()
            && mouts.iter().all(|x| {
                x.dst_inlet == 0 && patch.node(x.dst_node).map(is_list_store).unwrap_or(false)
            })
    })
}

/// Cycle 52: rewrite every symhash_ok `symbol` to HV_SYMHASH (the same node index).
pub(super) fn symhash_rewrite(mut p: Patch) -> Patch {
    let ok: Vec<usize> = p
        .nodes
        .iter()
        .filter(|n| symhash_ok(&p, n))
        .map(|n| n.index)
        .collect();
    for n in p.nodes.iter_mut().filter(|n| ok.contains(&n.index)) {
        n.name = HV_SYMHASH.to_string();
    }
    p
}
/// Cycle 47: hvcc's `__random` (HvControlRandom.c), from libs/pd/random.pd's
/// `pd @hv_obj random`.
pub(super) const HV_RANDOM: &str = "@hv __random";
/// Cycle 116 (w1-pdrandom, D2): a user `random` under `-fcompat=libpd` / `pdlang`, Pd's object as one primitive
/// (x_misc.c:42-99, [`pd_random_step`]): inlet 0 bang / float / `seed f`, inlet 1 the range; arg 0 = the creation
/// arg (`x_f`). Never built in hvcc mode.
pub(super) const PD_RANDOM: &str = "@hv __pd_random";
/// Cycle 127 (w1-pdmtof, D2): a user `mtof` / `ftom` / `dbtopow` / `dbtorms` / `powtodb` / `rmstodb` under
/// `-fcompat=libpd` / `pdlang`, Pd 0.56-5's x_acoustics function as one control unop primitive
/// ([`super::UnOp::PdMtof`] ..., [`super::pd_acoustic`]). Never built in hvcc mode. Named like the `@hv_obj log2`
/// unop (a name no `.pd` box can spell: it holds a space), not `@hv ...`: every path lowers it as a control unop.
pub(super) const PD_MTOF: &str = "@pd mtof";
pub(super) const PD_FTOM: &str = "@pd ftom";
pub(super) const PD_DBTOPOW: &str = "@pd dbtopow";
pub(super) const PD_DBTORMS: &str = "@pd dbtorms";
pub(super) const PD_POWTODB: &str = "@pd powtodb";
pub(super) const PD_RMSTODB: &str = "@pd rmstodb";
/// Cycle 117 (w2-pdmetro, D2): a `timer` under `-fcompat=libpd` / `pdlang` on the run-time queue, Pd's object as one
/// primitive (`x_time.c:350-405`, [`super::pd_timer_value`]): inlet 0 `timer_bang`, inlet 1 `timer_bang2`.
pub(super) const PD_TIMER: &str = "@hv __pd_timer";
/// Cycle 137 (w1-pdline, D2): a control `line` under `-fcompat=libpd` / `pdlang` on the run-time queue, Pd's object as
/// one primitive (`x_time.c`, [`super::pd_line_text`]): inlet 0 `line_float` / `stop` / `set`, inlet 1 `line_ft1`,
/// inlet 2 the grain, inlet 3 `line_tick` (its `__delay` clock).
pub(super) const PD_LINE: &str = "@hv __pd_line";
/// Cycle 50 (B19 step 13): hvcc's `__tabread` / `__tabwrite` (HvControlTabread.c /
/// HvControlTabwrite.c) from libs/pd/tabread.pd / tabwrite.pd, and the length source
/// standing for tabread.pd's `symbol $1` -> `table $1 length` -> `system` chain (it always
/// names the creation-arg table and outputs `(float) hTable_getLength`); arg 0 = table name.
pub(super) const HV_TABREAD: &str = "@hv __tabread";
pub(super) const HV_TABWRITE: &str = "@hv __tabwrite";
pub(super) const HV_TABLEN: &str = "@hv __tablen";
/// Cycle 50: the largest control table pdlang lowers (floats); hvcc has no bound.
pub const MAX_TABLE_LEN: u64 = 1 << 20;

/// Cycle 50 (B19 step 13): one control table as hvcc builds it (quotes
/// `harness/evidence/tables-cycle50/hvcc_quotes.txt` [P1]-[P8] [R1]-[R6] [C1]-[C5]): a `table NAME
/// [SIZE [@hv_table]]` object or an `#X array` record. `init` holds exactly `len` binary32
/// values: the `#A` values as hvcc's C literals (`{float(v)}f`), zero-padded to `len` (hvcc's
/// `hTable_init` / `hTable_initWithData` zero the buffer first). Under HV_SIMD_NONE (every oracle
/// column) `hTable_getSize` == `hTable_getLength` == `len`.
#[derive(Clone, Debug, PartialEq)]
pub struct TableDef {
    pub name: String,
    pub len: u32,
    pub init: Vec<f32>,
    /// `@hv_table` (hvcc's host API exposes it; pdlang does not, this cycle).
    pub is_extern: bool,
}

/// Cycle 50: the diagnostic prefix of a table shape pdlang refuses (hvcc's own verdict is named
/// after it where hvcc rejects the shape too).
pub(super) const TABLE_REFUSAL: &str = "control table";

/// Cycle 50: does `patch` use control tables (a `tabread` / `tabwrite` box or an `#X array`
/// record)? Only such a patch has its table declarations checked and stored (docs/STATE-ABI.md 4s).
pub fn uses_control_tables(patch: &Patch) -> bool {
    !patch.arrays.is_empty() || patch.nodes.iter().any(is_table_obj)
}

pub(super) fn is_table_obj(n: &Node) -> bool {
    n.kind == NodeKind::Object && matches!(n.name.as_str(), "tabread" | "tabwrite")
}

/// The table a `tabread` / `tabwrite` names (hvcc: `args["table"].split(" ")[0]`, after
/// `HeavyObject` cut a `NAME @hv_table` atom to NAME, [P7] [R2] [R3]); `None` when it has no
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

/// Cycle 50: every control table of `patch` (the `#X array` records first, in file order, then
/// the `table` objects in node order), as hvcc builds them; a shape hvcc rejects, or one whose
/// hvcc reading is not verified, is refused (positioned, naming the cause).
pub fn table_defs(patch: &Patch) -> Result<Vec<TableDef>, String> {
    let mut defs: Vec<TableDef> = Vec::new();
    let mut add = |d: TableDef, at: &str| -> Result<(), String> {
        if d.is_extern
            && !d
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!(
                "{}: {} `{}`: an `@hv_table` name may only hold letters, digits and `_` \
                 (HLangTable: \"Table names may only contain alphanumeric characters or \
                 underscore\"); {}",
                at, TABLE_REFUSAL, d.name, HVCC_REJECTS
            ));
        }
        if d.len as u64 > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                at, TABLE_REFUSAL, d.name, d.len, MAX_TABLE_LEN
            ));
        }
        if defs.iter().any(|e| e.name == d.name) {
            return Err(format!(
                "{}: {} `{}`: a second table of the same name (tables are one public namespace; \
                 hv2ir LocalVars.register_object raises \"already exists, and the new object is \
                 static or unique\"); {}",
                at, TABLE_REFUSAL, d.name, HVCC_REJECTS
            ));
        }
        defs.push(d);
        Ok(())
    };
    for a in &patch.arrays {
        let mut parts = a.name.split(' ');
        let name = parts.next().unwrap_or("").to_string();
        let is_extern = parts.next() == Some("@hv_table");
        let declared = array_size(&a.size).ok_or_else(|| {
            format!(
                "{}: {} `{}`: the `#X array` size `{}` is not a non-negative number",
                a.at, TABLE_REFUSAL, name, a.size
            )
        })?;
        if name.is_empty() || a.name.split(' ').count() > 2 || (!is_extern && a.name.contains(' '))
        {
            return Err(format!(
                "{}: {} `{}`: an `#X array` name with a space (other than ` @hv_table`) is not \
                 supported",
                a.at, TABLE_REFUSAL, a.name
            ));
        }
        let mut init = Vec::with_capacity(a.values.len());
        for v in &a.values {
            let x: f64 = v.parse().unwrap_or(f64::NAN);
            if !x.is_finite() {
                return Err(format!(
                    "{}: {} `{}`: the `#A` value `{}` is not finite (hvcc writes `{{float(v)}}f` into \
                     its C, which does not compile)",
                    a.at, TABLE_REFUSAL, name, v
                ));
            }
            init.push(c_float_literal(x));
        }
        // B59 (cycle 51, gui-cycle51/hvcc_quotes.txt [B1] [B4]): finalize_array, when it runs,
        // sets size = max(declared, n) but EXTENDS the values by `max(declared, n) - declared`
        // zeros (not up to the size); HLangTable then sets the length to the NUMBER OF VALUES when
        // there are any, else keeps the size. declared 3 + 4 values -> [v v v v 0] length 5;
        // declared 5 + 2 values -> [v v] length 2; no values -> declared zeros.
        let n = init.len() as u64;
        if a.finalized && declared != n {
            let extra = declared.max(n) - declared;
            if n + extra > MAX_TABLE_LEN {
                return Err(format!(
                    "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                    a.at,
                    TABLE_REFUSAL,
                    name,
                    n + extra,
                    MAX_TABLE_LEN
                ));
            }
            init.resize((n + extra) as usize, 0.0);
        }
        let len = if init.is_empty() {
            declared
        } else {
            init.len() as u64
        };
        if len > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                a.at, TABLE_REFUSAL, name, len, MAX_TABLE_LEN
            ));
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
                return Err(format!(
                    "{}: {} `{}`: a `table` name with a space is not supported",
                    at, TABLE_REFUSAL, s
                ))
            }
            Some(Arg::Num(_)) => {
                return Err(format!(
                    "{}: {}: a numeric `table` name is not supported (hvcc's reading not verified)",
                    at, TABLE_REFUSAL
                ))
            }
            // A nameless `table` keeps its pre-cycle-50 refusal (B50: \"except as an
            // unconnected box with a name\"; pd2hv: ERROR_MISSING_REQUIRED_ARGUMENT).
            None => continue,
        };
        // PdTableObject [P6]: size = int(arg 1), 0 when absent; extern iff arg 2 == @hv_table.
        let len = match n.args.get(1) {
            None => 0u64,
            Some(Arg::Num(v)) if v.is_finite() && *v >= 0.0 && v.fract() == 0.0 => *v as u64,
            Some(_) => {
                return Err(format!(
                    "{}: {} `{}`: a `table` size that is not a non-negative integer is not \
                     supported (hvcc's `int()` reading not verified)",
                    at, TABLE_REFUSAL, name
                ))
            }
        };
        let is_extern = match n.args.get(2) {
            None => false,
            Some(Arg::Sym(s)) if s == "@hv_table" && n.args.len() == 3 => true,
            Some(_) => {
                return Err(format!(
                "{}: {} `{}`: `table` takes NAME [SIZE [@hv_table]] (other args are not verified)",
                at, TABLE_REFUSAL, name
            ))
            }
        };
        if len > MAX_TABLE_LEN {
            return Err(format!(
                "{}: {} `{}`: {} floats is more than the {} pdlang lowers",
                at, TABLE_REFUSAL, name, len, MAX_TABLE_LEN
            ));
        }
        add(
            TableDef {
                name,
                len: len as u32,
                init: vec![0.0; len as usize],
                is_extern,
            },
            &at,
        )?;
    }
    Ok(defs)
}

/// Cycle 50: does the `tabread` / `tabwrite` `n` name a table of `defs` with at least one
/// element? (One that does not keeps its pre-cycle-50 refusal, B26; hvcc rejects a missing
/// table too: "Cannot find table named ...".)
pub(super) fn table_resolves(n: &Node, defs: &[TableDef]) -> bool {
    match table_ref(n) {
        Some(t) => defs.iter().any(|d| d.name == t && d.len > 0),
        None => false,
    }
}

// ---- cycle 122 (w3-tablelist, D2 library cause 4): a list sent to a table's name ----
//
// Pd binds every `table` / `#X array` to its name; `garray_list` (g_array.c, `class_addlist`) writes a list sent
// there: the first atom is the start index (`int firstindex = atom_getfloat(argv)`), the rest go in from it, a
// negative start drops that many values, the end of the array clips. hvcc's `table` has no receiver (pd2hv
// PdTableObject: a `table` IR object with no name binding), so in hvcc mode such a send reaches nothing (unchanged).

/// Cycle 122: a list sent at run time to a table's name, refused in libpd / pdlang mode.
pub const PD_TABLIST_RUNTIME_REFUSAL: &str =
    "a list sent to a table's name at run time or with a run-time value \
     (Pd's garray_list) is not supported in libpd / pdlang mode (only a list of constants at load)";
/// Cycle 122: a table name that also has an in-patch receive (Pd's bind order decides who goes first).
pub const PD_TABLIST_ORDER_REFUSAL: &str =
    "a list sent to a name that is both a table and a `receive` \
     (Pd's bind order) is not supported in libpd / pdlang mode";
/// Cycle 122: a start index C's `(int)` conversion leaves undefined.
pub const PD_TABLIST_INDEX_REFUSAL: &str =
    "a list sent to a table's name with a non-finite or out-of-range \
     start index (undefined in Pd's garray_list) is not supported";
/// Cycle 122 (queue path): a load-time write after a run-time read of the same table at load.
pub const PD_TABLIST_READ_REFUSAL: &str =
    "a list written to a table at load after a run-time read of that \
     table at load is not supported in libpd / pdlang mode";

/// Cycle 122: Pd's `garray_list` on `tab`: `first` is the start index atom, `vals` the values after it. Writes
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

/// Cycle 122: the static / timed simulation's view of a message sent to a table's name: `Some((first, vals))`
/// when Pd's `garray_list` writes it (a list of at least two atoms, an explicit `list` selector dropped; a
/// symbol element reads as 0, `atom_getfloat`). A bang, a single float or a message with another selector
/// writes nothing (a selector is a `garray` method, not modelled here).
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
/// Cycle 44: the `hvListType` names (`HvControlList.h:26-33`) a `list` sub-selector
/// may spell (`ControlList.get_C_init`: `HV_LIST_<type.upper()>`).
pub(super) const LIST_TYPES: [&str; 6] = ["append", "prepend", "split", "store", "trim", "length"];

// ---- cycle 44 (w1-ctllist): hvcc's `__list` (HvControlList.c), op for op ----
//
// docs/DESIGN-control-runtime.md section 12; quotes in
// harness/evidence/ctllist-cycle44/hvcc_C_quotes.txt. A message is a Vec<MAtom>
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
pub(super) fn list_int_at(m: &[MAtom], i: usize, what: &str) -> Result<i32, String> {
    let f = match m.get(i) {
        Some(MAtom::F(v)) => *v,
        Some(MAtom::Bang) => 0.0,
        Some(_) => {
            return Err(format!(
                "{}: hvcc reads `msg_getFloat` of a SYMBOL element (its pointer bits; \
                 target-dependent), so it is not supported",
                what
            ))
        }
        None => {
            return Err(format!(
                "{}: hvcc reads `msg_getFloat(m, {})` past the end of a {}-element message \
                 (undefined), so it is not supported",
                what,
                i,
                m.len()
            ))
        }
    };
    c_int(f).ok_or_else(|| {
        format!(
            "{}: `(int) {}` is undefined in C, so it is not supported",
            what, f
        )
    })
}

/// i64 arithmetic of hvcc's `int` expressions, refused if it would overflow the
/// C `int` (undefined).
pub(super) fn list_i32(v: i64, what: &str) -> Result<i64, String> {
    if v < i32::MIN as i64 || v > i32::MAX as i64 {
        Err(format!(
            "{}: the C `int` arithmetic overflows (undefined), so it is not supported",
            what
        ))
    } else {
        Ok(v)
    }
}

/// A synthetic primitive node of the expansion.
pub(super) fn is_hv_prim(n: &Node) -> bool {
    n.kind == NodeKind::Object && n.name.starts_with("@hv ")
}

/// Cycle 43: the Pd classes lowered by the value-object expansion.
pub fn is_value_obj(n: &Node) -> bool {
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
                // Cycle 44: `libs/pd/list.pd` (`__list`) and `libs/pd/until.pd`.
                | "list"
                | "until"
                // Cycle 47: libs/pd/stripnote.pd, random.pd, makenote.pd (verbatim text).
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
pub fn atom_hash(a: &MAtom) -> u32 {
    match a {
        MAtom::Bang => 0xFFFF_FFFF,
        MAtom::F(v) => v.to_bits(),
        MAtom::Stop => hv_hash_str("stop"),
        MAtom::Sym(s) => hv_hash_str(s),
    }
}

/// Cycle 71 (B79): a lone `symbol` atom into `del` / `delay` (hvcc's switchcase reads element 1 of a
/// 1-element message: `hv_assert(i < msg_getNumElements(m))` in msg_getHash, quotes fm7-cycle71 [W2]).
pub const DEL_LONE_SYMBOL_REFUSAL: &str =
    "a lone `symbol` atom into `del` / `delay`: hvcc's switchcase reads \
     element 1 of a 1-element message (msg_getHash past the end, an assert in hvcc)";

/// Cycle 71 (B79): the element hvcc's generated `__switchcase` switches on (ControlSwitchcase.get_C_impl, quotes
/// fm7-cycle71 [W1]): element 1 when element 0 hashes to "symbol" (a `symbol` symbol, or a float whose bits are that
/// hash), else element 0. `None` for an empty message; `Some(None)` for a lone `symbol` (hvcc asserts, [W2]).
pub fn switchcase_key(msg: &[MAtom]) -> Option<Option<&MAtom>> {
    let first = msg.first()?;
    if atom_hash(first) == hv_hash_str("symbol") {
        Some(msg.get(1))
    } else {
        Some(Some(first))
    }
}

/// Cycle 71 (B79): does a message into `del` / `delay` inlet 0 take delay.pd's `__switchcase stop` case
/// (quotes [W1] [W5])? `Err` for a lone `symbol` (refused, hvcc asserts).
pub(super) fn del_is_stop(n: &Node, msg: &[MAtom]) -> Result<bool, String> {
    match switchcase_key(msg) {
        None => Ok(false),
        Some(None) => Err(cerr(n, DEL_LONE_SYMBOL_REFUSAL)),
        Some(Some(k)) => Ok(atom_hash(k) == hv_hash_str("stop")),
    }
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
pub(super) fn case_hash(n: &Node, a: &Arg) -> Result<u32, String> {
    match a {
        Arg::Num(v) => {
            if !v.is_finite() || !((*v as f32).is_finite()) {
                return Err(cerr(
                    n,
                    &format!(
                        "a non-finite `{}` case `{}` (inf / nan text, or beyond binary32) is not \
                         supported (not verified against hvcc)",
                        n.name, v
                    ),
                ));
            }
            Ok((*v as f32).to_bits())
        }
        Arg::Sym(s) if s == "bang" => Ok(0xFFFF_FFFF),
        Arg::Sym(s) if py_float_ambiguous(s) => Err(cerr(
            n,
            &format!(
                "`{}` case `{}`: Python's float() reads it as a number but pdlang does not (digit \
                 underscores), so its hash is not verified",
                n.name, s
            ),
        )),
        Arg::Sym(s) if plain_symbol(s) => Ok(hv_hash_str(s)),
        Arg::Sym(s) => Err(cerr(
            n,
            &format!(
                "`{}` case `{}` (a `$`, backslash or quote) is not supported",
                n.name, s
            ),
        )),
    }
}
