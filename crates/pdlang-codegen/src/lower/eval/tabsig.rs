//! Vanilla Pd 0.56-5's `tabread~` and `tabread4~` reading a
//! READ-ONLY table, in libpd and pdlang mode (no pdlang-mode deviation: both pd modes are exact). In
//! hvcc mode the readers are hvcc's own graphs (resolve.rs `resolve_hv_tabread` over [`hv_table`]),
//! built from this file's `tabread~` kernel at an in-range integral index.
//!
//! Source: `src/d_array.c` at pure-data f009fd8d; the kernels as the image's `-ffast-math` `/opt/libpd/lib/libpd.a`
//! compiles them:
//!
//! * `tabread~` (one signal inlet, the index): `int index = *in` (`cvttss2si`: NaN and every value outside the int
//!   range give INT_MIN), `index < 0 -> 0`, `index > n - 1 -> n - 1`, `out = buf[index]`.
//! * `tabread4~` (signal inlets: the index and the onset): `findex = (double)in + (double)onset`, `index = (int)findex`
//!   (`cvttsd2si`, INT_MIN outside the range), `n - 3 < 1` (a table of fewer than 4 points) -> 0; `index < 1 -> 1,
//!   frac = 0`; `index > n - 3 -> n - 3, frac = 1`; else `frac = (float)(findex - index)`. Then, in f32 and in the order
//!   gcc's fast-math reassociation emits (perform.dis 0xb4d-0xbae; 3.0 = .LC6, 1/6 = .LC4 0x3e2aaaab, 1.0 = .LC5):
//!   `cmb = c - b; t = (cmb * 3 + (a - d)) * frac - (a + a) + (b * 3 - d); out = (t * ((1 - frac) * (1/6)) + cmb) * frac
//!   + b` with `a b c d = buf[index - 1 .. index + 2]`.
//!
//! A read-only table's contents are compile-time constants, so a reader indexes a private constant global holding the
//! table as Pd sizes it (`pd_table`); nothing at run time reads or writes the ctx table slots (docs/STATE-ABI.md 4s).
//! Pd's sizes: an `#X array NAME SIZE` is `(int)SIZE` points (100 when that is <= 0, g_array.c `graph_array`), its `#A`
//! values from point 0, the rest 0 and any surplus dropped (`garray_list`); a `table NAME SIZE` is `(int)SIZE` zeros (100
//! when < 1 or absent, x_array.c `table_donew`). A value atom is read as Pd's binbuf does (decimal -> double -> float).

use super::super::{
    Builder, FilterKind, FloatValue, MemoKey, Module, PointerValue, QueueRt, Signal,
};
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, IntValue};
use pdlang_front::compat::TableModel;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{self, Arg, NodeKind, Patch};
use std::rc::Rc;

/// A table reader's compile-time part: which object, the table's name and its contents as Pd sizes them.
#[derive(Clone)]
pub(in crate::lower) struct TabSig {
    /// `tabread4~` (4-point interpolation, two signal inlets) or `tabread~`.
    pub(in crate::lower) interp: bool,
    /// The table's name (the constant global's name is derived from it).
    pub(in crate::lower) name: String,
    /// The table's points, as Pd holds them after loading the patch.
    pub(in crate::lower) data: Rc<[f32]>,
    /// The filter slot (`FilterKind::PdTab`) of the table's run-time copy when a
    /// `tabwrite~` writes it (the reader then reads [`TABW_BUF`] onwards of that slot), `None` for a read-only table.
    pub(in crate::lower) slot: Option<usize>,
    /// The other tables a `set NAME` into the reader's inlet 0 can point it at
    /// (`pdlang_control::control::pd_tab_set_names_rt` order, the reader's own table excluded; each with no `alts` of its own).
    /// Empty for every reader no `set` re-targets. The reader's selector cell holds 0 (its own table) or `k + 1`.
    /// A reader a run-time `set $k` re-targets has one extra entry last, with empty `data`:
    /// the selector `names.len()` picks it for an id no declared table binds, and it reads 0 (Pd's unset array).
    pub(in crate::lower) alts: Vec<TabSig>,
}

/// A libpd / pdlang-mode `tabwrite~` that takes messages, resolved: its node, its
/// table's filter slot (`FilterKind::PdTab`), the table as Pd loads it and the signal it records.
#[derive(Clone)]
pub(in crate::lower) struct TabW {
    pub(in crate::lower) node: usize,
    pub(in crate::lower) slot: usize,
    pub(in crate::lower) data: Rc<[f32]>,
    pub(in crate::lower) input: Signal,
    /// An hvcc-mode writer (`hv_tabw_sample`): `Some(true)` when its table's readers run
    /// after it in hvcc's signal order (the writer is emitted before the sample's outputs), `Some(false)` when they run
    /// before it (emitted after them); `None` for a libpd / pdlang-mode writer (`tabw_sample`).
    pub(in crate::lower) hv: Option<bool>,
    /// libpd / pdlang mode: Pd runs this writer before every reader of its table ([`tabw_early`]), so the tick's input
    /// and stores run in a segment of the cut tick ahead of the one the readers are evaluated in (the first, or the one
    /// after the deepest block unit the input reads: `unit::build_plan`).
    pub(in crate::lower) early: bool,
    /// The other tables a `set` into the writer's inlet 0 can re-target it at
    /// (`pdlang_control::control::pd_tab_set_names_rt` order, the writer's own table excluded: a constant `set NAME`
    /// names one, a run-time `set $k` every declared table). Each has its own `PdTab` run-time
    /// slot (`TabWAlt::slot`), keyed in `lops_order` by `(writer node, k + 1 as f32, PdTab)` and initialised to its
    /// own data; empty for every writer no `set` re-targets. The writer's selector cell holds 0 (its own table),
    /// `k + 1` (candidate `k`) or, for a run-time id no declared table binds, `alts.len() + 1` (no array: nothing is
    /// recorded); `tabw_sample_sel` records into the selected slot, clamped to that table's length.
    pub(in crate::lower) alts: Vec<TabWAlt>,
}

/// A `set`-re-targetable candidate table of a libpd / pdlang-mode `tabwrite~`: its name, its
/// own run-time `PdTab` slot and the table as Pd loads it (its length bounds the write).
#[derive(Clone)]
pub(in crate::lower) struct TabWAlt {
    pub(in crate::lower) name: String,
    pub(in crate::lower) slot: usize,
    pub(in crate::lower) data: Rc<[f32]>,
}

/// The words of a `FilterKind::PdTab` slot: 0 the writer's phase (f32, Pd's `d_phase`; any value >= the
/// table's size is MAX_PHASE, not recording), 1 the sample's index in Pd's 64-sample tick (i32; for a writer the
/// block loop steps by runs, the tick's mark instead: [`tabw_run_rec`]), then the tick's staged writes, 64 indices
/// (i32, -1: none) and 64 values (f32), then the table's points.
pub(in crate::lower) const TABW_PH: usize = 0;
pub(in crate::lower) const TABW_TICK: usize = 1;
pub(in crate::lower) const TABW_IDX: usize = 2;
pub(in crate::lower) const TABW_VAL: usize = TABW_IDX + 64;
pub(in crate::lower) const TABW_BUF: usize = TABW_VAL + 64;

thread_local! {
    /// The loads and stores of the staged writes (words [`TABW_IDX`] to [`TABW_BUF`] of a slot) emitted since the
    /// last [`take_staged`], as raw LLVM value handles: the ctx ABI gives them their own alias scope
    /// (abi.rs `mark_process_aliasing`).
    static STAGED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Records `i`, a load or store of a staged word, for [`take_staged`].
fn note_staged(i: inkwell::values::InstructionValue<'_>) {
    use inkwell::values::AsValueRef;
    STAGED.with(|s| s.borrow_mut().push(i.as_value_ref() as usize));
}

/// The staged-word accesses recorded since the last call (the list is emptied). The ctx ABI takes it before it
/// emits its process function, dropping what other functions recorded, and again after, for that function's.
/// Only these instructions address the staged words, apart from [`tabw_run_commit`]'s `memset` and the slot's
/// initialisation in `pdlang_init`.
pub(in crate::lower) fn take_staged() -> Vec<usize> {
    STAGED.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// The phase a stopped (or never started) writer holds (Pd's MAX_PHASE, here 2^31: above every size).
pub(in crate::lower) const TABW_STOPPED: f32 = 2147483648.0;

/// The diagnostic prefix of every pd-mode `tabwrite~` refusal.
pub(in crate::lower) const TABW_REFUSAL: &str =
    "pdlang lowers `tabwrite~` in libpd and pdlang mode only as the one writer of a table its readers read before it \
     in Pd's DSP order";

/// The diagnostic prefix of every pd-mode signal-table reader refusal. It names every pd-mode
/// table reader, and a table written by one message-driven `tabwrite~` after its readers is read too.
pub(in crate::lower) const TABSIG_REFUSAL: &str =
    "pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch \
     table that is read-only or written by one message-driven `tabwrite~` after its readers";

/// The classes that write a table at run time (or at load, `soundfiler`) or that set a table name at run time.
const TABLE_WRITERS: &[&str] = &["tabwrite", "tabwrite~", "tabsend~", "soundfiler", "array"];

/// Classes that send messages named at run time (a `qlist` / `textfile` line `NAME ...` addresses any receiver).
const RUNTIME_SENDERS: &[&str] = &["qlist", "textfile"];

/// The diagnostic prefix of every pd-mode `tabreceive~` refusal.
pub(in crate::lower) const TABRECV_REFUSAL: &str =
    "pdlang lowers `tabreceive~` in libpd and pdlang mode only over a patch table that nothing writes";

/// The diagnostic prefix of every pd-mode `tabsend~` refusal.
pub(in crate::lower) const TABSEND_REFUSAL: &str =
    "pdlang lowers `tabsend~` in libpd and pdlang mode only as the one writer of a patch table that only `tabreceive~` \
     objects read";

fn refuse<T: From<Diag>>(src: &pdparse::Node, why: &str) -> T {
    let prefix = match src.name.as_str() {
        "tabreceive~" => TABRECV_REFUSAL,
        "tabsend~" => TABSEND_REFUSAL,
        _ => TABSIG_REFUSAL,
    };
    T::from(
        diag!("`{}` (node {}): {}: {}", src.name, src.index, prefix, why)
            .code(Code::TableAccess)
            .at_node(src.index, &src.name),
    )
}

/// Pd's `atom_getfloat` of a binbuf atom: the decimal read as a double (`strtod`), then stored as a t_float.
fn pd_atom_f32(text: &str) -> Option<f32> {
    let v: f64 = text.parse().ok()?;
    let f = v as f32;
    f.is_finite().then_some(f)
}

/// Pd's `int n = fsize` of a t_float size, `None` outside the int range.
fn pd_int(f: f32) -> Option<i64> {
    if !(f > -2147483649.0 && f < 2147483648.0) {
        return None;
    }
    Some(f.trunc() as i64)
}

/// Resolve the table `reader` (a pd-mode `tabread~` / `tabread4~`) reads, as Pd sizes and fills it, and its
/// message-driven `tabwrite~` if one writes it, or refuse with the reason the table is not lowered.
/// `mtabs` is the queue plan's run-time-written tables (`QueuePlan::mtabs`, empty
/// without a queue): a table a control `tabwrite` / `array set` writes is read from its queue cells.
/// A resolved reader table: its points, its message-driven `tabwrite~`'s node, the `set` candidates.
pub(in crate::lower) type ReaderTable = (Rc<[f32]>, WriterSlot, Vec<TabSig>);

/// A pd-mode reader's resolved writer slot: the writer node and its candidate-slot
/// discriminator (0.0 the writer's own table, `k + 1` the table it `set`-re-targets at as candidate `k`), or `None`
/// for a read-only / control-written table. Threaded from [`tabw_writer`] to resolve the reader's `PdTab` slot.
pub(in crate::lower) type WriterSlot = Option<(usize, f32)>;

/// A writer's `set`-re-targetable candidate tables: each name and its points.
pub(in crate::lower) type WriterAlts = Vec<(String, Rc<[f32]>)>;

/// A resolved table's points and its writer slot ([`WriterSlot`]).
pub(in crate::lower) type TableData = (Rc<[f32]>, WriterSlot);

/// The narrowed `set` candidate list the control layer computed for signal table box
/// `node` ([`pdlang_control::control::QueuePlan::tabsel_names`]), the single source of truth for codegen's `alts`
/// order. Present for every `set`-re-targeted reader / writer the queue plans; absent means the queue has no plan
/// (no pd-mode queue, or an earlier plan), and codegen falls back to the full declared-table list so the two still
/// agree (a plan without the field selects every declared table).
fn tabsel_candidates(
    patch: &Patch,
    node: &pdparse::Node,
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<Vec<String>, Diag> {
    if let Some((_, v)) = tabsel_names
        .iter()
        .find(|(n, _)| *n == node.index.untyped())
    {
        return Ok(v.clone());
    }
    Ok(pdlang_control::control::pd_tab_set_names_rt(patch, node, &|_| true, true)?.0)
}

pub(in crate::lower) fn pd_table_w(
    patch: &Patch,
    reader: &pdparse::Node,
    mtabs: &[(String, u32, u32)],
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<ReaderTable, Diag> {
    let name = match reader.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
        [] => {
            return Err(refuse(
                reader,
                "it names no table (Pd outputs zeros and reports no such array)",
            ))
        }
        [_] => {
            return Err(refuse(
                reader,
                "its argument is not a table name (Pd: \"expected symbolic array name\")",
            ))
        }
        _ => {
            return Err(refuse(
                reader,
                "it names more than one table (a multichannel reader is not lowered)",
            ))
        }
    };
    // A message into the reader is not lowered, except a constant `set NAME` from a message box
    // wired to its inlet 0 alone ([`pdlang_control::control::pd_sigset_box`]): it re-targets the reader among the tables such
    // boxes name.
    let control_out = |s: &pdparse::Node| {
        !(s.kind == NodeKind::Object && s.name.ends_with('~'))
            || matches!(
                s.name.as_str(),
                "snapshot~" | "env~" | "threshold~" | "bang~" | "sig2float~"
            )
    };
    let sigset = |e: &pdparse::Edge| {
        e.dst_inlet == InletIdx::new(0)
            && patch
                .node(e.src_node)
                .map(|s| pdlang_control::control::pd_sigset_box(patch, s))
                .unwrap_or(false)
    };
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == reader.index
            && !sigset(e)
            && patch.node(e.src_node).map(control_out).unwrap_or(true)
    }) {
        return Err(refuse(
            reader,
            &format!(
                "a message reaches its inlet {} from node {} (a `set` or a float into it is not lowered)",
                e.dst_inlet, e.src_node
            ),
        ));
    }
    let n_in = if reader.name == "tabread4~" { 2 } else { 1 };
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == reader.index && e.dst_inlet >= InletIdx::new(n_in))
            || (e.src_node == reader.index && e.src_outlet > OutletIdx::new(0))
    }) {
        return Err(refuse(
            reader,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (Pd's {} has {} inlet(s) \
                 and one outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet, reader.name, n_in
            ),
        ));
    }
    let (data, slot) = table_by_name(patch, reader, &name, mtabs, tabsel_names)?;
    // The other tables a `set` can point the reader at, the reader's own first, then each
    // candidate a `set` box wired to inlet 0 names, in `pd_tab_set_names_rt`' order. A constant `set NAME` names them
    // directly; a run-time `set $k` names the declared tables its id analysis reaches
    // (the narrowed list the control layer computed, `tabsel_candidates`), not every
    // declared table. The candidates are read-only tables or tables a control `tabwrite` / `array set` writes
    // (the queue's cells); one a `tabwrite~` writes is refused. (`pd_tab_set_names_rt` refuses a candidate that
    // `array size` resizes.) The reader's selector cell holds 0 (its own table), `k + 1` (candidate `k`, [`TabSig::alts`]),
    // or `names.len()` for a run-time id no declared table binds: the last `alts` entry (empty `data`) then reads 0,
    // Pd's unset array (the `set` itself posts "no such array", control/symvals.rs `pd_sig_tab_set_rt`).
    let mut alts = Vec::new();
    if patch
        .edges
        .iter()
        .any(|e| e.dst_node == reader.index && sigset(e))
    {
        let rt = pdlang_control::control::pd_tab_set_names_rt(patch, reader, &|_| true, false)?.1;
        let names = tabsel_candidates(patch, reader, tabsel_names)?;
        for cand in names.into_iter().filter(|c| *c != name) {
            // The empty name: a constant `set` that binds no array (no argument, a float, or a name no table of
            // the patch has; `pd_tab_names_impl`). Pd's reader then has no array and reads 0: a candidate with no
            // points.
            if cand.is_empty() {
                alts.push(TabSig {
                    interp: reader.name == "tabread4~",
                    name: cand,
                    data: Rc::from(Vec::new()),
                    slot: None,
                    alts: Vec::new(),
                });
                continue;
            }
            let (cd, cs) = table_by_name(patch, reader, &cand, mtabs, tabsel_names)?;
            if cs.is_some() {
                return Err(refuse(
                    reader,
                    &format!(
                        "re-targeted by a `set` over table `{}`, which a `tabwrite~` writes (a re-targeted reader over \
                         a `tabwrite~` table is not built)",
                        cand
                    ),
                ));
            }
            alts.push(TabSig {
                interp: reader.name == "tabread4~",
                name: cand,
                data: cd,
                slot: None,
                alts: Vec::new(),
            });
        }
        // A run-time `set $k` can name a string no declared table binds (Pd's "no such
        // array"): one sentinel candidate with no points reads 0, as Pd's unset array does.
        if rt {
            alts.push(TabSig {
                interp: reader.name == "tabread4~",
                name: String::new(),
                data: Rc::from(Vec::new()),
                slot: None,
                alts: Vec::new(),
            });
        }
    }
    Ok((data, slot, alts))
}

/// The table `name` a pd-mode signal reader reads: a run-time-written queue table's contents
/// at load (`mtabs`) or a patch table as Pd sizes it ([`table_of`]), with its message-driven `tabwrite~` if any.
fn table_by_name(
    patch: &Patch,
    reader: &pdparse::Node,
    name: &str,
    mtabs: &[(String, u32, u32)],
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<TableData, Diag> {
    if let Some((_, _, len)) = mtabs.iter().find(|(t, _, _)| t == name) {
        return mtab_table(patch, reader, name, *len as usize);
    }
    table_of(patch, reader, name, tabsel_names)
}

/// The table `name` that a control `tabwrite` / `array set` writes at run time
/// (`len` points in the queue cells), as Pd loads it (`pdlang_control::control::pd_mtab_init`, which refused every other
/// writer or addresser of a written table first); a writer [`writer_of`] still finds that is not one of those control
/// boxes (none should reach here) keeps its refusal.
fn mtab_table(
    patch: &Patch,
    reader: &pdparse::Node,
    name: &str,
    len: usize,
) -> Result<TableData, Diag> {
    if let Some((n, why)) = writer_of(patch, name, None, true) {
        return Err(refuse(
            reader,
            &format!("table `{}`: {} (node {})", name, why, n),
        ));
    }
    let init = pdlang_control::control::pd_mtab_init(patch)?;
    match init.get(name) {
        Some(d) if d.len() == len => Ok((Rc::from(d.clone().into_boxed_slice()), None)),
        _ => Err(refuse(
            reader,
            &format!(
                "table `{}`: its run-time cells and its load-time contents disagree (internal)",
                name
            ),
        )),
    }
}

/// [`pd_table_w`]'s table contents only (a read-only table's, or a written one's at load).
#[cfg(test)]
pub(in crate::lower) fn pd_table(patch: &Patch, reader: &pdparse::Node) -> Result<Rc<[f32]>, Diag> {
    pd_table_w(patch, reader, &[], &[]).map(|(d, _, _)| d)
}

/// The diagnostic prefix of every hvcc-mode `tabread~` / `tabread4~` refusal.
pub(in crate::lower) use pdlang_control::control::HV_TABREAD_REFUSAL as HV_TABSIG_REFUSAL;

/// The diagnostic prefix of every hvcc-mode `tabosc4~` refusal (the control layer's copy is `control/msg.rs`
/// `HV_TABOSC_REFUSAL`, checked equal by a unit test).
pub(in crate::lower) const HV_TABOSC_REFUSAL: &str =
    "pdlang lowers `tabosc4~` in hvcc mode only as libs/pd/tabosc4~.pd builds it, over a patch table of at least \
     2 points that nothing writes, that one top-level `tabwrite~` writes or that control `tabwrite` boxes alone \
     write, with no `set` into it";

fn refuse_hv<T: From<Diag>>(src: &pdparse::Node, why: &str) -> T {
    let prefix = if src.name == "tabosc4~" {
        HV_TABOSC_REFUSAL
    } else {
        HV_TABSIG_REFUSAL
    };
    T::from(
        diag!("`{}` (node {}): {}: {}", src.name, src.index, prefix, why)
            .code(Code::TableAccess)
            .at_node(src.index, &src.name),
    )
}

/// The table an hvcc-mode `tabread~` / `tabread4~` reads, as hvcc builds it
/// (`pdlang_control::control::table_defs`: hvcc's length and contents, docs/STATE-ABI.md 4s), or the reason it is refused.
/// hvcc's readers are libs/pd/tabread~.pd and tabread4~.pd: the
/// table's size comes from a loadbang `table $1 size` query, so a table the patch writes or resizes at run time, a
/// message into the reader (`set`, the onset "fake" inlet) and a host-visible `@hv_table` are refused.
/// Except the one hvcc-mode `tabwrite~` [`hv_tabw_table`] accepts: the second value is
/// its node when messages drive it (the reader then reads its run-time slot), `None` for a read-only table.
/// An hvcc-mode `tabosc4~` (after [`expand_hv_tabosc`], its `phasor~` the only edge into it) is checked here too, with
/// its own refusal prefix ([`HV_TABOSC_REFUSAL`]) and at least 2 points.
/// `cells`: the hvcc run-time queue holds the table in cells (its `QueuePlan::mtabs`, the tables control `tabwrite`
/// boxes write, `bq_hv_mtab_init`); a `tabread~` / `tabread4~` / `tabosc4~` then reads those cells (`mtab_buf`), as
/// hvcc's `__tabread~if` reads the HvTable its `cTabwrite` writes, and those `tabwrite` boxes are no refused writers.
/// The table's size stays its declared one: hvcc's readers take it once, at load (a control `tabwrite` never resizes).
pub(in crate::lower) fn hv_table(
    patch: &Patch,
    reader: &pdparse::Node,
    cells: bool,
) -> Result<(Rc<[f32]>, Option<usize>), Diag> {
    let name =
        match reader.args.as_slice() {
            [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
            [] => return Err(refuse_hv(reader, "it names no table")),
            [_] => return Err(refuse_hv(reader, "its argument is not a table name")),
            _ => return Err(refuse_hv(
                reader,
                "it has more than one argument (hvcc reads only `$1`; the others are not verified)",
            )),
        };
    let n_in = if reader.name == "tabread4~" { 2 } else { 1 };
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == reader.index && e.dst_inlet >= InletIdx::new(n_in))
            || (e.src_node == reader.index && e.src_outlet > OutletIdx::new(0))
    }) {
        return Err(refuse_hv(
            reader,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (hvcc's {} has {} \
                 inlet(s) and one outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet, reader.name, n_in
            ),
        ));
    }
    let control_out = |s: &pdparse::Node| {
        !(s.kind == NodeKind::Object && s.name.ends_with('~'))
            || matches!(
                s.name.as_str(),
                "snapshot~" | "env~" | "threshold~" | "bang~" | "sig2float~"
            )
    };
    // A signal into tabread4~'s inlet 1 does nothing in hvcc (its "fake" onset inlet is a control `inlet` connected
    // to nothing, and hvcc generates C for the patch; hvcc's supported.md: "right inlet does not do anything"): it is
    // not read. A message into it is refused.
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == reader.index
            && e.dst_inlet == InletIdx::new(1)
            && patch.node(e.src_node).map(control_out).unwrap_or(true)
    }) {
        return Err(refuse_hv(
            reader,
            &format!(
                "node {} sends a message to its inlet 1, hvcc's \"fake\" onset inlet (a control `inlet` connected to \
                 nothing), which is not lowered",
                e.src_node
            ),
        ));
    }
    if let Some(e) = patch.edges.iter().find(|e| {
        e.dst_node == reader.index && patch.node(e.src_node).map(control_out).unwrap_or(true)
    }) {
        return Err(refuse_hv(
            reader,
            &format!(
                "a message reaches its inlet {} from node {} (hvcc routes a `set` to its `__tabread~if`s and its \
                 `table $1 size` query; not lowered)",
                e.dst_inlet, e.src_node
            ),
        ));
    }
    hv_table_of(patch, reader, &name, cells)
}

/// hvcc mode's table `name` for `reader` (a reader class, or a `tabplay~` that Pd's rules lower in hvcc mode): its points
/// and the one message-driven `tabwrite~` that writes it, with hvcc's table and writer checks. `cells`: the queue holds
/// the table in cells ([`hv_table`]), so the control `tabwrite` boxes naming it are passed over.
fn hv_table_of(
    patch: &Patch,
    reader: &pdparse::Node,
    name: &str,
    cells: bool,
) -> Result<(Rc<[f32]>, Option<usize>), Diag> {
    let name = name.to_string();
    // One hvcc-mode `tabwrite~` may write the table (checked by [`hv_tabw_table`]): a
    // message-driven one's run-time slot is read; one no message reaches never writes (the table is read-only).
    let tw = patch
        .nodes
        .iter()
        .filter(|w| {
            w.kind == NodeKind::Object
                && w.name == "tabwrite~"
                && w.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if *s == name))
        })
        .map(|w| w.index)
        .collect::<Vec<_>>();
    let skip = match tw.as_slice() {
        [w] => Some(*w),
        // two writers: the first one's refusal names the second
        [w, ..] => {
            if let Some(n) = patch.node(*w) {
                hv_tabw_table(patch, n)?;
            }
            None
        }
        _ => None,
    };
    let mut pass: Vec<usize> = skip.into_iter().map(|w| w.untyped()).collect();
    if cells {
        pass.extend(
            patch
                .nodes
                .iter()
                .filter(|w| {
                    w.kind == NodeKind::Object
                        && w.name == "tabwrite"
                        && matches!(w.args.as_slice(), [Arg::Sym(s)] if *s == name)
                })
                .map(|w| w.index.untyped()),
        );
    }
    if let Some((n, why)) = hv_writer_of(patch, &name, &pass) {
        return Err(refuse_hv(
            reader,
            &format!("table `{}`: {} (node {})", name, why, n),
        ));
    }
    let writer = match skip.and_then(|w| patch.node(w)) {
        Some(w) => {
            hv_tabw_table(patch, w)?;
            pdlang_control::control::q_hv_tabw_target(patch, w).then_some(w.index.untyped())
        }
        None => None,
    };
    let defs = pdlang_control::control::table_defs(patch)?;
    let d = defs.into_iter().find(|d| d.name == name).ok_or_else(|| {
        refuse_hv::<Diag>(
            reader,
            &format!(
                "no `#X array` or `table` named `{}` in the patch (hvcc finds no table; an abstraction's table is \
                 not lowered)",
                name
            ),
        )
    })?;
    if d.is_extern {
        return Err(refuse_hv(
            reader,
            &format!(
                "table `{}` is an `@hv_table` the host may write (no host table API)",
                name
            ),
        ));
    }
    if d.len == 0 {
        return Err(refuse_hv(
            reader,
            &format!(
                "table `{}` has no points (a zero-length table is not lowered)",
                name
            ),
        ));
    }
    // tabosc4~ scales its phase by `n - 2`: at n = 1 the index is -1 for every phase but 0 (`__tabread~if` reads b[-1]).
    if reader.name == "tabosc4~" && d.len < 2 {
        return Err(refuse_hv(
            reader,
            &format!(
                "table `{}` has 1 point, and hvcc's tabosc4~ (its phase times n - 2 = -1) reads before the table's \
                 start there",
                name
            ),
        ));
    }
    // hTable_initWithData allocates exactly `len` floats under HV_SIMD_NONE (HvTable.c:34-45), and tabread4~ reads
    // `b[i + 1]` with `i = 0` on a 1-point table: past the allocation. hTable_init (no `#A` values) allocates
    // `len + 1` cleared floats, so a 1-point `table` reads a 0 there.
    let from_values = patch
        .arrays
        .iter()
        .any(|a| a.name.split(' ').next() == Some(name.as_str()) && !a.values.is_empty());
    if reader.name == "tabread4~" && d.len == 1 && from_values {
        return Err(refuse_hv(
            reader,
            &format!(
                "table `{}` is one `#A` point, and hvcc's tabread4~ reads one float past its allocation there",
                name
            ),
        ));
    }
    Ok((d.init.into(), writer))
}

/// The scalar model of hvcc's readers under HV_SIMD_NONE (the unit tests' reference):
/// `tabread~` = `b[(int) fmaxf(fminf(x, n - 1), 0)]`; `tabread4~` = `c = fmaxf(fminf(x, n - 2), 0)`, `f = floorf(c)`,
/// `i = (int) f`, `fmaf(b[i + 1] - b[i], c - f, b[i])` (hvcc's fma_replacement fuses the abstraction's `*~` into its
/// `+~`), with `b[n]` = 0 (hTable_init's cleared extra float).
#[cfg(test)]
pub(in crate::lower) fn hv_tabsig_ref(data: &[f32], interp: bool, x: f32) -> f32 {
    let n = data.len() as f32;
    let at = |i: i32| data.get(i as usize).copied().unwrap_or(0.0);
    if !interp {
        return at(x.min(n - 1.0).max(0.0) as i32);
    }
    let c = x.min(n - 2.0).max(0.0);
    let f = c.floor();
    let i = f as i32;
    let a = at(i);
    (at(i + 1) - a).mul_add(c - f, a)
}

/// The diagnostic prefix of every hvcc-mode `tabwrite~` refusal.
pub(in crate::lower) const HV_TABW_REFUSAL: &str =
    "pdlang lowers `tabwrite~` in hvcc mode only as the one writer of a patch table, at the top level, whose readers \
     all run before it or all after it in hvcc's signal order";

fn refuse_hvw<T: From<Diag>>(src: &pdparse::Node, why: &str) -> T {
    T::from(
        diag!(
            "`{}` (node {}): {}: {}",
            src.name,
            src.index,
            HV_TABW_REFUSAL,
            why
        )
        .code(Code::TableAccess)
        .at_node(src.index, &src.name),
    )
}

/// The table an hvcc-mode `tabwrite~` writes, as hvcc builds it
/// (`pdlang_control::control::table_defs`, docs/STATE-ABI.md 4s), and whether its readers run AFTER it in hvcc's signal order
/// (`HvGraphs::before`: then the writer is emitted before the sample's outputs, else after them), or the reason it is
/// refused. hvcc's writer is libs/pd/tabwrite~.pd; a writer
/// no message reaches stays stopped (its loadbang `stop`), so its table is read-only.
pub(in crate::lower) fn hv_tabw_table(
    patch: &Patch,
    w: &pdparse::Node,
) -> Result<(Rc<[f32]>, bool), Diag> {
    let name =
        match w.args.as_slice() {
            [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
            [] => return Err(refuse_hvw(w, "it names no table")),
            [_] => return Err(refuse_hvw(w, "its argument is not a table name")),
            _ => return Err(refuse_hvw(
                w,
                "it has more than one argument (hvcc reads only `$1`; the others are not verified)",
            )),
        };
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == w.index && e.dst_inlet > InletIdx::new(0)) || e.src_node == w.index
    }) {
        return Err(refuse_hvw(
            w,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (hvcc's tabwrite~ has \
                 one inlet and no outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
            ),
        ));
    }
    if let Some(o) = patch.nodes.iter().find(|n| {
        n.index != w.index
            && n.kind == NodeKind::Object
            && n.name == "tabwrite~"
            && n.args
                .iter()
                .any(|a| matches!(a, Arg::Sym(s) if *s == name))
    }) {
        return Err(refuse_hvw(
            w,
            &format!(
                "table `{}` has a second writer (node {}; two writers of one table are not lowered)",
                name, o.index
            ),
        ));
    }
    if let Some((n, why)) = hv_writer_of(patch, &name, &[w.index.untyped()]) {
        return Err(refuse_hvw(
            w,
            &format!("table `{}`: {} (node {})", name, why, n),
        ));
    }
    if let Some(r) = patch.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabread" | "tabread4" | "array")
            && n.args
                .iter()
                .any(|a| matches!(a, Arg::Sym(s) if *s == name))
    }) {
        return Err(refuse_hvw(
            w,
            &format!(
                "table `{}` is also read by a control `{}` (node {}), which pdlang reads at compile time",
                name, r.name, r.index
            ),
        ));
    }
    let defs = pdlang_control::control::table_defs(patch)?;
    let d = defs.into_iter().find(|d| d.name == name).ok_or_else(|| {
        refuse_hvw::<Diag>(
            w,
            &format!(
                "no `#X array` or `table` named `{}` in the patch (hvcc finds no table; an abstraction's table is \
                 not lowered)",
                name
            ),
        )
    })?;
    if d.is_extern {
        return Err(refuse_hvw(
            w,
            &format!(
                "table `{}` is an `@hv_table` the host may read and write (no host table API)",
                name
            ),
        ));
    }
    if d.len == 0 {
        return Err(refuse_hvw(
            w,
            &format!(
                "table `{}` has no points (a zero-length table is not lowered)",
                name
            ),
        ));
    }
    let data: Rc<[f32]> = d.init.into();
    if !pdlang_control::control::q_hv_tabw_target(patch, w) {
        return Ok((data, false));
    }
    let readers: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && matches!(n.name.as_str(), "tabread~" | "tabread4~" | "tabosc4~")
                && n.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if *s == name))
        })
        .map(|n| n.index.untyped())
        .collect();
    let g = super::super::hv_order::HvGraphs::table(patch);
    let mut after: Option<(bool, usize)> = None;
    for r in &readers {
        let a = g.before(w.index.untyped(), *r).map_err(|e| {
            refuse_hvw::<Diag>(
                w,
                &format!("table `{}`: its reader (node {}): {}", name, r, e),
            )
        })?;
        match after {
            Some((b, r0)) if b != a => {
                return Err(refuse_hvw(
                    w,
                    &format!(
                        "table `{}`: hvcc runs its reader (node {}) {} the writer and its reader (node {}) {} it (one \
                         order per table is lowered)",
                        name,
                        r0,
                        if b { "after" } else { "before" },
                        r,
                        if a { "after" } else { "before" }
                    ),
                ))
            }
            _ => after = Some((a, *r)),
        }
    }
    let early = after.map(|(a, _)| a).unwrap_or(false);
    // A writer whose readers run after it is stored before the sample's delay-line block, or after it when its input
    // reads a delay line (lower/abi.rs): then a reader of its table that feeds a delay-line object's signal input (a
    // `delwrite~`'s, a `vd~`'s or `delread4~`'s delay time) is evaluated in that block, before the store, where hvcc
    // runs it after the writer.
    if early && reads_delay_line(patch, w.index.untyped()) {
        if let Some((r, d)) = readers
            .iter()
            .find_map(|r| feeds_delay_line(patch, *r).map(|d| (*r, d)))
        {
            return Err(refuse_hvw(
                w,
                &format!(
                    "table `{}`: its readers run after the writer, its input reads a delay line, and its reader \
                     (node {}) feeds the delay-line object `{}` (node {}): pdlang evaluates that object's input \
                     before the writer stores the sample",
                    name,
                    r,
                    patch.node(NodeId::from_untyped(d)).map(|n| n.name.as_str()).unwrap_or(""),
                    d
                ),
            ));
        }
    }
    Ok((data, early))
}

/// Whether a signal path into node `w` comes from a delay-line read (`delread~`, `vd~`, `delread4~`).
fn reads_delay_line(patch: &Patch, w: usize) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut st = vec![w];
    while let Some(y) = st.pop() {
        for e in patch
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(y))
        {
            if !seen.insert(e.src_node) {
                continue;
            }
            if patch
                .node(e.src_node)
                .map(|n| matches!(n.name.as_str(), "delread~" | "vd~" | "delread4~"))
                .unwrap_or(false)
            {
                return true;
            }
            st.push(e.src_node.untyped());
        }
    }
    false
}

/// The first delay-line object (`delwrite~`, `vd~`, `delread4~`) a signal path from node `r` reaches, if any.
fn feeds_delay_line(patch: &Patch, r: usize) -> Option<usize> {
    let mut seen = std::collections::HashSet::new();
    let mut st = vec![r];
    while let Some(y) = st.pop() {
        for e in patch
            .edges
            .iter()
            .filter(|e| e.src_node == NodeId::from_untyped(y))
        {
            if !seen.insert(e.dst_node) {
                continue;
            }
            if patch
                .node(e.dst_node)
                .map(|n| matches!(n.name.as_str(), "delwrite~" | "vd~" | "delread4~"))
                .unwrap_or(false)
            {
                return Some(e.dst_node.untyped());
            }
            st.push(e.dst_node.untyped());
        }
    }
    None
}

/// One sample of an hvcc-mode `tabwrite~` (`__hv_tabwrite_stoppable_f`,
/// HvSignalTabwrite.h:76-92 under HV_SIMD_NONE: while the head is not stopped, `b[head] = x; head += 1`; it never stops
/// by itself, the abstraction's `__delay` does) over a table of `n` points in the slot at `base` (its head in word
/// TABW_PH, f32, stopped: TABW_STOPPED; its points from TABW_BUF), recording `x`. `cmd` is the writer's queue cells
/// (`control::HV_TABW_VAL` / `HV_TABW_CMD`): a pending command (the flag not 0) sets the head to the value cell, which
/// the queue left holding the decoded head ([`hv_tabw_decode`]: 1 sets it from the value, 2 stops it; the last
/// message of the sample wins). hvcc writes at any head that is not stopped; the delay stops a head started at
/// `0 <= f <= n` before it reaches `n`, so the
/// guard `head < n` (a head past the table writes nothing) changes no write hvcc makes inside its allocation. `pts`
/// is the word of the first point from `base` (`FilterInstance::tabw_pts`).
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn hv_tabw_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    n: u64,
    pts: u64,
    pts_base: Option<PointerValue<'ctx>>,
    x: FloatValue<'ctx>,
    cmd: Option<PointerValue<'ctx>>,
    nm: &str,
) {
    use inkwell::FloatPredicate as F;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let hp = word(TABW_PH, "hp");
    let h0 = builder
        .build_load(f32t, hp, &format!("{}_h0", nm))
        .unwrap()
        .into_float_value();
    let h1 = match cmd {
        None => h0,
        Some(cp) => {
            let cell = |k: u32, s: &str| {
                unsafe {
                    builder.build_in_bounds_gep(
                        f32t,
                        cp,
                        &[i32t.const_int(k as u64, false)],
                        &format!("{}_{}", nm, s),
                    )
                }
                .unwrap()
            };
            // The queue decodes each command as it stores it (`hv_tabw_decode`): a pending command's value cell holds
            // the head it sets, so a sample with no command pending only tests the flag.
            let fp = cell(pdlang_control::control::HV_TABW_CMD, "cmdp");
            let flag = builder
                .build_load(f32t, fp, &format!("{}_cmd", nm))
                .unwrap()
                .into_float_value();
            let pend = builder
                .build_float_compare(F::UNE, flag, f32t.const_zero(), &format!("{}_pend", nm))
                .unwrap();
            let cur = builder.get_insert_block().expect("a block");
            let bdec = llctx.append_basic_block(func, &format!("{}.dec", nm));
            let bj = llctx.append_basic_block(func, &format!("{}.decj", nm));
            builder.build_conditional_branch(pend, bdec, bj).unwrap();
            builder.position_at_end(bdec);
            let hd = builder
                .build_load(
                    f32t,
                    cell(pdlang_control::control::HV_TABW_VAL, "valp"),
                    &format!("{}_hd", nm),
                )
                .unwrap()
                .into_float_value();
            builder.build_store(fp, f32t.const_zero()).unwrap();
            builder.build_store(hp, hd).unwrap();
            builder.build_unconditional_branch(bj).unwrap();
            builder.position_at_end(bj);
            let h1 = builder.build_phi(f32t, &format!("{}_h1", nm)).unwrap();
            h1.add_incoming(&[(&h0, cur), (&hd, bdec)]);
            h1.as_basic_value().into_float_value()
        }
    };
    // A stopped head or one past the table writes nothing and keeps its value: the write and the step sit behind
    // the branch.
    let rec = builder
        .build_float_compare(
            F::OLT,
            h1,
            f32t.const_float(n as f64),
            &format!("{}_rec", nm),
        )
        .unwrap();
    let bwr = llctx.append_basic_block(func, &format!("{}.wr", nm));
    let bend = llctx.append_basic_block(func, &format!("{}.wrj", nm));
    builder.build_conditional_branch(rec, bwr, bend).unwrap();
    builder.position_at_end(bwr);
    let hi = builder
        .build_float_to_unsigned_int(h1, i32t, &format!("{}_hi", nm))
        .unwrap();
    let bi = builder
        .build_int_add(hi, i32t.const_int(pts, false), &format!("{}_bi", nm))
        .unwrap();
    // The points follow the header in one slot (non-split), or are their own block (B2) at `pts_base`.
    let wp = tabw_word(
        builder,
        i32t,
        pts_base.unwrap_or(base),
        bi,
        &format!("{}_wp", nm),
    );
    builder.build_store(wp, x).unwrap();
    let h2 = builder
        .build_float_add(h1, f32t.const_float(1.0), &format!("{}_h2", nm))
        .unwrap();
    builder.build_store(hp, h2).unwrap();
    builder.build_unconditional_branch(bend).unwrap();
    builder.position_at_end(bend);
}

/// The head an hvcc-mode `tabwrite~` command sets, decoded where the queue stores the command (`queue_gen.rs`): the
/// writer's value cell `val` after a store of `flag` into its command cell. 1 sets the head from the value
/// (`sTabwrite_onMessage`, HvSignalTabwrite.c:30-34: `f >= 0 ? (hv_uint32_t) f : stopped`), 2 stops it; any other
/// value keeps the cell. The last command of a sample wins, as each one overwrites the head.
pub(in crate::lower) fn hv_tabw_decode<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    flag: FloatValue<'ctx>,
    val: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let f32t = module.get_context().f32_type();
    let stopped = f32t.const_float(TABW_STOPPED as f64);
    let st = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(1.0), "hvtabw_st")
        .unwrap();
    let sp = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(2.0), "hvtabw_sp")
        .unwrap();
    let nonneg = builder
        .build_float_compare(F::OGE, val, f32t.const_zero(), "hvtabw_nn")
        .unwrap();
    let trunc = inkwell::intrinsics::Intrinsic::find("llvm.trunc")
        .and_then(|i| i.get_declaration(module, &[f32t.into()]))
        .expect("llvm.trunc.f32");
    let tr = builder
        .build_call(trunc, &[val.into()], "hvtabw_tr")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("a value")
        .into_float_value();
    let sv = builder
        .build_select(nonneg, tr, stopped, "hvtabw_sv")
        .unwrap()
        .into_float_value();
    let a = builder
        .build_select(sp, stopped, val, "hvtabw_spv")
        .unwrap()
        .into_float_value();
    builder
        .build_select(st, sv, a, "hvtabw_h")
        .unwrap()
        .into_float_value()
}

/// The scalar model of [`hv_tabw_sample`] for the unit tests: the table `t` (written in
/// place), the head (`None` = stopped) after this sample's command (`Some(Some(f))` a float into inlet 1, `Some(None)`
/// a stop), one input sample.
#[cfg(test)]
pub(in crate::lower) fn hv_tabw_ref(
    t: &mut [f32],
    head: &mut Option<u64>,
    cmd: Option<Option<f32>>,
    x: f32,
) {
    match cmd {
        Some(Some(f)) => *head = (f >= 0.0).then(|| f.trunc() as u64),
        Some(None) => *head = None,
        None => {}
    }
    if let Some(h) = *head {
        if (h as usize) < t.len() {
            t[h as usize] = x;
            *head = Some(h + 1);
        }
    }
}

/// The samples hvcc's tabwrite~ abstraction lets a start at `onset` write before its
/// `__delay` stops it: `(size - onset) * -1 ...` in f32 as the abstraction computes it (`-`, `* -1`, `/` by
/// `samplerate / 1000`), then `hv_millisecondsToSamples` (HeavyContext.hpp:39: `(hv_uint32_t) (hv_max_f(0.0f, ms) *
/// sampleRate / 1000.0)` in double). The unit tests' reference.
#[cfg(test)]
pub(in crate::lower) fn hv_tabw_len(size: f32, onset: f32, sr: f64) -> u64 {
    let q = (sr as f32) / 1000.0f32;
    let a = onset - size;
    // `[* -1]`: -a is the same IEEE product
    let b = -a;
    let ms = if q != 0.0 { b / q } else { 0.0 };
    ((ms.max(0.0) as f64) * sr / 1000.0) as u64
}

fn refuse_w<T: From<Diag>>(src: &pdparse::Node, why: &str) -> T {
    T::from(
        diag!(
            "`{}` (node {}): {}: {}",
            src.name,
            src.index,
            TABW_REFUSAL,
            why
        )
        .code(Code::TableAccess)
        .at_node(src.index, &src.name),
    )
}

/// The one table name of a `tabwrite~` / reader's arguments, if it names exactly one.
fn table_name(n: &pdparse::Node) -> Option<&str> {
    match n.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => Some(s.as_str()),
        _ => None,
    }
}

/// The table a pd-mode message-driven `tabwrite~` writes, as Pd loads it, or
/// the refusal naming why the writer is not lowered.
pub(in crate::lower) fn tabw_table(
    patch: &Patch,
    writer: &pdparse::Node,
) -> Result<Rc<[f32]>, Diag> {
    let name = match table_name(writer) {
        Some(s) => s.to_string(),
        None => {
            return Err(refuse_w(
                writer,
                "it must name exactly one table (no table, a number or a multichannel writer is not lowered)",
            ))
        }
    };
    let (data, w) = table_of(patch, writer, &name, &[])?;
    if w != Some((writer.index.untyped(), 0.0)) {
        return Err(refuse_w(
            writer,
            "its table is not the one it writes (internal)",
        ));
    }
    Ok(data)
}

/// The other tables a `set` into writer `writer`'s inlet 0 can re-target it at
/// (`pdlang_control::control::pd_tab_set_names_rt` order, the writer's own table excluded; a run-time `set $k` makes
/// every declared table a candidate), each with the table as Pd loads it.
/// Empty when no `set` box re-targets the writer. A candidate is lowered only when it is a read-only patch table:
/// a candidate another signal `tabwrite~` writes, a control `tabwrite` / `array` writes, or any other writer / sender
/// addresses is refused (two writers, or a run-time-written candidate the writer would also record into — not
/// built). Scope: a control-written candidate is left refused; the reader half handles those.
pub(in crate::lower) fn tabw_alts(
    patch: &Patch,
    writer: &pdparse::Node,
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<WriterAlts, Diag> {
    // No `set` box wired to the writer: no candidates (keeps today's single-table writer unchanged).
    let has_set = patch.edges.iter().any(|e| {
        e.dst_node == writer.index
            && e.dst_inlet == InletIdx::new(0)
            && patch
                .node(e.src_node)
                .map(|s| pdlang_control::control::pd_sigset_box(patch, s))
                .unwrap_or(false)
    });
    if !has_set {
        return Ok(Vec::new());
    }
    let own = table_name(writer).map(|s| s.to_string());
    let mut out = Vec::new();
    // A run-time `set $k` makes each declared table the id analysis reaches a candidate (the narrowed list the
    // control layer computed, `tabsel_candidates`; the queue's selector indices use the same
    // list); an id no declared table binds selects the index past the last candidate, where `tabw_sample_sel`
    // records nothing.
    for cand in tabsel_candidates(patch, writer, tabsel_names)?
        .into_iter()
        .filter(|c| Some(c) != own.as_ref())
    {
        // The candidate must be a read-only patch table: `table_of` refuses any run-time writer or addresser of it
        // (another `tabwrite~`, a control `tabwrite` / `array`, a `send` / `qlist`). A candidate the writer itself
        // writes is impossible (its own table was filtered out).
        // The candidate must be a read-only patch table: `table_of` refuses any run-time writer or addresser of it
        // (another `tabwrite~`, a control `tabwrite` / `array`, a `send` / `qlist`). A candidate the writer itself
        // writes is impossible (its own table was filtered out), BUT `table_of` reports THIS writer as the
        // candidate's `set`-writer (`tabw_set_writer` points a reader of the candidate back at this slot); that
        // self-reference is expected, not a two-writer conflict, so accept `cw == this writer`.
        let (cd, cw) = table_of(patch, writer, &cand, tabsel_names).map_err(|_| {
            refuse_w::<Diag>(
                writer,
                &format!(
                    "re-targeted by a `set` over table `{}`, which is written at run time by another object (two \
                     writers, or a run-time-written candidate; a `set` over such a table is not built)",
                    cand
                ),
            )
        })?;
        if cw.is_some() && cw.map(|(n, _)| n) != Some(writer.index.untyped()) {
            return Err(refuse_w(
                writer,
                &format!(
                    "re-targeted by a `set` over table `{}`, which a `tabwrite~` writes (two writers of one table \
                     are not lowered)",
                    cand
                ),
            ));
        }
        out.push((cand, cd));
    }
    Ok(out)
}

/// libpd / pdlang mode: does Pd run the writer `w` before every one of its `readers` (`tabread~` / `tabread4~` /
/// `tabreceive~` boxes, by `ord`, [`delay::pd_dsp_order_tab`])? Then the readers see the whole tick's writes
/// (docs/DESIGN-block-unit.md BT5b4c, BT5b12), which the cut tick gives by running the writer's input and stores in its
/// own segment before the readers' (`unit::build_plan`): a reader of the last segment, and a `tabreceive~` of a `block~`
/// region that runs after the writer's segment, reads the committed table. A reader of another class (`tabosc4~`, `tabplay~`), a reader
/// the order does not place and a mix of readers before and after the writer are not this case: they keep the refusal
/// of [`tabw_writer`].
fn tabw_early_readers(patch: &Patch, w: &pdparse::Node, readers: &[usize], ord: &[usize]) -> bool {
    let pos = |n: usize| ord.iter().position(|x| *x == n);
    let Some(wp) = pos(w.index.untyped()) else {
        return false;
    };
    patch.compat.rules().table_model() == TableModel::Pd
        && !readers.is_empty()
        && readers.iter().all(|r| {
            matches!(patch.node(NodeId::from_untyped(*r)), Some(n) if matches!(n.name.as_str(), "tabread~" | "tabread4~" | "tabreceive~"))
                && matches!(pos(*r), Some(rp) if rp > wp)
        })
}

/// libpd / pdlang mode: is the writer `w` one Pd runs before all the readers of its table (see
/// [`tabw_early_readers`])?
pub(in crate::lower) fn tabw_early(patch: &Patch, w: &pdparse::Node) -> bool {
    let Some(name) = table_name(w) else {
        return false;
    };
    let readers: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && matches!(
                    n.name.as_str(),
                    "tabread~" | "tabread4~" | "tabosc4~" | "tabplay~" | "tabreceive~"
                )
                && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
        })
        .map(|n| n.index.untyped())
        .collect();
    match crate::lower::delay::pd_dsp_order_tab(patch) {
        Some(ord) => tabw_early_readers(patch, w, &readers, &ord),
        None => false,
    }
}

/// The message-driven `tabwrite~` that writes the table `name`, checked (one writer, top
/// level, one inlet, its readers before it in Pd's DSP order), or `None` when no message-driven writer names it (a
/// writer that takes no message never records: the table stays as loaded).
fn tabw_writer(
    patch: &Patch,
    src: &pdparse::Node,
    name: &str,
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<WriterSlot, Diag> {
    let tw: Vec<&pdparse::Node> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && n.name == "tabwrite~"
                && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
        })
        .collect();
    if tw.len() > 1 {
        return Err(refuse_w(
            src,
            &format!(
                "table `{}` has {} writers (nodes {} and {}; two writers of one table are not lowered)",
                name,
                tw.len(),
                tw[0].index,
                tw[1].index
            ),
        ));
    }
    let Some(w) = tw.first().copied() else {
        // No `tabwrite~` names `name` directly, but a writer may `set`-re-target it. Find the
        // unique such writer and return its candidate slot discriminator; the reader then reads that slot.
        return tabw_set_writer(patch, src, name, tabsel_names);
    };
    if !pdlang_control::control::q_tabw_target(patch, w) {
        return Ok(None);
    }
    if table_name(w) != Some(name) {
        return Err(refuse_w(
            w,
            "it names more than one table (a multichannel writer is not lowered)",
        ));
    }
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == w.index && e.dst_inlet > InletIdx::new(0)) || e.src_node == w.index
    }) {
        return Err(refuse_w(
            w,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (Pd's tabwrite~ has \
                 one inlet and no outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
            ),
        ));
    }
    if let Some(r) = patch.nodes.iter().find(|n| {
        n.kind == NodeKind::Object
            && n.name == "tabread"
            && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
    }) {
        return Err(refuse_w(
            w,
            &format!(
                "table `{}` is also read by a control `tabread` (node {}), which pdlang reads at compile time",
                name, r.index
            ),
        ));
    }
    let readers: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && matches!(
                    n.name.as_str(),
                    "tabread~" | "tabread4~" | "tabosc4~" | "tabplay~" | "tabreceive~"
                )
                && n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
        })
        .map(|n| n.index.untyped())
        .collect();
    if !readers.is_empty() {
        let Some(ord) = crate::lower::delay::pd_dsp_order_tab(patch) else {
            return Err(refuse_w(
                w,
                &format!(
                    "table `{}`: Pd's DSP order of this patch is not modelled, so whether its readers run before \
                     the writer is not known",
                    name
                ),
            ));
        };
        let pos = |n: usize| ord.iter().position(|x| *x == n);
        let wp = pos(w.index.untyped());
        // Every reader after the writer (`tabw_early`): the writer runs first in the tick and the reader sees the whole
        // tick's writes, which the writer's own segment of the cut tick provides.
        let early = tabw_early_readers(patch, w, &readers, &ord);
        for r in readers.iter().filter(|_| !early) {
            match (pos(*r), wp) {
                (Some(rp), Some(wp)) if rp < wp => {}
                (Some(_), Some(_)) => {
                    // A writer in a plain sub-patch is one box of its parent's sort, at the sub-patch's `#N canvas`
                    // line (measured on libpd, docs/DESIGN-block-unit.md "BT5b3 Design"): the same order, so the same
                    // shape stays out.
                    let nested = if w.index >= NodeId::from_untyped(pdparse::SUB_BASE) {
                        "; the writer is in a sub-patch, which Pd sorts as one box of its parent created at its \
                         `#N canvas` line: a sub-patch created after the reader runs its writer chain first, and \
                         the reader sees the writer's samples of the same tick"
                    } else {
                        ""
                    };
                    return Err(refuse_w(
                        w,
                        &format!(
                            "table `{}`: Pd runs the writer before its reader (node {}) in the DSP chain, so the \
                             reader sees the whole tick's writes, which pdlang's per-sample body cannot produce (it \
                             would need the writer's chain evaluated for the whole tick before the reader){}",
                            name, r, nested
                        ),
                    ));
                }
                _ => {
                    return Err(refuse_w(
                        w,
                        &format!(
                            "table `{}`: the writer or its reader (node {}) is not in Pd's modelled DSP order",
                            name, r
                        ),
                    ))
                }
            }
        }
    }
    Ok(Some((w.index.untyped(), 0.0)))
}

/// A reader reads table `name` that no `tabwrite~` names directly; find the unique writer a
/// `set` re-targets at `name` (constant or run-time, so the reader must read that writer's candidate slot), its slot discriminator
/// `k + 1` (its index in [`tabw_alts`]), or `None` when no writer `set`-targets `name`. Requires the reader to run
/// before the writer in Pd's DSP order (the reader sees the write only from the next tick), the writer to be lowered
/// (`q_tabw_target`), and at most one such writer.
fn tabw_set_writer(
    patch: &Patch,
    src: &pdparse::Node,
    name: &str,
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<WriterSlot, Diag> {
    let mut hit: WriterSlot = None;
    for w in &patch.nodes {
        if w.kind != NodeKind::Object || w.name != "tabwrite~" {
            continue;
        }
        if !pdlang_control::control::q_tabw_target(patch, w) {
            continue;
        }
        // Candidate slot index WITHOUT resolving each candidate's table: `tabw_alts` would call `table_of` ->
        // `tabw_writer` -> back into `tabw_set_writer` for a candidate this writer also `set`s, so use the candidate
        // NAME list (own at position 0, each alt at `k + 1`) directly. The narrowed
        // list the control layer computed (`tabsel_candidates`), so the position here matches `tabw_alts`'s
        // enumeration exactly and a reader of a table outside the writer's id range does not resolve to its slot. The
        // candidate set's validity (a control-written or two-writer candidate) is enforced when the writer itself is
        // lowered (`tabw_alts`); a reader resolving here to a slot the writer then refuses makes the whole patch refused.
        let names = tabsel_candidates(patch, w, tabsel_names)?;
        let Some(disc) = names.iter().position(|c| c == name).filter(|p| *p > 0) else {
            continue;
        };
        if hit.is_some() {
            return Err(refuse(
                src,
                &format!(
                    "table `{}` is `set`-re-targeted by more than one `tabwrite~` (two writers of one table are not \
                     lowered)",
                    name
                ),
            ));
        }
        // The reader must run before the writer in Pd's DSP order (a per-sample body cannot show the whole tick's
        // writes to a reader Pd runs after the writer). When `src` IS this writer (`tabw_alts` resolving the
        // writer's own candidate, not a real reader), there is no reader/writer order to check: return the slot.
        if src.index == w.index {
            hit = Some((w.index.untyped(), disc as f32));
            continue;
        }
        let Some(ord) = crate::lower::delay::pd_dsp_order_tab(patch) else {
            return Err(refuse(
                src,
                &format!(
                    "table `{}`: Pd's DSP order of this patch is not modelled, so whether the reader runs before \
                     its `set`-writer (node {}) is not known",
                    name, w.index
                ),
            ));
        };
        let pos = |n: usize| ord.iter().position(|x| *x == n);
        match (pos(src.index.untyped()), pos(w.index.untyped())) {
            (Some(rp), Some(wp)) if rp < wp => {}
            (Some(_), Some(_)) => {
                return Err(refuse(
                    src,
                    &format!(
                        "table `{}`: Pd runs the `set`-writer (node {}) before this reader in the DSP chain, so the \
                         reader sees the whole tick's writes, which pdlang's per-sample body cannot produce (it would \
                         need the writer's chain evaluated for the whole tick before the reader)",
                        name, w.index
                    ),
                ))
            }
            _ => {
                return Err(refuse(
                    src,
                    &format!(
                        "table `{}`: the reader or its `set`-writer (node {}) is not in Pd's modelled DSP order",
                        name, w.index
                    ),
                ))
            }
        }
        hit = Some((w.index.untyped(), disc as f32));
    }
    Ok(hit)
}

/// The table `name` that `src` (a pd-mode reader or writer) uses, as Pd sizes and fills it at load, and its
/// message-driven writer if any; or the refusal naming why it is not lowered.
fn table_of(
    patch: &Patch,
    reader: &pdparse::Node,
    name: &str,
    tabsel_names: &[(usize, Vec<String>)],
) -> Result<TableData, Diag> {
    table_of_skip(patch, reader, name, tabsel_names, &[])
}

/// [`table_of`] that does not count the nodes `sent_by` as writers of the table (the `tabsend~` the caller, a `tabsend~`
/// or a `tabreceive~` of the table it writes, checks, and the `const` sends into the sender's queue cells).
fn table_of_skip(
    patch: &Patch,
    reader: &pdparse::Node,
    name: &str,
    tabsel_names: &[(usize, Vec<String>)],
    sent_by: &[usize],
) -> Result<TableData, Diag> {
    let name = name.to_string();
    let writer = tabw_writer(patch, reader, &name, tabsel_names)?;
    let skip = patch
        .nodes
        .iter()
        .find(|n| {
            n.kind == NodeKind::Object
                && n.name == "tabwrite~"
                && n.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if *s == name))
        })
        .map(|n| n.index.untyped());
    let writes = pd_writer_of_skip(
        patch,
        &name,
        &skip
            .into_iter()
            .chain(sent_by.iter().copied())
            .collect::<Vec<_>>(),
    );
    if let Some((n, why)) = writes {
        // A `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` over a table a `tabsend~` writes would see all 64 new points
        // from the tick's first sample, as Pd's `tabsend~` writes them in one call.
        let sent = patch
            .node(NodeId::from_untyped(n))
            .map(|w| w.kind == NodeKind::Object && w.name == "tabsend~")
            .unwrap_or(false);
        let more = if sent && reader.name != "tabsend~" && reader.name != "tabreceive~" {
            " every tick, and only a `tabreceive~` is lowered over such a table: Pd's `tabsend~` writes the tick's 64 \
             points in one call, so this reader would see all of them from the tick's first sample, which a \
             per-sample body cannot show"
        } else {
            ""
        };
        return Err(refuse(
            reader,
            &format!("table `{}`: {} (node {}){}", name, why, n, more),
        ));
    }
    let mut found: Vec<Vec<f32>> = Vec::new();
    for a in &patch.arrays {
        if a.name != name {
            if a.name.split(' ').next() == Some(name.as_str()) {
                return Err(refuse(
                    reader,
                    &format!(
                        "table `{}`: an `#X array` name with a space is not lowered",
                        name
                    ),
                ));
            }
            continue;
        }
        let size = pd_atom_f32(&a.size).and_then(pd_int).ok_or_else(|| {
            refuse::<Diag>(
                reader,
                &format!(
                    "table `{}`: the `#X array` size `{}` is not a number Pd sizes",
                    name, a.size
                ),
            )
        })?;
        let n = if size <= 0 { 100 } else { size } as u64;
        if n > pdlang_control::control::MAX_TABLE_LEN {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}`: {} points is more than the {} pdlang lowers",
                    name,
                    n,
                    pdlang_control::control::MAX_TABLE_LEN
                ),
            ));
        }
        let mut v = Vec::with_capacity(n as usize);
        for t in a.values.iter().take(n as usize) {
            v.push(pd_atom_f32(t).ok_or_else(|| {
                refuse::<Diag>(
                    reader,
                    &format!(
                        "table `{}`: the `#A` value `{}` is not a finite number",
                        name, t
                    ),
                )
            })?);
        }
        v.resize(n as usize, 0.0);
        found.push(v);
    }
    for t in &patch.nodes {
        if t.kind != NodeKind::Object || t.name != "table" {
            continue;
        }
        if !matches!(t.args.first(), Some(Arg::Sym(s)) if *s == name) {
            continue;
        }
        let size = match t.args.get(1..) {
            Some([]) | None => 0,
            Some([Arg::Num(f)]) => pd_int(*f as f32).ok_or_else(|| {
                refuse::<Diag>(
                    reader,
                    &format!(
                        "table `{}`: the `table` size {} is outside Pd's int range",
                        name, f
                    ),
                )
            })?,
            Some(_) => {
                return Err(refuse(
                    reader,
                    &format!(
                        "table `{}`: `table` takes NAME [SIZE] (other arguments are not lowered)",
                        name
                    ),
                ))
            }
        };
        let n = if size < 1 { 100 } else { size } as u64;
        if n > pdlang_control::control::MAX_TABLE_LEN {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}`: {} points is more than the {} pdlang lowers",
                    name,
                    n,
                    pdlang_control::control::MAX_TABLE_LEN
                ),
            ));
        }
        found.push(vec![0.0; n as usize]);
    }
    let mut data = match found.len() {
        1 => found.pop().unwrap_or_default(),
        0 => {
            return Err(refuse(
                reader,
                &format!(
                    "no `#X array` or `table` named `{}` in the patch (Pd: \"no such array\"; an abstraction's or a \
                     run-time table is not lowered)",
                    name
                ),
            ))
        }
        k => {
            return Err(refuse(
                reader,
                &format!(
                    "{} tables are named `{}` (Pd warns \"multiply defined\" and which one a reader finds is not modelled)",
                    k, name
                ),
            ))
        }
    };
    // A `const` fill sent at load (`loadfill_of`) is the table's content from the first tick.
    if let Some(v) = loadfill_of(patch, &name) {
        data.iter_mut().for_each(|p| *p = v);
    }
    // The control layer folds a control `tabread` of a table at compile time with hvcc's table (prims.rs
    // `table_defs`); where that is not Pd's table both cannot be right at once. A table one `tabsend~` writes is queue
    // cells holding Pd's load-time points for its control `tabread` (`pd_sendtab_init`), which then folds nothing.
    let sent_cells = pdlang_control::control::pd_sendtab_sender(patch, &name).is_some();
    let ctl_reads = !sent_cells
        && patch.nodes.iter().any(|n| {
            n.kind == NodeKind::Object
                && n.name == "tabread"
                && matches!(n.args.first(), Some(Arg::Sym(s)) if *s == name)
        });
    if ctl_reads {
        let same = pdlang_control::control::table_defs(patch)
            .ok()
            .and_then(|d| d.into_iter().find(|d| d.name == name))
            .map(|d| {
                d.init.len() == data.len()
                    && d.init
                        .iter()
                        .zip(data.iter())
                        .all(|(a, b)| a.to_bits() == b.to_bits())
            })
            .unwrap_or(false);
        if !same {
            return Err(refuse(
                reader,
                &format!(
                    "table `{}` is also read by a control `tabread`, which pdlang reads with hvcc's table contents, \
                     and Pd's differ",
                    name
                ),
            ));
        }
    }
    Ok((data.into(), writer))
}

/// The first object of `patch` that may write the table `name` at run time (or at load), with the reason; `skip` is
/// the `tabwrite~` that names it (checked by [`tabw_writer`] instead). `ctl`, the
/// table is a run-time-written queue table, whose control `tabwrite` / `array` boxes naming it are the queue's.
fn writer_of(patch: &Patch, name: &str, skip: Option<usize>, ctl: bool) -> Option<(usize, String)> {
    writer_of_skip(patch, name, &skip.into_iter().collect::<Vec<_>>(), ctl)
}

/// [`writer_of`] that passes over every node of `skip` (a `tabsend~` the caller checks itself, besides the `tabwrite~`).
/// A `tabsend~` with no argument writes nothing (Pd's empty array name), so it is no writer of any table.
fn writer_of_skip(patch: &Patch, name: &str, skip: &[usize], ctl: bool) -> Option<(usize, String)> {
    writer_of_fill(patch, name, skip, ctl, false, false)
}

/// hvcc mode's [`writer_of`]: hvcc gives a table no receiver (pd2hv's PdTableObject.py `to_hv` emits a `table` with
/// no name binding; hv2ir's HeavyGraph.py `group_control_receivers` groups only `__receive` objects under a name), so
/// an `[s NAME]` or a message box's `; NAME ...` part addressed to the table's name reaches only the `[r NAME]` boxes
/// of that name and changes no point of the table: neither is a writer. Every other writer the pd modes see stays one.
/// `skip`: the writers the caller checks itself (a `tabwrite~`, the control `tabwrite` boxes of a queue cell table).
fn hv_writer_of(patch: &Patch, name: &str, skip: &[usize]) -> Option<(usize, String)> {
    writer_of_fill(patch, name, skip, false, false, true)
}

/// The pd modes' [`writer_of_skip`]: a `[loadbang] -> [const V( -> [s NAME]` fill ([`loadfill_of`]) is no run-time
/// writer, the table is `V` throughout from the first tick.
fn pd_writer_of_skip(patch: &Patch, name: &str, skip: &[usize]) -> Option<(usize, String)> {
    writer_of_fill(patch, name, skip, false, true, false)
}

/// The value the table `name` holds from the first tick when the only messages sent to it are Pd's array method
/// `const` (`g_array.c` `garray_const`: every point set to the argument, 0 with none) from a `[msg( ` box fed by
/// `[loadbang]` alone through `[s NAME]` / `[send NAME]` boxes, which all send the same value. `loadbang` runs before the
/// first DSP tick, so no reader sees the loaded points. `None` when no such send names the table or one of them is
/// anything else (a message that is not `const`, a second source, a placeholder for another sender). The control layer
/// decides it (`pdlang_control::control::pd_loadfill_of`), so a table it fills is no run-time queue table there.
pub(in crate::lower) fn loadfill_of(patch: &Patch, name: &str) -> Option<f32> {
    pdlang_control::control::pd_loadfill_of(patch, name)
}

/// Vanilla control classes that output nothing of a `set` message (none has a `set` or `anything` method: Pd posts
/// "no method for 'set'"; a `floatatom`, an `f` here, stores the value and outputs nothing, `gatom_set`).
const SET_STOPPERS: &[&str] = &[
    "f", "float", "int", "i", "+", "-", "*", "/", "pow", "max", "min", "==", "!=", ">", "<", ">=",
    "<=", "&&", "||", "&", "|", "<<", ">>", "%", "mod", "div", "clip", "moses", "mtof", "ftom",
    "dbtorms", "rmstodb", "powtodb", "dbtopow", "sqrt", "abs", "exp", "log", "wrap", "sin", "cos",
    "tan", "atan", "atan2", "line", "line~", "vline~", "sig~", "metro", "del", "delay", "random",
    "change", "swap",
];

/// Whether the messages of the `set` message box `m` may reach a table object (a writer, or a reader a `set`
/// re-targets): a walk from `m` along its wires, through every box that may pass a message on (any class but
/// [`SET_STOPPERS`]), through each `s` / `send` and `;` part of a message box to the `r` / `receive` boxes of its
/// name. A send whose name is chosen at run time, a name some other box binds (a table, a `value`), or a class that
/// sends to names at run time ([`RUNTIME_SENDERS`]) counts as a reach: its path is not known.
fn set_box_may_retarget(patch: &Patch, m: &pdparse::Node) -> bool {
    let receivers = |name: &str| -> Option<Vec<usize>> {
        let mut v = Vec::new();
        for n in &patch.nodes {
            if n.kind != NodeKind::Object
                || !n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name))
            {
                continue;
            }
            match n.name.as_str() {
                "r" | "receive" if n.args.len() == 1 => v.push(n.index.untyped()),
                "s" | "send" => {}
                _ => return None,
            }
        }
        Some(v)
    };
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![m.index.untyped()];
    while let Some(i) = todo.pop() {
        if !seen.insert(i) {
            continue;
        }
        let Some(n) = patch.node(NodeId::from_untyped(i)) else {
            return true;
        };
        let nm = n.name.as_str();
        if n.kind == NodeKind::Object {
            if i != m.index.untyped()
                && (TABLE_WRITERS.contains(&nm)
                    || nm.starts_with("tab")
                    || nm.starts_with("array")
                    || RUNTIME_SENDERS.contains(&nm))
            {
                return true;
            }
            if SET_STOPPERS.contains(&nm) {
                continue;
            }
            if matches!(nm, "s" | "send") {
                let name = match n.args.as_slice() {
                    [Arg::Sym(s)] if !s.contains('$') => s.as_str(),
                    _ => return true,
                };
                if patch.edges.iter().any(|e| {
                    e.dst_node == NodeId::from_untyped(i) && e.dst_inlet == InletIdx::new(1)
                }) {
                    return true;
                }
                match receivers(name) {
                    Some(r) => todo.extend(r),
                    None => return true,
                }
            }
        }
        if n.kind == NodeKind::Placeholder && nm == "msg" {
            let mut after_semi = false;
            for t in &n.body {
                if after_semi {
                    if t.contains('$') {
                        return true;
                    }
                    match receivers(t.trim_end_matches(['\\', ',', ';'])) {
                        Some(r) => todo.extend(r),
                        None => return true,
                    }
                }
                after_semi = t.ends_with(';');
            }
        }
        todo.extend(
            patch
                .edges
                .iter()
                .filter(|e| e.src_node == NodeId::from_untyped(i))
                .map(|e| e.dst_node.untyped()),
        );
    }
    false
}

fn writer_of_fill(
    patch: &Patch,
    name: &str,
    skip: &[usize],
    ctl: bool,
    fills: bool,
    hv: bool,
) -> Option<(usize, String)> {
    let fill = fills && loadfill_of(patch, name).is_some();
    let names_it = |n: &pdparse::Node| n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
    // A message box of `set NAME` messages wired only to signal readers' inlet 0
    // (`pd_sigset_box`) re-targets those readers and writes no table. A `set` box whose messages reach no table object
    // (`set_box_may_retarget`) re-targets nothing either.
    let has_set_msg = patch.nodes.iter().any(|n| {
        n.kind == NodeKind::Placeholder
            && n.name == "msg"
            && n.body.iter().any(|t| t == "set")
            && !pdlang_control::control::pd_sigset_box(patch, n)
            && set_box_may_retarget(patch, n)
    });
    for n in &patch.nodes {
        if skip.contains(&n.index.untyped()) {
            continue;
        }
        if n.kind == NodeKind::Object && n.name == "tabsend~" && n.args.is_empty() {
            continue;
        }
        if ctl
            && n.kind == NodeKind::Object
            && matches!(n.name.as_str(), "tabwrite" | "array")
            && names_it(n)
        {
            continue;
        }
        match n.kind {
            NodeKind::Object if TABLE_WRITERS.contains(&n.name.as_str()) => {
                if names_it(n) {
                    return Some((n.index.untyped(), format!("`{}` writes it", n.name)));
                }
                if !n.args.iter().any(|a| matches!(a, Arg::Sym(_))) && n.name != "soundfiler" {
                    return Some((
                        n.index.untyped(),
                        format!("`{}` names its table at run time", n.name),
                    ));
                }
                if n.name == "soundfiler" {
                    return Some((
                        n.index.untyped(),
                        "`soundfiler` may load it (its table is named by a message)".into(),
                    ));
                }
                if has_set_msg {
                    return Some((
                        n.index.untyped(),
                        format!("a `set` message box may point `{}` at it", n.name),
                    ));
                }
            }
            NodeKind::Object if RUNTIME_SENDERS.contains(&n.name.as_str()) => {
                return Some((
                    n.index.untyped(),
                    format!("`{}` sends messages named at run time", n.name),
                ));
            }
            NodeKind::Object if matches!(n.name.as_str(), "s" | "send") => {
                if matches!(n.args.first(), Some(Arg::Sym(s)) if s == name) {
                    // A run-time queue table's `const` send fills its cells at message time (the queue's `Fill`).
                    // In hvcc mode the send reaches only the `[r NAME]` boxes ([`hv_writer_of`]).
                    if fill
                        || hv
                        || (ctl
                            && pdlang_control::control::pd_table_send_writes_cells(patch, n, name))
                    {
                        continue;
                    }
                    return Some((
                        n.index.untyped(),
                        format!("`{}` sends a message to it", n.name),
                    ));
                }
                if n.args.is_empty()
                    || patch
                        .edges
                        .iter()
                        .any(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
                {
                    return Some((
                        n.index.untyped(),
                        format!("`{}` names its receiver at run time", n.name),
                    ));
                }
            }
            NodeKind::Placeholder
                if n.name == "msg" && pdlang_control::control::pd_sigset_box(patch, n) => {}
            NodeKind::Placeholder if n.name == "msg" => {
                // A local `symbol NAME` box feeds a `[symbol]` run-time re-target; it is a
                // name source, not a table addresser, so it does not make `NAME` a run-time-written candidate.
                if matches!(n.body.first().map(|s| s.as_str()), Some("symbol")) {
                    continue;
                }
                let mut after_semi = false;
                for t in &n.body {
                    let w = t.trim_end_matches(['\\', ',', ';']);
                    // In hvcc mode a `; NAME ...` part (the name in a receiver's place) reaches only the
                    // `[r NAME]` boxes ([`hv_writer_of`]); the name anywhere else stays an addresser.
                    if w == name && !(hv && after_semi) {
                        return Some((n.index.untyped(), "a message box names it".into()));
                    }
                    if after_semi && t.contains('$') {
                        return Some((
                            n.index.untyped(),
                            "a message box sends to a receiver named at run time".into(),
                        ));
                    }
                    after_semi = t.ends_with(';');
                }
            }
            _ => {}
        }
    }
    None
}

/// The private constant global holding `t`'s points (one per table, shared by its readers).
pub(in crate::lower) fn table_global<'ctx>(
    module: &Module<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    t: &TabSig,
) -> PointerValue<'ctx> {
    let gname = format!(
        "pdlang_tabsig.{}",
        t.name
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b == b'_' {
                (b as char).to_string()
            } else {
                format!("${:02x}", b)
            })
            .collect::<String>()
    );
    if let Some(g) = module.get_global(&gname) {
        return g.as_pointer_value();
    }
    let vals: Vec<FloatValue> = t.data.iter().map(|v| f32t.const_float(*v as f64)).collect();
    let g = module.add_global(f32t.array_type(t.data.len() as u32), None, &gname);
    g.set_linkage(Linkage::Private);
    g.set_constant(true);
    g.set_initializer(&f32t.const_array(&vals));
    g.set_alignment(4);
    g.as_pointer_value()
}

/// x86's `cvtts?2si` of `x` (an f32 or f64): the truncated value inside the int range, INT_MIN for NaN and outside it.
/// The image's libpd.a is the reference on every target, so the same answer is emitted for ARM and wasm too.
fn cvtt_i32<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    lo: f64,
    nm: &str,
) -> IntValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let ft = x.get_type();
    let ge = builder
        .build_float_compare(F::OGT, x, ft.const_float(lo), &format!("{}_ge", nm))
        .unwrap();
    let lt = builder
        .build_float_compare(
            F::OLT,
            x,
            ft.const_float(2147483648.0),
            &format!("{}_lt", nm),
        )
        .unwrap();
    let ok = builder.build_and(ge, lt, &format!("{}_ok", nm)).unwrap();
    let i = builder
        .build_float_to_signed_int(x, i32t, &format!("{}_i", nm))
        .unwrap();
    builder
        .build_select(
            ok,
            i,
            i32t.const_int(0x8000_0000, false),
            &format!("{}_cvt", nm),
        )
        .unwrap()
        .into_int_value()
}

/// The pd-mode `tabread4~` split of an f32 read position `x`: `(i, x - (float)i, low)`, bit-exact against Pd's
/// `findex = (double)x; index = findex; if (index < 1) ...; frac = findex - index` as libpd.a computes it.
///
/// - `index`: cvttsd2si of `(double)x` (exact) is trunc(x) for |x| < 2^31 and INT_MIN for NaN and |x| >= 2^31, so
///   Pd's `index < 1` holds exactly for x < 1, NaN and x >= 2^31. `i` is `fptoui.sat(x)` read as signed: 0 for
///   x < 1 and NaN, trunc(x) for 1 <= x < 2^31, and for x >= 2^31 an unsigned value of 2^31 or more (UINT_MAX from
///   2^32 up), negative as signed. So `low` is `i < 1`, and wherever it is false `i` is Pd's index.
/// - `frac`: in the branch that uses it (1 <= i <= maxindex) `(float)i` is exact (`i` is the truncation of an f32)
///   and `x - (float)i` is exact (its bits are a subset of x's), so it equals `(float)((double)x - i)`. Outside
///   that branch the caller replaces it by 0 or 1.
///
/// On ARM the saturating conversion is the `vcvt` alone (no range compare, `vmrs` or INT_MIN select per sample),
/// and `low` is the compare that clamps the index to 1: the two clamps are one compare each.
fn tr4_split_f32<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
) -> (IntValue<'ctx>, FloatValue<'ctx>, IntValue<'ctx>) {
    use inkwell::IntPredicate as I;
    let sat = module
        .get_function("llvm.fptoui.sat.i32.f32")
        .unwrap_or_else(|| {
            let ty = i32t.fn_type(&[f32t.into()], false);
            module.add_function("llvm.fptoui.sat.i32.f32", ty, None)
        });
    let i = builder
        .build_call(sat, &[x.into()], "tr4_i")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("a value")
        .into_int_value();
    let id = builder
        .build_signed_int_to_float(i, f32t, "tr4_if")
        .unwrap();
    let fr = builder.build_float_sub(x, id, "tr4_fr").unwrap();
    let low = builder
        .build_int_compare(I::SLT, i, i32t.const_int(1, false), "tr4_lo")
        .unwrap();
    (i, fr, low)
}

/// The pd modes' `tabread~` index of an f32 `x` before Pd's clamps (`if (index < 0) index = 0; else if (index >
/// maxindex) index = maxindex`): `fptoui.sat(x)` read as signed. x86's `cvttss2si` gives trunc(x) for |x| < 2^31 and
/// INT_MIN for NaN and |x| >= 2^31; the saturating form gives trunc(x) for 0 <= x < 2^31, 0 for NaN and x < 1, and
/// for x >= 2^31 an unsigned value of 2^31 or more (UINT_MAX from 2^32 up), negative as signed. Where the two
/// differ, both are negative or 0, which the first clamp takes to 0, so the clamped index is the same for every f32
/// (checked on 1,531,188 patterns x 6 table lengths, docs/OWL-PROFILING.md 29.3). On ARM it is the `vcvt` alone: no
/// range compare, `vmrs` or INT_MIN select per sample.
fn tabread_index<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
) -> IntValue<'ctx> {
    let sat = module
        .get_function("llvm.fptoui.sat.i32.f32")
        .unwrap_or_else(|| {
            let ty = i32t.fn_type(&[f32t.into()], false);
            module.add_function("llvm.fptoui.sat.i32.f32", ty, None)
        });
    builder
        .build_call(sat, &[x.into()], "tr_i")
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("a value")
        .into_int_value()
}

fn load_at<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    g: PointerValue<'ctx>,
    i: IntValue<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    let p = unsafe { builder.build_in_bounds_gep(f32t, g, &[i], &format!("{}_p", nm)) }.unwrap();
    builder.build_load(f32t, p, nm).unwrap().into_float_value()
}

/// [`tabsig_sample`] of a reader a constant `set` can re-target: the read of its own table
/// (`buf`), then each candidate's read (`TabSig::alts`, its queue cells), picked by the reader's selector cell
/// (`QueueRt::tabo_words`, node `node`: 0 its own table, `k + 1` candidate `k`) with one `select` chain, no branch.
/// Each read is clamped to its own table's length. Without candidates it is [`tabsig_sample`].
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabsig_read_sel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    x: FloatValue<'ctx>,
    onset: Option<FloatValue<'ctx>>,
    buf: Option<PointerValue<'ctx>>,
    qrt: Option<&QueueRt<'ctx>>,
    node: MemoKey,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as F;
    // A table `array size` resizes at run time is read at its current length.
    let len = mtab_len(builder, qrt, t);
    // hvcc mode's reader: a `hv.` table, or a table hvcc's queue holds in cells (its plain name; the pd modes' queue
    // has its Pd-time part, `QueueRt::pd`).
    let hv_cells = |t: &TabSig| {
        qrt.is_some_and(|q| q.pd.is_none() && q.mtab_words.iter().any(|(n, _, _)| *n == t.name))
    };
    let hv = hv_named(t) || hv_cells(t);
    let own = tabsig_sample_mode(module, builder, f32t, i32t, t, x, onset, buf, len, hv);
    if t.alts.is_empty() {
        return own;
    }
    let q = qrt.expect("a re-targeted reader is lowered on the run-time queue");
    let (_, w) = q
        .tabo_words
        .iter()
        .find(|(n, _)| MemoKey::node(*n) == node)
        .expect("a re-targeted reader has a selector cell");
    let sp = super::super::queue_init::qwc(builder, q.base, *w, "tabsel_p");
    let sel = builder
        .build_load(f32t, sp, "tabsel")
        .unwrap()
        .into_float_value();
    let mut v = own;
    for (k, a) in t.alts.iter().enumerate() {
        // A run-time `set $k`'s "no such array" sentinel (empty `data`) reads 0.
        let vk = if a.data.is_empty() {
            f32t.const_zero()
        } else {
            tabsig_sample_mode(
                module,
                builder,
                f32t,
                i32t,
                a,
                x,
                onset,
                mtab_buf(builder, qrt, a),
                mtab_len(builder, qrt, a),
                hv_named(a) || hv_cells(a),
            )
        };
        let hit = builder
            .build_float_compare(
                F::OEQ,
                sel,
                f32t.const_float((k + 1) as f64),
                &format!("tabsel_is{}", k + 1),
            )
            .unwrap();
        v = builder
            .build_select(hit, vk, v, &format!("tabsel_v{}", k + 1))
            .unwrap()
            .into_float_value();
    }
    v
}

/// One sample of `tabread~` (`onset` None) or `tabread4~` over `t` at index `x` (+ `onset`; `None`: no onset, or a
/// constant +-0 one, split in f32). `buf`: the table's
/// run-time points (a written table's slot from [`TABW_BUF`]); `None` reads the constant global.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabsig_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    x: FloatValue<'ctx>,
    onset: Option<FloatValue<'ctx>>,
    buf: Option<PointerValue<'ctx>>,
) -> FloatValue<'ctx> {
    tabsig_sample_len(module, builder, f32t, i32t, t, x, onset, buf, None)
}

/// [`tabsig_sample`] over a table whose current length is `len` (an i32 from 1 to `t.data`'s length, [`mtab_len`]);
/// `None`: `t.data`'s length. The points from `len` up are never read. (The unit tests' entry; the lowering calls
/// [`tabsig_read_sel`], which also tells hvcc mode's readers by the queue.)
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabsig_sample_len<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    x: FloatValue<'ctx>,
    onset: Option<FloatValue<'ctx>>,
    buf: Option<PointerValue<'ctx>>,
    len: Option<IntValue<'ctx>>,
) -> FloatValue<'ctx> {
    let hv = hv_named(t);
    tabsig_sample_mode(module, builder, f32t, i32t, t, x, onset, buf, len, hv)
}

/// Whether `t` is the table of an hvcc-mode reader by its name: resolve.rs `resolve_hv_tabread` names a table nothing
/// writes at run time, or one an hvcc-mode `tabwrite~` writes, `hv.<name>`. (A table control `tabwrite` boxes write
/// keeps its own name: [`tabsig_read_sel`] tells it by the queue.)
fn hv_named(t: &TabSig) -> bool {
    t.name.starts_with("hv.")
}

/// [`tabsig_sample_len`], `hv` saying whether the reader is hvcc mode's integral read, whose IR keeps x86's
/// conversion (hvcc mode's IR moves only for a parity fix); the pd modes' `tabread~` index takes the saturating
/// conversion ([`tabread_index`]).
#[allow(clippy::too_many_arguments)]
fn tabsig_sample_mode<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    x: FloatValue<'ctx>,
    onset: Option<FloatValue<'ctx>>,
    buf: Option<PointerValue<'ctx>>,
    len: Option<IntValue<'ctx>>,
    hv: bool,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let n = t.data.len() as u64;
    // `len - k`, or the constant `n - k` of a table of fixed length.
    let less = |k: u64, nm: &str| match len {
        Some(l) => builder
            .build_int_sub(l, i32t.const_int(k, false), nm)
            .unwrap(),
        None => i32t.const_int(n - k, false),
    };
    if !t.interp {
        let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
        let max = less(1, "tr_max");
        // `int index = *in` (cvttss2si; f32 has no value in (-2^31 - 1, -2^31)); the pd modes' saturating form
        // gives the same index once clamped ([`tabread_index`]).
        let i = if hv {
            cvtt_i32(builder, i32t, x, -2147483649.0, "tr")
        } else {
            tabread_index(module, builder, f32t, i32t, x)
        };
        let neg = builder
            .build_int_compare(I::SLT, i, i32t.const_zero(), "tr_neg")
            .unwrap();
        let hi = builder.build_int_compare(I::SGT, i, max, "tr_hi").unwrap();
        let i1 = builder
            .build_select(hi, max, i, "tr_min")
            .unwrap()
            .into_int_value();
        let i2 = builder
            .build_select(neg, i32t.const_zero(), i1, "tr_idx")
            .unwrap()
            .into_int_value();
        return load_at(builder, f32t, g, i2, "tr_v");
    }
    // tabread4~: a table of fewer than 4 points outputs zeros (`maxindex = n - 3 < 1`). A resized table's capacity
    // bounds its length.
    if n < 4 {
        return f32t.const_zero();
    }
    let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
    // At a current length under 4 the reads below run at index 1 (inside the capacity) and the output is 0.
    let short = len.map(|l| {
        builder
            .build_int_compare(I::SLT, l, i32t.const_int(4, false), "tr4_short")
            .unwrap()
    });
    let maxi = match short {
        Some(s) => builder
            .build_select(s, i32t.const_int(1, false), less(3, "tr4_max"), "tr4_maxi")
            .unwrap()
            .into_int_value(),
        None => less(3, "tr4_max"),
    };
    // `i`: Pd's `index` wherever `low` is false; `fr`: `frac` wherever neither clamp replaces it; `low`: Pd's
    // `index < 1` branch.
    let (i, fr, low) = match onset {
        // No onset (the caller passes `None` for a constant +-0 onset) splits the read position in f32
        // ([`tr4_split_f32`], bit-exact against Pd's double split). Soft-double on thumbv7em was 7 calls per sample.
        None => tr4_split_f32(module, builder, f32t, i32t, x),
        // Under `-fprecision=single` Pd's `double findex = (double)in + (double)onset` is the float sum, split as
        // the no-onset case splits `x`.
        Some(o) if crate::lower::delay::single_precision() => {
            let fi = builder.build_float_add(x, o, "tr4_fi").unwrap();
            tr4_split_f32(module, builder, f32t, i32t, fi)
        }
        // A signal onset: Pd's double sum and split. A double can truncate to INT_MAX (2^31 - 0.5 does, and takes
        // Pd's `index > maxindex` branch), so this split keeps x86's INT_MIN conversion and Pd's own `index < 1`.
        Some(o) => {
            let f64t = module.get_context().f64_type();
            let xd = builder.build_float_ext(x, f64t, "tr4_xd").unwrap();
            let od = builder.build_float_ext(o, f64t, "tr4_od").unwrap();
            let fi = builder.build_float_add(xd, od, "tr4_fi").unwrap();
            let i = cvtt_i32(builder, i32t, fi, -2147483649.0, "tr4");
            let id = builder
                .build_signed_int_to_float(i, f64t, "tr4_id")
                .unwrap();
            let fr = builder.build_float_sub(fi, id, "tr4_frd").unwrap();
            let low = builder
                .build_int_compare(I::SLT, i, i32t.const_int(1, false), "tr4_lo")
                .unwrap();
            (
                i,
                builder.build_float_trunc(fr, f32t, "tr4_fr").unwrap(),
                low,
            )
        }
    };
    let high = builder
        .build_int_compare(I::SGT, i, maxi, "tr4_hi")
        .unwrap();
    let ihi = builder
        .build_select(high, maxi, i, "tr4_ih")
        .unwrap()
        .into_int_value();
    let idx = builder
        .build_select(low, i32t.const_int(1, false), ihi, "tr4_idx")
        .unwrap()
        .into_int_value();
    let fhi = builder
        .build_select(high, f32t.const_float(1.0), fr, "tr4_fh")
        .unwrap()
        .into_float_value();
    let frac = builder
        .build_select(low, f32t.const_zero(), fhi, "tr4_frac")
        .unwrap()
        .into_float_value();
    let at = |k: i64, nm: &str| {
        let j = builder
            .build_int_add(idx, i32t.const_int(k as u64, true), &format!("{}_j", nm))
            .unwrap();
        load_at(builder, f32t, g, j, nm)
    };
    let a = at(-1, "tr4_a");
    let b = at(0, "tr4_b");
    let c = at(1, "tr4_c");
    let d = at(2, "tr4_d");
    let three = f32t.const_float(3.0);
    let sixth = f32t.const_float(f32::from_bits(0x3e2a_aaab) as f64);
    let one = f32t.const_float(1.0);
    let fsub = |l, r, nm| builder.build_float_sub(l, r, nm).unwrap();
    let fadd = |l, r, nm| builder.build_float_add(l, r, nm).unwrap();
    let fmul = |l, r, nm| builder.build_float_mul(l, r, nm).unwrap();
    let cmb = fsub(c, b, "tr4_cmb");
    let k = fmul(fsub(one, frac, "tr4_1mf"), sixth, "tr4_k");
    let t0 = fadd(
        fmul(cmb, three, "tr4_cmb3"),
        fsub(a, d, "tr4_amd"),
        "tr4_t0",
    );
    let t1 = fmul(t0, frac, "tr4_t1");
    let t2 = fsub(t1, fadd(a, a, "tr4_2a"), "tr4_t2");
    let t3 = fadd(t2, fsub(fmul(b, three, "tr4_3b"), d, "tr4_3bmd"), "tr4_t3");
    let t4 = fadd(fmul(t3, k, "tr4_t3k"), cmb, "tr4_t4");
    let out = fadd(fmul(t4, frac, "tr4_t5"), b, "tr4_out");
    match short {
        Some(s) => builder
            .build_select(s, f32t.const_zero(), out, "tr4_outl")
            .unwrap()
            .into_float_value(),
        None => out,
    }
}

/// The scalar reference of [`tabsig_sample`] (the unit tests' model of d_array.c as libpd.a computes it).
#[cfg(test)]
pub(in crate::lower) fn tabsig_ref(data: &[f32], interp: bool, x: f32, onset: f32) -> f32 {
    let cvt = |v: f64| -> i32 {
        if v > -2147483649.0 && v < 2147483648.0 {
            v.trunc() as i32
        } else {
            i32::MIN
        }
    };
    let n = data.len() as i32;
    if !interp {
        let i = cvt(x as f64);
        let i = if i < 0 {
            0
        } else if i > n - 1 {
            n - 1
        } else {
            i
        };
        return data[i as usize];
    }
    let max = n - 3;
    if max < 1 {
        return 0.0;
    }
    let fi = x as f64 + onset as f64;
    let i = cvt(fi);
    let (i, frac) = if i < 1 {
        (1, 0.0f32)
    } else if i > max {
        (max, 1.0f32)
    } else {
        (i, (fi - i as f64) as f32)
    };
    let (a, b, c, d) = (
        data[i as usize - 1],
        data[i as usize],
        data[i as usize + 1],
        data[i as usize + 2],
    );
    let cmb = c - b;
    let k = (1.0 - frac) * f32::from_bits(0x3e2a_aaab);
    let t = (cmb * 3.0 + (a - d)) * frac - (a + a) + (b * 3.0 - d);
    (t * k + cmb) * frac + b
}

/// A pointer to word `w` of a `FilterKind::PdTab` slot (`base`, 4-byte words). A point's word is the table's
/// `FilterInstance::tabw_pts` plus its index, which reaches the points block when the points are their own ctx block.
pub(in crate::lower) fn tabw_word<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    base: PointerValue<'ctx>,
    w: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    // SAFETY: every index formed lies inside the slot's header or its points, all inside the one ctx (or the
    // render ABI's global of TABW_BUF + n words).
    unsafe { builder.build_in_bounds_gep(i32t, base, &[w], nm) }.unwrap()
}

/// The first point's word of the table `t` when a control `tabwrite` / `array set`
/// writes it at run time (the run of queue cells from `QueueRt::mtab_words`, `QueuePlan::mtabs`, or its
/// own block's points from `QueueRt::mtab_blocks` when it has 1 KB or more), `None`
/// for a read-only table (the reader then indexes the constant global). Its length is `t.data`'s (resolve checks).
pub(in crate::lower) fn mtab_buf<'ctx>(
    builder: &Builder<'ctx>,
    qrt: Option<&QueueRt<'ctx>>,
    t: &TabSig,
) -> Option<PointerValue<'ctx>> {
    let q = qrt?;
    let (_, w, n) = q.mtab_words.iter().find(|(name, _, _)| *name == t.name)?;
    debug_assert_eq!(*n, t.data.len(), "mtab length");
    // A table of 1 KB or more is its own block (docs/DESIGN-memory.md 2.1): its points from the block's base, and
    // the read is recorded for the block's access class (SAMPLE).
    if let Some((_, p)) = q.mtab_blocks.iter().find(|(name, _)| *name == t.name) {
        let mut r = q.mtab_read.borrow_mut();
        if !r.contains(&t.name) {
            r.push(t.name.clone());
        }
        return Some(*p);
    }
    Some(super::super::queue_init::qwc(
        builder, q.base, *w, "mtab_buf",
    ))
}

/// The current length of table `t` (an i32) when `array size` resizes it at run time: its length cell, listed in
/// `QueueRt::mtab_words` under `pdlang_control::control::pd_mtab_len_key` (an f32 holding an integer from 1 to the
/// table's capacity, `t.data`'s length). `None` for every other table: its length is `t.data`'s. Pd's readers take
/// the array's current size at each DSP tick (`dsparray_get_array`, src/d_array.c:29; `tabosc4~` at the DSP restart
/// the resize makes, src/g_array.c:1338), and the queue changes the cell only between ticks.
pub(in crate::lower) fn mtab_len<'ctx>(
    builder: &Builder<'ctx>,
    qrt: Option<&QueueRt<'ctx>>,
    t: &TabSig,
) -> Option<IntValue<'ctx>> {
    let q = qrt?;
    let key = pdlang_control::control::pd_mtab_len_key(&t.name);
    let (_, w, _) = q.mtab_words.iter().find(|(name, _, _)| *name == key)?;
    let ctx = q.base.get_type().get_context();
    let p = super::super::queue_init::qwc(builder, q.base, *w, "mtab_lenp");
    let l = builder
        .build_load(ctx.f32_type(), p, "mtab_lenf")
        .unwrap()
        .into_float_value();
    Some(
        builder
            .build_float_to_signed_int(l, ctx.i32_type(), "mtab_len")
            .unwrap(),
    )
}

/// libpd / pdlang mode: one sample of a `tabwrite~` that a `set` re-targets. `slots`
/// is the writer's candidate slots `(base, length, first point's word, points base)` in selector order (0: its
/// own table, `k + 1`: candidate `k`); a slot's points base is `None` when they follow its header in `base`,
/// else the points block's base (B2).
/// `sel` holds the selected index (`QueueRt::tabo_words`, the queue resolves it at the `set`, constant across a tick);
/// `slots.len()` is a run-time id no declared table binds, where nothing is recorded.
/// Only the selected slot's write runs this sample (its phase advances, its input is staged); the others only stop
/// on a command (Pd's one phase), as Pd's writer only touches the array it resolved. Each arm is [`tabw_sample`] over its own slot.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(in crate::lower) fn tabw_sample_sel<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    slots: &[(PointerValue<'ctx>, u64, u64, Option<PointerValue<'ctx>>)],
    sel: PointerValue<'ctx>,
    x: FloatValue<'ctx>,
    cmd: Option<PointerValue<'ctx>>,
    nm: &str,
) {
    use inkwell::FloatPredicate as F;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let selv = builder
        .build_load(f32t, sel, &format!("{}_selv", nm))
        .unwrap()
        .into_float_value();
    let bend = llctx.append_basic_block(func, &format!("{}.selend", nm));
    // Pd's writer has one phase, set to MAX_PHASE by each `set` (the queue stores the stop command with it): on a
    // tick's command every candidate slot stops, then the selected arm applies the command to its own slot (a
    // `bang` / `start` restarts it). The slots not selected thus never record, as Pd writes only the array it holds.
    let mut flagp = None;
    if let Some(cp) = cmd {
        let i32t = llctx.i32_type();
        let fp = unsafe { builder.build_in_bounds_gep(f32t, cp, &[i32t.const_int(1, false)], "") }
            .unwrap();
        flagp = Some(fp);
        let flag = builder
            .build_load(f32t, fp, &format!("{}_selflag", nm))
            .unwrap()
            .into_float_value();
        let any = builder
            .build_float_compare(F::ONE, flag, f32t.const_zero(), &format!("{}_selcmd", nm))
            .unwrap();
        for (k, (base, _, _, _)) in slots.iter().enumerate() {
            let php = tabw_word(
                builder,
                i32t,
                *base,
                i32t.const_int(TABW_PH as u64, false),
                &format!("{}_sel{}php", nm, k),
            );
            let ph = builder
                .build_load(f32t, php, &format!("{}_sel{}ph", nm, k))
                .unwrap()
                .into_float_value();
            let nph = builder
                .build_select(
                    any,
                    f32t.const_float(TABW_STOPPED as f64),
                    ph,
                    &format!("{}_sel{}nph", nm, k),
                )
                .unwrap();
            builder.build_store(php, nph).unwrap();
        }
    }
    for (k, (base, n, pts, pts_base)) in slots.iter().enumerate() {
        let barm = llctx.append_basic_block(func, &format!("{}.sel{}", nm, k));
        let bnext = llctx.append_basic_block(func, &format!("{}.selnext{}", nm, k));
        let hit = builder
            .build_float_compare(
                F::OEQ,
                selv,
                f32t.const_float(k as f64),
                &format!("{}_selis{}", nm, k),
            )
            .unwrap();
        builder.build_conditional_branch(hit, barm, bnext).unwrap();
        builder.position_at_end(barm);
        tabw_sample(
            module,
            builder,
            func,
            *base,
            *n,
            *pts,
            *pts_base,
            x,
            cmd,
            None,
            &format!("{}s{}", nm, k),
        );
        builder.build_unconditional_branch(bend).unwrap();
        builder.position_at_end(bnext);
    }
    // No arm matched: the selector is `slots.len()`, a run-time `set` id no declared table binds (Pd's "no such
    // array"): the writer holds no array and records nothing; the command is consumed as an arm's would be.
    if let Some(fp) = flagp {
        builder.build_store(fp, f32t.const_zero()).unwrap();
    }
    builder.build_unconditional_branch(bend).unwrap();
    builder.position_at_end(bend);
}

/// One sample of a pd-mode `tabwrite~` (d_array.c `tabwrite_tilde_perform` and
/// its `bang` / `start` / `stop` methods) over a table of `n` points in the slot at `base`, recording `x`; `cmd` is
/// its queue cell pair (onset, pending command). Pd applies a message at a tick start, then the perform writes
/// `in[k]` (`PD_BIGORSMALL` -> 0) at `phase + k` for each sample `k` while `phase + k < n`, and `phase` becomes
/// MAX_PHASE once it reaches `n`. Pd's readers of the table run before the writer in the tick (checked by
/// [`tabw_writer`]), so they see the tick's writes only from the next tick on: each sample's write is staged at its
/// place in the tick (TABW_IDX / TABW_VAL) and the tick's 64 staged writes are committed after its last sample.
/// `pts` is the word of the first point from `pts_base` (B2: the points block's base for a split written
/// table, else `base`); `pts_base` is `None` when the points follow the header in `base` (unchanged IR).
/// `place` is the sample's place in the tick when the caller knows it (the block loop's runs, which never cross a
/// tick): the write is staged there and the caller commits the tick ([`tabw_run_commit`]; [`tabw_commit`] in a cut tick's first segment) after
/// the run that ends it.
/// `None`: the slot's own counter (TABW_TICK) gives the place and the tick's last sample commits.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabw_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    n: u64,
    pts: u64,
    pts_base: Option<PointerValue<'ctx>>,
    x: FloatValue<'ctx>,
    cmd: Option<PointerValue<'ctx>>,
    place: Option<IntValue<'ctx>>,
    nm: &str,
) {
    use inkwell::FloatPredicate as F;
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let php = word(TABW_PH, "php");
    let ph0 = builder
        .build_load(f32t, php, &format!("{}_ph0", nm))
        .unwrap()
        .into_float_value();
    let ph1 = match cmd {
        None => ph0,
        Some(cp) => tabw_decode(module, builder, ph0, cp, nm),
    };
    let nf = f32t.const_float(n as f64);
    let rec = builder
        .build_float_compare(F::OLT, ph1, nf, &format!("{}_rec", nm))
        .unwrap();
    let safe = builder
        .build_select(rec, ph1, f32t.const_zero(), &format!("{}_safe", nm))
        .unwrap()
        .into_float_value();
    let ii = builder
        .build_float_to_signed_int(safe, i32t, &format!("{}_ii", nm))
        .unwrap();
    let idx = builder
        .build_select(rec, ii, i32t.const_all_ones(), &format!("{}_idx", nm))
        .unwrap()
        .into_int_value();
    let big = super::pd_cfilt_bigorsmall(builder, i32t, x, nm);
    let v = builder
        .build_select(big, f32t.const_zero(), x, &format!("{}_v", nm))
        .unwrap()
        .into_float_value();
    let ph2f = builder
        .build_float_add(ph1, f32t.const_float(1.0), &format!("{}_ph2f", nm))
        .unwrap();
    let ph2 = builder
        .build_select(rec, ph2f, ph1, &format!("{}_ph2", nm))
        .unwrap()
        .into_float_value();
    builder.build_store(php, ph2).unwrap();
    let tkp = place.is_none().then(|| word(TABW_TICK, "tkp"));
    let k = match (place, tkp) {
        (Some(k), _) => k,
        (None, Some(tkp)) => builder
            .build_load(i32t, tkp, &format!("{}_k", nm))
            .unwrap()
            .into_int_value(),
        (None, None) => unreachable!("the counter's word without a place"),
    };
    let off = |w: usize, s: &str| {
        let j = builder
            .build_int_add(
                k,
                i32t.const_int(w as u64, false),
                &format!("{}_{}j", nm, s),
            )
            .unwrap();
        tabw_word(builder, i32t, base, j, &format!("{}_{}p", nm, s))
    };
    note_staged(builder.build_store(off(TABW_IDX, "si"), idx).unwrap());
    note_staged(builder.build_store(off(TABW_VAL, "sv"), v).unwrap());
    let Some(tkp) = tkp else {
        return;
    };
    let k1 = builder
        .build_int_add(k, i32t.const_int(1, false), &format!("{}_k1", nm))
        .unwrap();
    let k2 = builder
        .build_and(k1, i32t.const_int(63, false), &format!("{}_k2", nm))
        .unwrap();
    builder.build_store(tkp, k2).unwrap();
    // The tick's last sample: commit its staged writes (index -1: none).
    let last = builder
        .build_int_compare(I::EQ, k, i32t.const_int(63, false), &format!("{}_last", nm))
        .unwrap();
    tabw_commit(module, builder, func, base, pts, pts_base, last, nm);
}

/// The phase a pd-mode `tabwrite~`'s pending command sets (`cp`: its cells, onset and command; `ph0` the phase
/// before it), the command cleared: the tick's last message wins (each method overwrites d_phase): 1 = start
/// (phase = f > 0 ? (int)f : 0), 2 = stop, 0 = none (`ph0`).
pub(in crate::lower) fn tabw_decode<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    ph0: FloatValue<'ctx>,
    cp: PointerValue<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let fp =
        unsafe { builder.build_in_bounds_gep(f32t, cp, &[i32t.const_int(1, false)], "") }.unwrap();
    let flag = builder
        .build_load(f32t, fp, &format!("{}_flag", nm))
        .unwrap()
        .into_float_value();
    let on = builder
        .build_load(f32t, cp, &format!("{}_on", nm))
        .unwrap()
        .into_float_value();
    let st = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(1.0), &format!("{}_st", nm))
        .unwrap();
    let sp = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(2.0), &format!("{}_sp", nm))
        .unwrap();
    let pos = builder
        .build_float_compare(F::OGT, on, f32t.const_zero(), &format!("{}_pos", nm))
        .unwrap();
    let trunc = inkwell::intrinsics::Intrinsic::find("llvm.trunc")
        .and_then(|i| i.get_declaration(module, &[f32t.into()]))
        .expect("llvm.trunc.f32");
    let tr = builder
        .build_call(trunc, &[on.into()], &format!("{}_tr", nm))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("a value")
        .into_float_value();
    let sph = builder
        .build_select(pos, tr, f32t.const_zero(), &format!("{}_sph", nm))
        .unwrap()
        .into_float_value();
    let a = builder
        .build_select(
            sp,
            f32t.const_float(TABW_STOPPED as f64),
            ph0,
            &format!("{}_spv", nm),
        )
        .unwrap()
        .into_float_value();
    let ph1 = builder
        .build_select(st, sph, a, &format!("{}_ph1", nm))
        .unwrap()
        .into_float_value();
    builder.build_store(fp, f32t.const_zero()).unwrap();
    ph1
}

/// A pd-mode `tabwrite~` command applied ahead of the samples that would read it: the block loop's run header,
/// after the run's deliveries (the only place its cells change in a run), sets the phase in the slot at `base`
/// from the pending command ([`tabw_decode`]), so the run's samples read the phase alone.
pub(in crate::lower) fn tabw_apply<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    cp: PointerValue<'ctx>,
    nm: &str,
) {
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let php = tabw_word(
        builder,
        i32t,
        base,
        i32t.const_int(TABW_PH as u64, false),
        &format!("{}_aphp", nm),
    );
    let ph0 = builder
        .build_load(f32t, php, &format!("{}_aph0", nm))
        .unwrap()
        .into_float_value();
    let ph1 = tabw_decode(module, builder, ph0, cp, nm);
    builder.build_store(php, ph1).unwrap();
}

/// A block loop's run header, after the run's command ([`tabw_apply`]): whether the pd-mode `tabwrite~` in the slot
/// at `base` (a table of `n` points) records in this run (Pd's `phase < endphase`). No message reaches it inside a
/// run, and only recording moves the phase, so a writer idle at the run's start stays idle to its end, and the block
/// loop runs a run with every such writer idle on a copy of the body that holds no writer code. A recording run
/// marks the tick (word [`TABW_TICK`], which a writer stepped by runs keeps no counter in): only a marked tick has
/// staged writes to commit ([`tabw_run_commit`]).
pub(in crate::lower) fn tabw_run_rec<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    n: u64,
    nm: &str,
) -> IntValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let ph = builder
        .build_load(f32t, word(TABW_PH, "hphp"), &format!("{}_hph", nm))
        .unwrap()
        .into_float_value();
    let rec = builder
        .build_float_compare(
            F::OLT,
            ph,
            f32t.const_float(n as f64),
            &format!("{}_hrec", nm),
        )
        .unwrap();
    let mp = word(TABW_TICK, "hmkp");
    let mk = builder
        .build_load(i32t, mp, &format!("{}_hmk", nm))
        .unwrap()
        .into_int_value();
    let mk1 = builder
        .build_select(rec, i32t.const_int(1, false), mk, &format!("{}_hmk1", nm))
        .unwrap();
    builder.build_store(mp, mk1).unwrap();
    rec
}

/// The commit of a pd-mode `tabwrite~` stepped by runs ([`tabw_run_rec`]) after a run that ends a tick (`tend`): only
/// a tick a recording run marked commits, through [`tabw_commit`]; then every staged index is set back to -1 and the
/// mark cleared, so each tick starts with no staged write (the slot's init sets them so) and a run that does not
/// record need not touch its places in the tick. An unmarked tick commits nothing.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabw_run_commit<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    pts: u64,
    pts_base: Option<PointerValue<'ctx>>,
    tend: IntValue<'ctx>,
    nm: &str,
) {
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let mp = word(TABW_TICK, "emkp");
    let mk = builder
        .build_load(i32t, mp, &format!("{}_emk", nm))
        .unwrap()
        .into_int_value();
    let marked = builder
        .build_int_compare(I::NE, mk, i32t.const_zero(), &format!("{}_emarked", nm))
        .unwrap();
    let due = builder
        .build_and(tend, marked, &format!("{}_edue", nm))
        .unwrap();
    let bdo = llctx.append_basic_block(func, &format!("{}.rcommit", nm));
    let bnext = llctx.append_basic_block(func, &format!("{}.rcend", nm));
    builder.build_conditional_branch(due, bdo, bnext).unwrap();
    builder.position_at_end(bdo);
    tabw_commit(
        module,
        builder,
        func,
        base,
        pts,
        pts_base,
        llctx.bool_type().const_all_ones(),
        nm,
    );
    builder
        .build_memset(
            word(TABW_IDX, "eidxp"),
            4,
            llctx.i8_type().const_all_ones(),
            i32t.const_int(64 * 4, false),
        )
        .unwrap();
    builder.build_store(mp, i32t.const_zero()).unwrap();
    builder.build_unconditional_branch(bnext).unwrap();
    builder.position_at_end(bnext);
}

/// When `due`: commit the 64 writes a pd-mode `tabwrite~` staged in its slot at `base` over a tick (index -1:
/// none) into its points (`pts` from `pts_base`, else `base`). The builder continues after the commit.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabw_commit<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    base: PointerValue<'ctx>,
    pts: u64,
    pts_base: Option<PointerValue<'ctx>>,
    due: IntValue<'ctx>,
    nm: &str,
) {
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let last = due;
    let cur = builder.get_insert_block().expect("a block");
    let bcm = llctx.append_basic_block(func, &format!("{}.commit", nm));
    let bst = llctx.append_basic_block(func, &format!("{}.cst", nm));
    let binc = llctx.append_basic_block(func, &format!("{}.cinc", nm));
    let bend = llctx.append_basic_block(func, &format!("{}.cend", nm));
    builder.build_conditional_branch(last, bcm, bend).unwrap();
    builder.position_at_end(bcm);
    let j = builder.build_phi(i32t, &format!("{}_cj", nm)).unwrap();
    j.add_incoming(&[(&i32t.const_zero(), cur)]);
    let jv = j.as_basic_value().into_int_value();
    let ji = builder
        .build_int_add(
            jv,
            i32t.const_int(TABW_IDX as u64, false),
            &format!("{}_cji", nm),
        )
        .unwrap();
    let si = builder
        .build_load(
            i32t,
            tabw_word(builder, i32t, base, ji, &format!("{}_csip", nm)),
            &format!("{}_csi", nm),
        )
        .unwrap()
        .into_int_value();
    note_staged(si.as_instruction().expect("a load"));
    let has = builder
        .build_int_compare(I::SGE, si, i32t.const_zero(), &format!("{}_chas", nm))
        .unwrap();
    builder.build_conditional_branch(has, bst, binc).unwrap();
    builder.position_at_end(bst);
    let jvv = builder
        .build_int_add(
            jv,
            i32t.const_int(TABW_VAL as u64, false),
            &format!("{}_cjv", nm),
        )
        .unwrap();
    let sv = builder
        .build_load(
            f32t,
            tabw_word(builder, i32t, base, jvv, &format!("{}_csvp", nm)),
            &format!("{}_csv", nm),
        )
        .unwrap()
        .into_float_value();
    note_staged(sv.as_instruction().expect("a load"));
    let bi = builder
        .build_int_add(si, i32t.const_int(pts, false), &format!("{}_cbi", nm))
        .unwrap();
    builder
        .build_store(
            tabw_word(
                builder,
                i32t,
                pts_base.unwrap_or(base),
                bi,
                &format!("{}_cbp", nm),
            ),
            sv,
        )
        .unwrap();
    builder.build_unconditional_branch(binc).unwrap();
    builder.position_at_end(binc);
    let jn = builder
        .build_int_add(jv, i32t.const_int(1, false), &format!("{}_cjn", nm))
        .unwrap();
    j.add_incoming(&[(&jn, binc)]);
    let more = builder
        .build_int_compare(
            I::ULT,
            jn,
            i32t.const_int(64, false),
            &format!("{}_cmore", nm),
        )
        .unwrap();
    builder.build_conditional_branch(more, bcm, bend).unwrap();
    builder.position_at_end(bend);
}

/// The scalar model of d_array.c's `tabwrite~` as Pd runs it, for the unit tests: a table
/// `t` (written in place), the phase `ph` (Pd's `d_phase`, `None` = MAX_PHASE), one tick's 64 input samples.
#[cfg(test)]
pub(in crate::lower) fn tabw_ref_tick(t: &mut [f32], ph: &mut Option<i64>, input: &[f32; 64]) {
    let n = t.len() as i64;
    if let Some(p) = *ph {
        if p < n {
            let nx = (n - p).min(64);
            for k in 0..nx {
                let f = input[k as usize];
                let u = f.to_bits();
                let bos = (u & 0x2000_0000) == ((u >> 1) & 0x2000_0000);
                t[(p + k) as usize] = if bos { 0.0 } else { f };
            }
            *ph = if p + nx >= n { None } else { Some(p + nx) };
        } else {
            *ph = None;
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vanilla Pd 0.56-5's `tabosc4~` in libpd and pdlang mode (both exact).
//
// Source: `src/d_osc.c` at pure-data f009fd8d, as the image's `-ffast-math` libpd.a compiles it (d_osc.o):
//
// * `tabosc4_tilde_dsp`: `x_conv = 1.0f / sr` (divss), then `tabosc4_tilde_set`: a table of `p` points is used only
//   when `p - 3 == 1 << ilog2(p - 3)` (`ilog2(n <= 0)` is 0, so 4, 5, 7, 11, 19, ... 2^k + 3 points); then
//   `x_fnpoints = p - 3`, `x_finvnpoints = (float)(1.0 / (p - 3))`. Any other table: `x_vec = 0`, the perform writes
//   zeros and leaves the phase alone.
// * `tabosc4_tilde_perform`, per 64-sample tick: `dphase = fnpoints * x_phase + UNITBIT32` (double), `conv =
//   fnpoints * x_conv` (f32), `mask = (int)(fnpoints - 1)`; per sample: the index is the high word of `dphase` & mask,
//   `frac = (float)(bits(low word of dphase | 0x41380000 << 32) - UNITBIT32)`, then `dphase += (double)(in * conv)`;
//   `a b c d = tab[index .. index + 3]` and, in gcc's order (0x614-0x68f):
//   `cmb = c - b; t = ((a - d) + cmb * 3) * frac - (a + a) + (b * 3 - d)` in f32, then in double
//   `out = (float)(((double)t * ((1.0 - (double)frac) * (double)0.1666667f) + (double)cmb) * (double)frac +
//   (double)b)`. After the tick: `y = (fnpoints - 1.0) * UNITBIT32 + dphase` (fast-math's reassociation of
//   `dphase + (UNITBIT32 * fnpoints - UNITBIT32)`), its high word replaced by that of `UNITBIT32 * fnpoints`, and
//   `x_phase = (y - UNITBIT32 * fnpoints) * (double)finvnpoints`.
// * `x_phase` starts at 0 (`pd_new` zeroes the object); the float inlet (`ft1`) sets it, `set` re-targets the table
//   (`set` is refused here: it needs a table named at run time).
// * `tabosc4_tilde_ft1(x, f)` is `x->x_phase = f` (cvtss2sd, movsd to 0x50).
//   The perform reads `x_phase` only at a tick start and rewrites it
//   at the tick end, and Pd runs messages between ticks, so a phase set during the gap before tick k is the one tick
//   k starts from (the last one wins) and overrides the tick end's renormalised value. The queue keeps it in two
//   cells ([`tabosc_apply`] applies them at the tick start).
//
// pdlang keeps Pd's state in one slot (`FilterKind::PdTabOsc`, [`TABOSC_WORDS`] words, zeroed at init, then
// `x_conv`): the tick start recomputes `dphase` from `x_phase` and the tick end renormalises `x_phase`, so every
// sample follows Pd's arithmetic bit for bit. In a tick-run loop (`abi::emit_block_loop`; a root-canvas object of a
// fixed-length table) the run's start and end do that work ([`tabosc_run_start`], [`tabosc_run_end`]) and keep the
// tick index at the run's place in the tick, so a sample only steps `dphase`; every other loop tests the tick index
// in each sample.

/// The words of a `FilterKind::PdTabOsc` slot: 0-1 Pd's `x_phase` (f64), 2-3 the running `dphase` (f64),
/// 4 the sample's index in Pd's 64-sample tick (i32), 5 `x_conv` (f32, `1.0f / sr`, set at init). Under
/// `-fprecision=single` words 0 and 2 hold `x_phase` and `dphase` as f32 ([`tabosc_sample_single`]).
pub(in crate::lower) const TABOSC_XPH: usize = 0;
pub(in crate::lower) const TABOSC_DPH: usize = 2;
pub(in crate::lower) const TABOSC_TICK: usize = 4;
pub(in crate::lower) const TABOSC_CONV: usize = 5;
pub(in crate::lower) const TABOSC_WORDS: usize = 6;

/// Pd's UNITBIT32 (d_osc.c: 1572864., 0x4138000000000000, .LC0).
const UNITBIT32: f64 = 1572864.0;

/// Pd's `x_fnpoints` of a table of `p` points when `tabosc4_tilde_set` accepts it (`p - 3` a power of two), else
/// `None` (Pd: "number of points (p) not a power of 2 plus three"; the perform writes zeros).
pub(in crate::lower) fn tabosc_npoints(p: usize) -> Option<u32> {
    let n = p as i64 - 3;
    let ilog2 = |n: i64| -> u32 {
        if n <= 0 {
            return 0;
        }
        63 - (n as u64).leading_zeros()
    };
    (n == 1i64 << ilog2(n)).then_some(n as u32)
}

/// The `sig~` nodes [`tabosc_scalar_inlets`] inserted,
/// read from the explicit marker `Patch::tabosc_scalar_sigs` the insertion records (matching them by shape
/// and by being the newest nodes would take a user's own `sig~ 0` created last for an inserted one); a listed index
/// whose node a later rewrite removed is skipped. Empty in hvcc mode.
pub(in crate::lower) fn tabosc_scalar_sigs(patch: &Patch) -> Vec<usize> {
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return Vec::new();
    }
    patch
        .tabosc_scalar_sigs
        .iter()
        .copied()
        .filter(|i| patch.node(*i).is_some())
        .map(|i| i.untyped())
        .collect()
}

/// The frequency inlet's Pd scalar (`CLASS_MAINSIGNALIN`, `x_f` = 0). A pd-mode `tabosc4~`
/// whose inlet 0 takes control edges only gets a message-driven `sig~ 0` in front of it (the static plan and the
/// run-time queue drive it as any `sig~`), its control edges re-pointed into the `sig~` in edge order. A `set`
/// message box keeps its edge (refused by [`pd_tabosc`]), as does an inlet that also has a signal connection. Cycle
/// 152: over a table a `tabwrite~` writes too. Every other patch, and hvcc mode, is returned unchanged.
pub(in crate::lower) fn tabosc_scalar_inlets(patch: &Patch) -> Patch {
    use pdlang_front::pdparse::{Edge, Node};
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return patch.clone();
    }
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(false)
    };
    let set_msg = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|s| {
                s.kind == NodeKind::Placeholder
                    && s.name == "msg"
                    && s.body.first().map(|t| t == "set").unwrap_or(false)
            })
            .unwrap_or(false)
    };
    // A `tabosc4~` over a table a `tabwrite~` writes gets its `sig~` too:
    // Pd's DSP order drops the inserted node (lower/delay.rs, `tabosc_scalar_sigs`), so the writer's
    // readers-first check (`tabw_writer`) places the `tabosc4~` as Pd does, a source at its own place.
    let todo: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tabosc4~")
        .filter(|n| {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(0))
                .collect();
            !ins.is_empty()
                && ins
                    .iter()
                    .all(|e| ctl(e.src_node.untyped()) && !set_msg(e.src_node.untyped()))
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
    for (next, osc) in (first..).zip(todo) {
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        // The marker Pd's DSP-order model reads (`tabosc_scalar_sigs`).
        p.tabosc_scalar_sigs.push(NodeId::from_untyped(next));
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(osc) && e.dst_inlet == InletIdx::new(0))
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(osc) && e.dst_inlet == InletIdx::new(0))
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(osc),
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
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(osc)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    p
}

/// libpd / pdlang mode: a `tabread4~`'s onset (inlet 1, Pd's `signalinlet_new(&x->x_obj, 0)`, `src/d_array.c:523`)
/// that takes control edges only is that inlet's scalar, read in perform (`:534`, `:550`): a message-driven `sig~ 0` in
/// front of it, its control edges re-pointed into the `sig~` in edge order (the static plan and the run-time queue
/// drive it as any `sig~`). The `sig~` is no Pd object: it is listed with the `tabosc4~` ones
/// ([`tabosc_scalar_sigs`], which Pd's DSP-order model drops). It takes its reader's canvas's next free index, so a
/// region's reader (in its canvas or a plain sub-patch of it, [`region_canvas`]) has it in its region and no other
/// reader has it in one (an index past the whole patch is in the last canvas, which may be a region). An inlet that
/// also has a signal connection, hvcc mode and every other patch are returned unchanged.
pub(in crate::lower) fn tabread4_onset_inlets(patch: &Patch) -> Patch {
    use pdlang_front::pdparse::{Edge, Node, SUB_BASE};
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return patch.clone();
    }
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(false)
    };
    let todo: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tabread4~")
        .filter(|n| {
            let ins: Vec<&Edge> = patch
                .edges
                .iter()
                .filter(|e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(1))
                .collect();
            !ins.is_empty() && ins.iter().all(|e| ctl(e.src_node.untyped()))
        })
        .map(|n| n.index.untyped())
        .collect();
    if todo.is_empty() {
        return patch.clone();
    }
    let mut p = patch.clone();
    for rd in todo {
        let c = rd / SUB_BASE;
        let next = p
            .nodes
            .iter()
            .filter(|n| n.index.untyped() / SUB_BASE == c)
            .map(|n| n.index.untyped() + 1)
            .max()
            .unwrap_or(c * SUB_BASE);
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "sig~".to_string(),
            args: vec![Arg::Num(0.0)],
            body: Vec::new(),
        });
        p.tabosc_scalar_sigs.push(NodeId::from_untyped(next));
        let moved: Vec<Edge> = p
            .edges
            .iter()
            .filter(|e| e.dst_node == NodeId::from_untyped(rd) && e.dst_inlet == InletIdx::new(1))
            .cloned()
            .collect();
        p.edges.retain(|e| {
            !(e.dst_node == NodeId::from_untyped(rd) && e.dst_inlet == InletIdx::new(1))
        });
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(rd),
            dst_inlet: InletIdx::new(1),
        });
        for e in moved {
            p.edges.push(Edge {
                src_node: e.src_node,
                src_outlet: e.src_outlet,
                dst_node: NodeId::from_untyped(next),
                dst_inlet: InletIdx::new(0),
            });
        }
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(rd)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    p
}

/// hvcc's `tabosc4~` is libs/pd/tabosc4~.pd: its inlet 0 (`inlet -~>`) feeds a heavy `phasor` (and a
/// `__switchcase set`), its inlet 1 (`inlet`) the phasor's phase inlet; the phasor's output is scaled and read from the
/// table (`resolve.rs` `resolve_hv_tabread`). The phasor is the one in libs/pd/phasor~.pd (`@hv_obj phasor`, frequency
/// 0 by default, signal-rate `__phasor~f` when a signal reaches inlet 0, else `__phasor_k~f`), so this hvcc-mode front-end
/// pass splits each `tabosc4~` into a `phasor~` (no argument) that takes every edge into the `tabosc4~`, inlet for
/// inlet, and the `tabosc4~` node, which keeps its index and outlet and reads the table at the phasor's output
/// (its one inlet edge). The `phasor~` takes the next free ordinal of the `tabosc4~`'s canvas: hvcc runs the
/// abstraction's body at the `tabosc4~`'s place, after the parents of its inlets, which is where its order puts both.
/// The shapes not lowered are refused here, naming the `tabosc4~` ([`HV_TABOSC_REFUSAL`]); the table is checked where
/// the walk reaches the reader ([`hv_table`]). libpd / pdlang mode, and a patch with no `tabosc4~`, are unchanged.
pub(in crate::lower) fn expand_hv_tabosc(patch: &Patch) -> Result<Patch, Diag> {
    use pdlang_front::pdparse::{Edge, Node, SUB_BASE};
    if patch.compat.rules().table_model() == TableModel::Pd {
        return Ok(patch.clone());
    }
    let todo: Vec<&pdparse::Node> = patch
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "tabosc4~")
        .collect();
    if todo.is_empty() {
        return Ok(patch.clone());
    }
    for n in &todo {
        hv_tabosc_check(patch, n)?;
    }
    let todo: Vec<usize> = todo.iter().map(|n| n.index.untyped()).collect();
    let mut p = patch.clone();
    for osc in todo {
        // The next ordinal of the canvas: past its nodes, its edges' ends, its spliced-out control outlets and the
        // ordinals its sub-canvases hold.
        let canvas = osc / SUB_BASE;
        let mine = |i: usize| i / SUB_BASE == canvas;
        let next = p
            .nodes
            .iter()
            .map(|n| n.index)
            .chain(p.edges.iter().flat_map(|e| [e.src_node, e.dst_node]))
            .chain(p.hv_outlets.keys().copied())
            .filter(|i| mine((*i).untyped()))
            .map(|i| i.untyped())
            .chain(
                p.canvases
                    .values()
                    .chain(p.hv_tree.values())
                    .filter(|(parent, _)| *parent == canvas)
                    .map(|(_, ord)| canvas * SUB_BASE + ord),
            )
            .max()
            .map(|i| i + 1)
            .unwrap_or(osc + 1);
        p.nodes.push(Node {
            index: NodeId::from_untyped(next),
            kind: NodeKind::Object,
            name: "phasor~".to_string(),
            args: Vec::new(),
            body: Vec::new(),
        });
        // Re-pointed in place, so each inlet's fan-in keeps its connection order.
        for e in p
            .edges
            .iter_mut()
            .filter(|e| e.dst_node == NodeId::from_untyped(osc))
        {
            e.dst_node = NodeId::from_untyped(next);
        }
        p.edges.push(Edge {
            src_node: NodeId::from_untyped(next),
            src_outlet: OutletIdx::new(0),
            dst_node: NodeId::from_untyped(osc),
            dst_inlet: InletIdx::new(0),
        });
        if let Some(m) = patch.nesting.get(&NodeId::from_untyped(osc)).cloned() {
            p.nesting.insert(NodeId::from_untyped(next), m);
        }
    }
    Ok(p)
}

/// [`expand_hv_tabosc`]'s checks of one hvcc-mode `tabosc4~` before the split: its argument (the table name, hvcc's
/// required `$1`), its lets (two inlets, one outlet), no signal into the control phase inlet, no signal beside a message
/// on inlet 0, and no `set` message box into inlet 0 (hvcc's `__switchcase set` re-points the two `__tabread~if`s and
/// stores the name, but the size multiplier keeps the old table's `n - 2`; not lowered).
fn hv_tabosc_check(patch: &Patch, n: &pdparse::Node) -> Result<(), Diag> {
    match n.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => {}
        [] => {
            return Err(refuse_hv(
                n,
                "it names no table (hvcc's `$1`, a required argument)",
            ))
        }
        [_] => return Err(refuse_hv(n, "its argument is not a table name")),
        _ => {
            return Err(refuse_hv(
                n,
                "it has more than one argument (hvcc reads only `$1`; the others are not verified)",
            ))
        }
    }
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == n.index && e.dst_inlet > InletIdx::new(1))
            || (e.src_node == n.index && e.src_outlet > OutletIdx::new(0))
    }) {
        return Err(refuse_hv(
            n,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (hvcc's tabosc4~ has \
                 two inlets and one outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
            ),
        ));
    }
    let sig = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|s| !pdlang_control::control::tabw_ctl_src(s))
            .unwrap_or(false)
    };
    let into = |k: usize| {
        patch
            .edges
            .iter()
            .filter(move |e| e.dst_node == n.index && e.dst_inlet == InletIdx::new(k))
    };
    if let Some(e) = into(1).find(|e| sig(e.src_node.untyped())) {
        return Err(refuse_hv(
            n,
            &format!(
                "a signal from node {} reaches its phase inlet (hvcc's inlet 1 is a control `inlet` into the \
                 phasor's phase)",
                e.src_node
            ),
        ));
    }
    if let (Some(s), Some(m)) = (
        into(0).find(|e| sig(e.src_node.untyped())),
        into(0).find(|e| !sig(e.src_node.untyped())),
    ) {
        return Err(refuse_hv(
            n,
            &format!(
                "both a signal (node {}) and a message (node {}) reach its frequency inlet (not lowered)",
                s.src_node, m.src_node
            ),
        ));
    }
    let set_box = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(|s| {
                s.kind == NodeKind::Placeholder
                    && s.name == "msg"
                    && std::iter::once(true)
                        .chain(s.body.iter().map(|t| t.ends_with(',') || t.ends_with(';')))
                        .zip(s.body.iter())
                        .any(|(start, t)| start && t.trim_end_matches([',', ';']) == "set")
            })
            .unwrap_or(false)
    };
    if let Some(e) = into(0).find(|e| set_box(e.src_node.untyped())) {
        return Err(refuse_hv(
            n,
            &format!(
                "a `set` message (node {}) re-targets it at run time (hvcc's `__switchcase set` re-points its \
                 `__tabread~if`s but keeps the old table's size multiplier; not lowered)",
                e.src_node
            ),
        ));
    }
    Ok(())
}

/// The table a pd-mode `tabosc4~` reads, as Pd loads it, and its message-driven `tabwrite~`
/// if one writes it (readers first); or the refusal naming why it is not lowered. `mtabs` as [`pd_table_w`]'s.
pub(in crate::lower) fn pd_tabosc(
    patch: &Patch,
    src: &pdparse::Node,
    mtabs: &[(String, u32, u32)],
) -> Result<TableData, Diag> {
    let name = match src.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
        [] => {
            return Err(refuse(
                src,
                "it names no table (Pd outputs zeros and reports no such array)",
            ))
        }
        [_] => {
            return Err(refuse(
                src,
                "its argument is not a table name (a number is not lowered)",
            ))
        }
        _ => {
            return Err(refuse(
                src,
                "it names more than one table (a multichannel tabosc4~ is not lowered)",
            ))
        }
    };
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(true)
    };
    for e in patch.edges.iter().filter(|e| e.dst_node == src.index) {
        if e.dst_inlet == InletIdx::new(1) {
            // A control connection (a message source or a tabplay~'s done outlet) drives
            // the phase inlet through the run-time queue (control/build_queue.rs `q_tabosc_target`); Pd's inlet 1 is
            // a float inlet, so a signal into it is refused as Pd refuses the connection.
            if pdlang_control::control::pd_ctl_edge(patch, e) {
                continue;
            }
            return Err(refuse(
                src,
                &format!(
                    "a signal from node {} reaches its phase inlet (Pd's tabosc4~ inlet 1 is a float inlet, \
                     tabosc4_tilde_ft1: \"can't connect signal outlet to control inlet\")",
                    e.src_node
                ),
            ));
        }
        if e.dst_inlet > InletIdx::new(1) {
            continue;
        }
        if ctl(e.src_node.untyped()) {
            let is_set = |i: usize| {
                patch
                    .node(NodeId::from_untyped(i))
                    .map(|s| s.name == "msg" && s.body.first().map(|t| t == "set").unwrap_or(false))
                    .unwrap_or(false)
            };
            // A float alone reaches inlet 0 through the inserted `sig~` on a written
            // table too (`tabosc_scalar_inlets`), so a message edge left here sits beside a `set` or a signal.
            let set = if is_set(e.src_node.untyped()) {
                Some(e.src_node)
            } else if patch.edges.iter().any(|f| {
                f.dst_node == src.index
                    && f.dst_inlet == InletIdx::new(0)
                    && !ctl(f.src_node.untyped())
            }) {
                None
            } else {
                patch
                    .edges
                    .iter()
                    .find(|f| {
                        f.dst_node == src.index
                            && f.dst_inlet == InletIdx::new(0)
                            && is_set(f.src_node.untyped())
                    })
                    .map(|f| f.src_node)
            };
            let why = if let Some(m) = set {
                format!(
                    "a `set` message (node {}) re-targets it at run time (Pd's tabosc4_tilde_set), which is not lowered",
                    m
                )
            } else if patch.edges.iter().any(|f| {
                f.dst_node == src.index
                    && f.dst_inlet == InletIdx::new(0)
                    && !ctl(f.src_node.untyped())
            }) {
                format!(
                    "a message from node {} reaches its frequency inlet beside a signal connection, which is not \
                     lowered",
                    e.src_node
                )
            } else {
                format!(
                    "a message from node {} reaches its frequency inlet without its Pd scalar (internal)",
                    e.src_node
                )
            };
            return Err(refuse(src, &why));
        }
    }
    if let Some(e) = patch.edges.iter().find(|e| {
        (e.dst_node == src.index && e.dst_inlet > InletIdx::new(1))
            || (e.src_node == src.index && e.src_outlet > OutletIdx::new(0))
    }) {
        return Err(refuse(
            src,
            &format!(
                "a connection from node {} outlet {} to node {} inlet {} is out of its range (Pd's tabosc4~ has two \
                 inlets and one outlet)",
                e.src_node, e.src_outlet, e.dst_node, e.dst_inlet
            ),
        ));
    }
    // A switched sub-patch canvas is the exception: its gate evaluates the oscillator per sample, with no tick runs
    // (`lower::switch` `SWITCH_TABOSCS`).
    if src.index >= NodeId::from_untyped(pdparse::SUB_BASE)
        && !crate::lower::switch::in_switched_sub(patch, src.index.untyped())
    {
        return Err(refuse(
            src,
            "it is inside a sub-patch or abstraction (a tabosc4~ inside a signal sub-patch is not lowered)",
        ));
    }
    // A table a control `tabwrite` / `array set` writes at run time is read from its
    // queue cells, as `pd_table_w` does for `tabread~`.
    if let Some((_, _, len)) = mtabs.iter().find(|(t, _, _)| *t == name) {
        return mtab_table(patch, src, &name, *len as usize);
    }
    table_of(patch, src, &name, &[])
}

/// The tables a control `tabwrite` / `array set` writes at run time as
/// `QueuePlan::mtabs` will list them (name, 0, points), for a check that runs before the queue plan is built
/// (build.rs's `tabosc4~` check); empty in hvcc mode and when `pdlang_control::control::pd_mtab_init` refuses (its own
/// refusal is then named later, after the reader's).
pub(in crate::lower) fn pre_queue_mtabs(patch: &Patch) -> Vec<(String, u32, u32)> {
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        return Vec::new();
    }
    match pdlang_control::control::pd_mtab_init(patch) {
        Ok(m) => m.into_iter().map(|(k, v)| (k, 0, v.len() as u32)).collect(),
        Err(_) => Vec::new(),
    }
}

/// The bits of an f64 (Pd's `union tabfudge`).
fn f64_bits<'ctx>(
    builder: &Builder<'ctx>,
    i64t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    builder
        .build_bit_cast(x, i64t, nm)
        .unwrap()
        .into_int_value()
}

fn bits_f64<'ctx>(
    builder: &Builder<'ctx>,
    f64t: inkwell::types::FloatType<'ctx>,
    x: IntValue<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    builder
        .build_bit_cast(x, f64t, nm)
        .unwrap()
        .into_float_value()
}

/// One sample of a pd-mode `tabosc4~` over `t` (its slot at `st`, [`TABOSC_WORDS`] words),
/// frequency `freq`; `buf`: a written table's run-time points (the writer's slot from [`TABW_BUF`]), `None`
/// reads the constant global. A table Pd does not accept ([`tabosc_npoints`]) outputs zeros. `len`: the current
/// length of a table `array size` resizes at run time ([`mtab_len`]; `pdlang_control::control::pd_resize_lens` checked
/// every length it can take is one Pd accepts), `None` for `t.data`'s.
///
/// `run`: the sample is one of a tick run (`abi::emit_block_loop`, `eval::PD_TABOSC_RUN_KEY`; a fixed length only,
/// `len` is `None`): it steps the running `dphase` alone, and the run's start and end do the tick's
/// ([`tabosc_run_start`], [`tabosc_run_end`]). Else the sample tests its place in the tick itself.
#[allow(clippy::too_many_arguments)]
pub(in crate::lower) fn tabosc_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    st: PointerValue<'ctx>,
    freq: FloatValue<'ctx>,
    buf: Option<PointerValue<'ctx>>,
    len: Option<IntValue<'ctx>>,
    run: bool,
) -> FloatValue<'ctx> {
    use crate::lower::rt::{load_f64, store_f64};
    use inkwell::IntPredicate as I;
    let Some(np) = tabosc_npoints(t.data.len()) else {
        return f32t.const_zero();
    };
    assert!(
        !run || len.is_none(),
        "a tick-run tabosc4~ has a fixed length"
    );
    if crate::lower::delay::single_precision() {
        return tabosc_sample_single(module, builder, f32t, i32t, t, st, freq, buf, len, np, run);
    }
    let llctx = module.get_context();
    let f64t = llctx.f64_type();
    let i64t = llctx.i64_type();
    let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
    let word =
        |w: usize, nm: &str| tabw_word(builder, i32t, st, i32t.const_int(w as u64, false), nm);
    let fnp = np as f64;
    // Pd's `x_fnpoints` (as an f64 and as its t_float), the index mask, `UNITBIT32 * fnpoints`, `(fnpoints - 1) *
    // UNITBIT32` and `x_finvnpoints` (`(t_float)(1. / npoints)`, widened): constants of a fixed table, else computed
    // from the current length with the same IEEE operations (each exact but the division, which Pd rounds the same).
    let (fnp_d, fnp_f, mask) = match len {
        None => (
            f64t.const_float(fnp),
            f32t.const_float(fnp),
            i32t.const_int(np as u64 - 1, false),
        ),
        Some(l) => {
            let npi = builder
                .build_int_sub(l, i32t.const_int(3, false), "to_npi")
                .unwrap();
            (
                builder
                    .build_signed_int_to_float(npi, f64t, "to_fnpd")
                    .unwrap(),
                builder
                    .build_signed_int_to_float(npi, f32t, "to_fnpf")
                    .unwrap(),
                builder
                    .build_int_sub(npi, i32t.const_int(1, false), "to_mask")
                    .unwrap(),
            )
        }
    };
    let xphp = word(TABOSC_XPH, "to_xphp");
    let dphp = word(TABOSC_DPH, "to_dphp");
    let tickp = word(TABOSC_TICK, "to_tickp");
    let convp = word(TABOSC_CONV, "to_convp");
    let dph_run = load_f64(builder, dphp, "to_dphr");
    // The tick start: `dphase = fnpoints * x_phase + UNITBIT32` (mulsd, addsd); a tick run's start did it.
    let tick_xph = (!run).then(|| {
        let tick = builder
            .build_load(i32t, tickp, "to_tick")
            .unwrap()
            .into_int_value();
        let xph = load_f64(builder, xphp, "to_xph");
        (tick, xph)
    });
    let dph = match tick_xph {
        None => dph_run,
        Some((tick, xph)) => {
            let d0 = tabosc_d0(builder, f64t, xph, fnp_d);
            let start = builder
                .build_int_compare(I::EQ, tick, i32t.const_zero(), "to_start")
                .unwrap();
            builder
                .build_select(start, d0, dph_run, "to_dph")
                .unwrap()
                .into_float_value()
        }
    };
    // The index and the fraction from the bits of `dphase`.
    let bits = f64_bits(builder, i64t, dph, "to_bits");
    let hi = builder
        .build_right_shift(bits, i64t.const_int(32, false), false, "to_hi64")
        .unwrap();
    let hi = builder.build_int_truncate(hi, i32t, "to_hi").unwrap();
    let idx = builder.build_and(hi, mask, "to_idx").unwrap();
    let lo = builder
        .build_and(bits, i64t.const_int(0xffff_ffff, false), "to_lo")
        .unwrap();
    let fb = builder
        .build_or(lo, i64t.const_int(0x4138_0000_0000_0000, false), "to_fb")
        .unwrap();
    let fd = builder
        .build_float_sub(
            bits_f64(builder, f64t, fb, "to_fd0"),
            f64t.const_float(UNITBIT32),
            "to_fd",
        )
        .unwrap();
    let frac = builder.build_float_trunc(fd, f32t, "to_frac").unwrap();
    // `dphase += *in * conv` (conv = fnpoints * x_conv, both f32).
    let xconv = builder
        .build_load(f32t, convp, "to_xconv")
        .unwrap()
        .into_float_value();
    let conv = builder.build_float_mul(fnp_f, xconv, "to_conv").unwrap();
    let inc = builder.build_float_mul(freq, conv, "to_inc").unwrap();
    let inc = builder.build_float_ext(inc, f64t, "to_incd").unwrap();
    let dph1 = builder.build_float_add(dph, inc, "to_dph1").unwrap();
    // The 4-point interpolation over tab[idx .. idx + 3].
    let at = |k: u64, nm: &str| {
        let j = builder
            .build_int_add(idx, i32t.const_int(k, false), &format!("{}_j", nm))
            .unwrap();
        load_at(builder, f32t, g, j, nm)
    };
    let a = at(0, "to_a");
    let b = at(1, "to_b");
    let c = at(2, "to_c");
    let d = at(3, "to_d");
    let three = f32t.const_float(3.0);
    let fsub = |l, r, nm| builder.build_float_sub(l, r, nm).unwrap();
    let fadd = |l, r, nm| builder.build_float_add(l, r, nm).unwrap();
    let fmul = |l, r, nm| builder.build_float_mul(l, r, nm).unwrap();
    let ext = |v, nm| builder.build_float_ext(v, f64t, nm).unwrap();
    let cmb = fsub(c, b, "to_cmb");
    let t0 = fadd(fsub(a, d, "to_amd"), fmul(cmb, three, "to_cmb3"), "to_t0");
    let t1 = fmul(t0, frac, "to_t1");
    let t2 = fsub(t1, fadd(a, a, "to_2a"), "to_t2");
    let t3 = fadd(t2, fsub(fmul(b, three, "to_3b"), d, "to_3bmd"), "to_t3");
    let fracd = ext(frac, "to_fracd");
    let k = fmul(
        fsub(f64t.const_float(1.0), fracd, "to_1mf"),
        f64t.const_float(f64::from_bits(0x3fc5_5555_a000_0000)),
        "to_k",
    );
    let o = fadd(
        fmul(ext(t3, "to_t3d"), k, "to_t3k"),
        ext(cmb, "to_cmbd"),
        "to_o1",
    );
    let o = fadd(fmul(o, fracd, "to_o2"), ext(b, "to_bd"), "to_o3");
    let out = builder.build_float_trunc(o, f32t, "to_out").unwrap();
    store_f64(builder, dphp, dph1);
    let Some((tick, xph)) = tick_xph else {
        return out;
    };
    // The tick end: renormalise `x_phase` (Pd's tabfudge), then the next sample starts a new tick.
    let tick1 = builder
        .build_int_add(tick, i32t.const_int(1, false), "to_tick1")
        .unwrap();
    let end = builder
        .build_int_compare(I::EQ, tick1, i32t.const_int(64, false), "to_end")
        .unwrap();
    let (ufv, ufm1, ufhi, finv) = match len {
        None => tabosc_renorm_consts(f64t, i64t, np),
        Some(_) => {
            let ufv = fmul(f64t.const_float(UNITBIT32), fnp_d, "to_uf");
            let ufhi = builder
                .build_and(
                    f64_bits(builder, i64t, ufv, "to_ufb"),
                    i64t.const_int(0xffff_ffff_0000_0000, false),
                    "to_ufhi",
                )
                .unwrap();
            let inv = builder
                .build_float_div(f64t.const_float(1.0), fnp_d, "to_inv")
                .unwrap();
            let inv = builder.build_float_trunc(inv, f32t, "to_invf").unwrap();
            (
                ufv,
                fsub(ufv, f64t.const_float(UNITBIT32), "to_ufm1"),
                ufhi,
                ext(inv, "to_finv"),
            )
        }
    };
    let xn = tabosc_renorm(builder, f64t, i64t, dph1, (ufv, ufm1, ufhi, finv));
    let xph1 = builder
        .build_select(end, xn, xph, "to_xph1")
        .unwrap()
        .into_float_value();
    store_f64(builder, xphp, xph1);
    let tick2 = builder
        .build_select(end, i32t.const_zero(), tick1, "to_tick2")
        .unwrap()
        .into_int_value();
    builder.build_store(tickp, tick2).unwrap();
    out
}

/// Pd's tick start in double: `dphase = fnpoints * x_phase + UNITBIT32` (mulsd, addsd).
fn tabosc_d0<'ctx>(
    builder: &Builder<'ctx>,
    f64t: inkwell::types::FloatType<'ctx>,
    xph: FloatValue<'ctx>,
    fnp_d: FloatValue<'ctx>,
) -> FloatValue<'ctx> {
    let d0 = builder.build_float_mul(xph, fnp_d, "to_d0m").unwrap();
    builder
        .build_float_add(d0, f64t.const_float(UNITBIT32), "to_d0")
        .unwrap()
}

/// The constants of Pd's tick-end renormalisation for a table of `np` accepted points: `UNITBIT32 * fnpoints`,
/// `(fnpoints - 1) * UNITBIT32`, the high word of the first and `x_finvnpoints` (`(t_float)(1. / npoints)`, widened).
fn tabosc_renorm_consts<'ctx>(
    f64t: inkwell::types::FloatType<'ctx>,
    i64t: inkwell::types::IntType<'ctx>,
    np: u32,
) -> (
    FloatValue<'ctx>,
    FloatValue<'ctx>,
    IntValue<'ctx>,
    FloatValue<'ctx>,
) {
    let fnp = np as f64;
    let uf = UNITBIT32 * fnp;
    (
        f64t.const_float(uf),
        f64t.const_float((fnp - 1.0) * UNITBIT32),
        i64t.const_int(uf.to_bits() & 0xffff_ffff_0000_0000, false),
        f64t.const_float((1.0 / fnp) as f32 as f64),
    )
}

/// Pd's tick end in double: `x_phase` from the tick's last `dphase` (`dph1`): `y = (fnpoints - 1) * UNITBIT32 +
/// dphase`, its high word replaced by that of `UNITBIT32 * fnpoints`, less that, times `x_finvnpoints` (`c`:
/// [`tabosc_renorm_consts`]' four values, or the same computed from a run-time length).
fn tabosc_renorm<'ctx>(
    builder: &Builder<'ctx>,
    f64t: inkwell::types::FloatType<'ctx>,
    i64t: inkwell::types::IntType<'ctx>,
    dph1: FloatValue<'ctx>,
    c: (
        FloatValue<'ctx>,
        FloatValue<'ctx>,
        IntValue<'ctx>,
        FloatValue<'ctx>,
    ),
) -> FloatValue<'ctx> {
    let (ufv, ufm1, ufhi, finv) = c;
    let y = builder.build_float_add(ufm1, dph1, "to_y").unwrap();
    let yb = builder
        .build_and(
            f64_bits(builder, i64t, y, "to_yb0"),
            i64t.const_int(0xffff_ffff, false),
            "to_ylo",
        )
        .unwrap();
    let yb = builder.build_or(yb, ufhi, "to_yb").unwrap();
    let xn = builder
        .build_float_sub(bits_f64(builder, f64t, yb, "to_yd"), ufv, "to_xn0")
        .unwrap();
    builder.build_float_mul(xn, finv, "to_xn").unwrap()
}

/// The start of a tick run (`abi::emit_block_loop`) for a pd-mode `tabosc4~` of `np` accepted points, a fixed
/// length, whose slot is at `st`: when the run starts a tick (`at0`, its place in the tick is 0) the running
/// `dphase` is Pd's tick start from `x_phase` ([`tabosc_sample`]'s, after the queue's phase: [`tabosc_apply`] runs
/// first), else it keeps the slot's. The run's samples then step it alone.
pub(in crate::lower) fn tabosc_run_start<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    st: PointerValue<'ctx>,
    np: u32,
    at0: IntValue<'ctx>,
) {
    use crate::lower::rt::{load_f64, store_f64};
    let llctx = i32t.get_context();
    let word =
        |w: usize, nm: &str| tabw_word(builder, i32t, st, i32t.const_int(w as u64, false), nm);
    let xphp = word(TABOSC_XPH, "tos_xphp");
    let dphp = word(TABOSC_DPH, "tos_dphp");
    if crate::lower::delay::single_precision() {
        let f32t = llctx.f32_type();
        let ld = |p: PointerValue<'ctx>, nm: &str| {
            builder.build_load(f32t, p, nm).unwrap().into_float_value()
        };
        let xph = ld(xphp, "tos_xph");
        let dph_run = ld(dphp, "tos_dphr");
        let d0 = builder
            .build_float_mul(f32t.const_float(np as f64), xph, "to_d0")
            .unwrap();
        let dph = builder.build_select(at0, d0, dph_run, "tos_dph").unwrap();
        builder.build_store(dphp, dph).unwrap();
    } else {
        let f64t = llctx.f64_type();
        let xph = load_f64(builder, xphp, "tos_xph");
        let dph_run = load_f64(builder, dphp, "tos_dphr");
        let d0 = tabosc_d0(builder, f64t, xph, f64t.const_float(np as f64));
        let dph = builder
            .build_select(at0, d0, dph_run, "tos_dph")
            .unwrap()
            .into_float_value();
        store_f64(builder, dphp, dph);
    }
}

/// The end of a tick run that ends a tick (`abi::emit_tick_run_end`) for the `tabosc4~` of [`tabosc_run_start`]:
/// `x_phase` renormalised from the tick's last `dphase`, as the per-sample kernel does after a tick's last sample.
/// (The run's end also stores the slot's place in the tick, the caller's.)
pub(in crate::lower) fn tabosc_run_end<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    st: PointerValue<'ctx>,
    np: u32,
) {
    use crate::lower::rt::{load_f64, store_f64};
    let llctx = i32t.get_context();
    let f32t = llctx.f32_type();
    let word =
        |w: usize, nm: &str| tabw_word(builder, i32t, st, i32t.const_int(w as u64, false), nm);
    let xphp = word(TABOSC_XPH, "toe_xphp");
    let dphp = word(TABOSC_DPH, "toe_dphp");
    if crate::lower::delay::single_precision() {
        let dph1 = builder
            .build_load(f32t, dphp, "toe_dph")
            .unwrap()
            .into_float_value();
        let mask = i32t.const_int(np as u64 - 1, false);
        let xn = tabosc_renorm_single(builder, f32t, i32t, dph1, f32t.const_float(np as f64), mask);
        builder.build_store(xphp, xn).unwrap();
    } else {
        let f64t = llctx.f64_type();
        let i64t = llctx.i64_type();
        let dph1 = load_f64(builder, dphp, "toe_dph");
        let c = tabosc_renorm_consts(f64t, i64t, np);
        let xn = tabosc_renorm(builder, f64t, i64t, dph1, c);
        store_f64(builder, xphp, xn);
    }
}

/// [`tabosc_renorm`] under `-fprecision=single`: `x_phase` is `dphase` (`dph1`) less its whole turns of `fnp` points
/// (`mask` = `fnp - 1`), times `1.0f / fnp`.
fn tabosc_renorm_single<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    dph1: FloatValue<'ctx>,
    fnp: FloatValue<'ctx>,
    mask: IntValue<'ctx>,
) -> FloatValue<'ctx> {
    let (jp, _) = floor_split(builder, f32t, i32t, dph1, "to_jp");
    let jm = builder.build_and(jp, mask, "to_jm").unwrap();
    let turns = builder.build_int_sub(jp, jm, "to_turns").unwrap();
    let turnsf = builder
        .build_signed_int_to_float(turns, f32t, "to_turnsf")
        .unwrap();
    let finv = builder
        .build_float_div(f32t.const_float(1.0), fnp, "to_finv")
        .unwrap();
    let xn = builder.build_float_sub(dph1, turnsf, "to_xn0").unwrap();
    builder.build_float_mul(xn, finv, "to_xn").unwrap()
}

/// `floor(x)` as an i32 and `x - (float) floor(x)`, in float: the truncation stepped down by one where it lies above
/// `x` (a negative `x` with a fraction). Pd's tabfudge takes the same integer part from the bits of `x + UNITBIT32`.
fn floor_split<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    nm: &str,
) -> (IntValue<'ctx>, FloatValue<'ctx>) {
    let t = cvtt_i32(builder, i32t, x, -2147483649.0, nm);
    let tf = builder
        .build_signed_int_to_float(t, f32t, &format!("{}_tf", nm))
        .unwrap();
    let above = builder
        .build_float_compare(inkwell::FloatPredicate::OLT, x, tf, &format!("{}_up", nm))
        .unwrap();
    let t1 = builder
        .build_int_sub(t, i32t.const_int(1, false), &format!("{}_t1", nm))
        .unwrap();
    let i = builder
        .build_select(above, t1, t, &format!("{}_fl", nm))
        .unwrap()
        .into_int_value();
    let f = builder
        .build_signed_int_to_float(i, f32t, &format!("{}_flf", nm))
        .unwrap();
    (
        i,
        builder
            .build_float_sub(x, f, &format!("{}_fr", nm))
            .unwrap(),
    )
}

/// [`tabosc_sample`] under `-fprecision=single`: d_osc.c's `tabosc4_tilde_perform` in binary32. Pd's double
/// `x_phase` and `dphase` are floats (the slot's [`TABOSC_XPH`] / [`TABOSC_DPH`] words hold an f32 each); `dphase`
/// counts table points, its integer part (a floor, as Pd's tabfudge takes it) masked to the table is the index and
/// the rest is `frac`; `(1.-frac)` is `1.0f - frac`. At the tick end `x_phase` is `dphase` less its whole turns of
/// `fnpoints` points, times `1.0f / fnpoints` (a power of two, so exact).
#[allow(clippy::too_many_arguments)]
fn tabosc_sample_single<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    t: &TabSig,
    st: PointerValue<'ctx>,
    freq: FloatValue<'ctx>,
    buf: Option<PointerValue<'ctx>>,
    len: Option<IntValue<'ctx>>,
    np: u32,
    run: bool,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
    let word =
        |w: usize, nm: &str| tabw_word(builder, i32t, st, i32t.const_int(w as u64, false), nm);
    let (fnp, mask) = match len {
        None => (
            f32t.const_float(np as f64),
            i32t.const_int(np as u64 - 1, false),
        ),
        Some(l) => {
            let npi = builder
                .build_int_sub(l, i32t.const_int(3, false), "to_npi")
                .unwrap();
            (
                builder
                    .build_signed_int_to_float(npi, f32t, "to_fnpf")
                    .unwrap(),
                builder
                    .build_int_sub(npi, i32t.const_int(1, false), "to_mask")
                    .unwrap(),
            )
        }
    };
    let ld = |p: PointerValue<'ctx>, nm: &str| {
        builder.build_load(f32t, p, nm).unwrap().into_float_value()
    };
    let xphp = word(TABOSC_XPH, "to_xphp");
    let dphp = word(TABOSC_DPH, "to_dphp");
    let tickp = word(TABOSC_TICK, "to_tickp");
    let convp = word(TABOSC_CONV, "to_convp");
    let dph_run = ld(dphp, "to_dphr");
    // The tick start: `dphase = fnpoints * x_phase`; a tick run's start did it ([`tabosc_run_start`]).
    let tick_xph = (!run).then(|| {
        let tick = builder
            .build_load(i32t, tickp, "to_tick")
            .unwrap()
            .into_int_value();
        (tick, ld(xphp, "to_xph"))
    });
    let dph = match tick_xph {
        None => dph_run,
        Some((tick, xph)) => {
            let d0 = builder.build_float_mul(fnp, xph, "to_d0").unwrap();
            let start = builder
                .build_int_compare(I::EQ, tick, i32t.const_zero(), "to_start")
                .unwrap();
            builder
                .build_select(start, d0, dph_run, "to_dph")
                .unwrap()
                .into_float_value()
        }
    };
    let (ip, frac) = floor_split(builder, f32t, i32t, dph, "to_ip");
    let idx = builder.build_and(ip, mask, "to_idx").unwrap();
    // `dphase += *in * conv` (conv = fnpoints * x_conv).
    let xconv = ld(convp, "to_xconv");
    let conv = builder.build_float_mul(fnp, xconv, "to_conv").unwrap();
    let inc = builder.build_float_mul(freq, conv, "to_inc").unwrap();
    let dph1 = builder.build_float_add(dph, inc, "to_dph1").unwrap();
    let at = |k: u64, nm: &str| {
        let j = builder
            .build_int_add(idx, i32t.const_int(k, false), &format!("{}_j", nm))
            .unwrap();
        load_at(builder, f32t, g, j, nm)
    };
    let a = at(0, "to_a");
    let b = at(1, "to_b");
    let c = at(2, "to_c");
    let d = at(3, "to_d");
    let three = f32t.const_float(3.0);
    let fsub = |l, r, nm| builder.build_float_sub(l, r, nm).unwrap();
    let fadd = |l, r, nm| builder.build_float_add(l, r, nm).unwrap();
    let fmul = |l, r, nm| builder.build_float_mul(l, r, nm).unwrap();
    // The double kernel's terms in its order, in float.
    let cmb = fsub(c, b, "to_cmb");
    let t0 = fadd(fsub(a, d, "to_amd"), fmul(cmb, three, "to_cmb3"), "to_t0");
    let t1 = fmul(t0, frac, "to_t1");
    let t2 = fsub(t1, fadd(a, a, "to_2a"), "to_t2");
    let t3 = fadd(t2, fsub(fmul(b, three, "to_3b"), d, "to_3bmd"), "to_t3");
    let k = fmul(
        fsub(f32t.const_float(1.0), frac, "to_1mf"),
        f32t.const_float(0.1666667f32 as f64),
        "to_k",
    );
    let o = fadd(fmul(t3, k, "to_t3k"), cmb, "to_o1");
    let out = fadd(fmul(o, frac, "to_o2"), b, "to_out");
    builder.build_store(dphp, dph1).unwrap();
    let Some((tick, xph)) = tick_xph else {
        return out;
    };
    // The tick end: `x_phase` from `dphase` less its whole turns.
    let tick1 = builder
        .build_int_add(tick, i32t.const_int(1, false), "to_tick1")
        .unwrap();
    let end = builder
        .build_int_compare(I::EQ, tick1, i32t.const_int(64, false), "to_end")
        .unwrap();
    let xn = tabosc_renorm_single(builder, f32t, i32t, dph1, fnp, mask);
    let xph1 = builder
        .build_select(end, xn, xph, "to_xph1")
        .unwrap()
        .into_float_value();
    builder.build_store(xphp, xph1).unwrap();
    let tick2 = builder
        .build_select(end, i32t.const_zero(), tick1, "to_tick2")
        .unwrap()
        .into_int_value();
    builder.build_store(tickp, tick2).unwrap();
    out
}

/// Apply a queue-driven `tabosc4~`'s pending phase to its slot at `base` (before the
/// sample's signal). `cells`: its two queue cells (the phase, an f32 as Pd's t_float, and the pending flag). At a tick
/// start (the slot's tick index is 0) a pending phase becomes Pd's `x_phase` (f32 -> f64, `tabosc4_tilde_ft1`) and the
/// flag is cleared; on any other sample the flag waits (Pd's perform reads `x_phase` only at the tick start).
pub(in crate::lower) fn tabosc_apply<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    cells: PointerValue<'ctx>,
    nm: &str,
) {
    use crate::lower::rt::{load_f64, store_f64};
    use inkwell::FloatPredicate as F;
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let i32t = llctx.i32_type();
    let cell = |k: u64, s: &str| {
        unsafe { builder.build_in_bounds_gep(f32t, cells, &[i32t.const_int(k, false)], s) }.unwrap()
    };
    let php = cell(0, &format!("{}_php", nm));
    let fp = cell(1, &format!("{}_fp", nm));
    let flag = builder
        .build_load(f32t, fp, &format!("{}_flag", nm))
        .unwrap()
        .into_float_value();
    let ph = builder
        .build_load(f32t, php, &format!("{}_ph", nm))
        .unwrap()
        .into_float_value();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let tickp = word(TABOSC_TICK, "tickp");
    let xphp = word(TABOSC_XPH, "xphp");
    let tick = builder
        .build_load(i32t, tickp, &format!("{}_tick", nm))
        .unwrap()
        .into_int_value();
    let start = builder
        .build_int_compare(I::EQ, tick, i32t.const_zero(), &format!("{}_start", nm))
        .unwrap();
    let pend = builder
        .build_float_compare(F::ONE, flag, f32t.const_zero(), &format!("{}_pend", nm))
        .unwrap();
    let set = builder
        .build_and(start, pend, &format!("{}_set", nm))
        .unwrap();
    if crate::lower::delay::single_precision() {
        // `x_phase` is a float ([`tabosc_sample_single`]).
        let xph0 = builder
            .build_load(f32t, xphp, &format!("{}_xph0", nm))
            .unwrap()
            .into_float_value();
        let xph1 = builder
            .build_select(set, ph, xph0, &format!("{}_xph1", nm))
            .unwrap()
            .into_float_value();
        builder.build_store(xphp, xph1).unwrap();
    } else {
        let xph0 = load_f64(builder, xphp, &format!("{}_xph0", nm));
        let phd = builder
            .build_float_ext(ph, f64t, &format!("{}_phd", nm))
            .unwrap();
        let xph1 = builder
            .build_select(set, phd, xph0, &format!("{}_xph1", nm))
            .unwrap()
            .into_float_value();
        store_f64(builder, xphp, xph1);
    }
    let flag1 = builder
        .build_select(set, f32t.const_zero(), flag, &format!("{}_flag1", nm))
        .unwrap()
        .into_float_value();
    builder.build_store(fp, flag1).unwrap();
}

/// The scalar model of d_osc.c's `tabosc4_tilde_perform` as libpd.a computes it, for the unit
/// tests: one tick of 64 frequency samples over table `data`, `x_conv` = `1.0f / sr`, the phase `xph` (Pd's
/// `x_phase`, updated).
#[cfg(test)]
pub(in crate::lower) fn tabosc_ref_tick(
    data: &[f32],
    xconv: f32,
    xph: &mut f64,
    input: &[f32; 64],
) -> [f32; 64] {
    let mut out = [0.0f32; 64];
    let Some(np) = tabosc_npoints(data.len()) else {
        return out;
    };
    let fnp = np as f32;
    let mask = (fnp - 1.0) as i32;
    let conv = fnp * xconv;
    let mut dphase = fnp as f64 * *xph + UNITBIT32;
    for (k, o) in out.iter_mut().enumerate() {
        let bits = dphase.to_bits();
        let idx = ((bits >> 32) as i32 & mask) as usize;
        let frac =
            (f64::from_bits((bits & 0xffff_ffff) | 0x4138_0000_0000_0000) - UNITBIT32) as f32;
        dphase += (input[k] * conv) as f64;
        let (a, b, c, d) = (data[idx], data[idx + 1], data[idx + 2], data[idx + 3]);
        let cmb = c - b;
        let t = ((a - d) + cmb * 3.0) * frac - (a + a) + (b * 3.0 - d);
        let kk = (1.0 - frac as f64) * f64::from_bits(0x3fc5_5555_a000_0000);
        *o = (((t as f64) * kk + cmb as f64) * frac as f64 + b as f64) as f32;
    }
    let uf = UNITBIT32 * fnp as f64;
    let y = (fnp as f64 - 1.0) * UNITBIT32 + dphase;
    let yb = (y.to_bits() & 0xffff_ffff) | (uf.to_bits() & 0xffff_ffff_0000_0000);
    *xph = (f64::from_bits(yb) - uf) * ((1.0 / fnp as f64) as f32 as f64);
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Vanilla Pd 0.56-5's `tabplay~` in libpd and pdlang mode (both exact).
//
// Source: `src/d_array.c` at pure-data f009fd8d, as the image's libpd.a compiles it (d_array.o):
//
// * `tabplay_tilde_new`: every channel's `d_phase = 0x7fffffff` (not playing), `x_limit = 0`.
// * `tabplay_tilde_list` (a `bang` is the empty list, a float a one-atom list): `start = (long)atom_getfloatarg(0)`,
//   `length = (long)atom_getfloatarg(1)` (`cvttss2si` to 64 bits: NaN and |f| >= 2^63 give INT64_MIN), `start < 0 ->
//   0`; `x_limit = length > 0 ? (int)(start + length) : 0x7fffffff`; `d_phase = (int)start`.
// * `tabplay_tilde_stop`: `d_phase = 0x7fffffff` (`x_limit` kept).
// * `tabplay_tilde_perform`, per 64-sample tick: no array or `npoints <= phase`: 64 zeros, phase kept. Else
//   `endphase = min(npoints, x_limit)`, `nxfer = min(endphase - phase, 64)`, `out[k] = buf[phase + k]` for `k <
//   nxfer` (the word's float, unchanged); then `phase + nxfer < endphase`: `phase += nxfer`; else `phase =
//   0x7fffffff`, the done clock (`clock_delay(x_clock, 0)`, the right outlet's bang) when no channel plays, and the
//   rest of the tick zeros.
//
// Per sample this is: play `buf[phase]` and step while `phase < min(npoints, x_limit)`, else 0 (the phase Pd sets to
// 0x7fffffff at the end is never read before the next message overwrites it). A message runs between ticks, so
// the queue's pending command is applied before the sample's signal ([`tabplay_apply`]).

/// The words of a `FilterKind::PdTabPlay` slot: 0 Pd's `d_phase` (i32, 0x7fffffff: not playing), 1 Pd's
/// `x_limit` (i32).
pub(in crate::lower) const TABPLAY_PH: usize = 0;
pub(in crate::lower) const TABPLAY_LIM: usize = 1;
pub(in crate::lower) const TABPLAY_WORDS: usize = 2;

/// The phase of a `tabplay~` that is not playing (Pd's 0x7fffffff).
pub(in crate::lower) const TABPLAY_STOPPED: i32 = 0x7fff_ffff;

/// The table a pd-mode `tabplay~` plays, as Pd loads it, and its message-driven `tabwrite~` if
/// one writes it (readers first); or the refusal naming why it is not lowered. `mtabs` as [`pd_table_w`]'s.
pub(in crate::lower) fn pd_tabplay(
    patch: &Patch,
    src: &pdparse::Node,
    mtabs: &[(String, u32, u32)],
) -> Result<TableData, Diag> {
    let name = match src.args.as_slice() {
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => s.clone(),
        [] => {
            return Err(refuse(
                src,
                "it names no table (Pd outputs zeros and reports no such array)",
            ))
        }
        [_] => {
            return Err(refuse(
                src,
                "its argument is not a table name (a number is not lowered)",
            ))
        }
        _ => {
            return Err(refuse(
                src,
                "it names more than one table (a multichannel tabplay~ is not lowered)",
            ))
        }
    };
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(true)
    };
    for e in patch.edges.iter().filter(|e| e.dst_node == src.index) {
        if e.dst_inlet > InletIdx::new(0) {
            return Err(refuse(
                src,
                &format!(
                    "a connection from node {} reaches its inlet {}, out of its range (Pd's tabplay~ has one inlet)",
                    e.src_node, e.dst_inlet
                ),
            ));
        }
        // A done outlet (its own or another tabplay~'s) is a control connection.
        if !ctl(e.src_node.untyped()) && !pdlang_control::control::pd_ctl_edge(patch, e) {
            return Err(refuse(
                src,
                &format!(
                    "a signal from node {} reaches its inlet (Pd's tabplay~ has no signal inlet: \"can't connect \
                     signal outlet to control inlet\")",
                    e.src_node
                ),
            ));
        }
        let set = patch
            .node(e.src_node)
            .map(|s| s.name == "msg" && s.body.first().map(|t| t == "set").unwrap_or(false))
            .unwrap_or(false);
        if set {
            return Err(refuse(
                src,
                &format!(
                    "a `set` message (node {}): {}",
                    e.src_node,
                    pdlang_control::control::PD_TABPLAY_SET_REFUSAL
                ),
            ));
        }
    }
    // The right (done) outlet is lowered (control/build_queue.rs `q_tabplay_done`); an
    // outlet past it is out of range.
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.src_node == src.index && e.src_outlet > OutletIdx::new(1))
    {
        return Err(refuse(
            src,
            &format!(
                "a connection from its outlet {} is out of its range (Pd's tabplay~ has two outlets)",
                e.src_outlet
            ),
        ));
    }
    if src.index >= NodeId::from_untyped(pdparse::SUB_BASE) {
        return Err(refuse(
            src,
            "it is inside a sub-patch or abstraction (a tabplay~ inside a signal sub-patch is not lowered)",
        ));
    }
    // hvcc mode: the table as hvcc's own table and writer rules lower it (a message-driven `tabwrite~` writes a
    // run-time slot, read from the writer's cells). A table the hvcc queue holds in cells (control `tabwrite` boxes
    // write it, `bq_hv_mtab_init`) is played from them (`mtab_buf`, by the table's name), as hvcc's `tabplay~` reads
    // the HvTable its `cTabwrite` writes.
    if patch.compat.rules().table_model() == TableModel::Hvcc {
        let cells = mtabs.iter().any(|(t, _, _)| *t == name);
        let (data, writer) = hv_table_of(patch, src, &name, cells)?;
        return Ok((data, writer.map(|w| (w, 0.0))));
    }
    // A table a control `tabwrite` / `array set` writes at run time is played from its
    // queue cells, as `pd_table_w` does for `tabread~`.
    if let Some((_, _, len)) = mtabs.iter().find(|(t, _, _)| *t == name) {
        return mtab_table(patch, src, &name, *len as usize);
    }
    table_of(patch, src, &name, &[])
}

/// x86's 64-bit `cvttss2si` of the f32 `x`: the truncated value inside the long range, INT64_MIN for NaN and outside.
fn cvtt_i64<'ctx>(
    builder: &Builder<'ctx>,
    i64t: inkwell::types::IntType<'ctx>,
    x: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    use inkwell::FloatPredicate as F;
    let ft = x.get_type();
    let ge = builder
        .build_float_compare(
            F::OGE,
            x,
            ft.const_float(-9223372036854775808.0),
            &format!("{}_ge", nm),
        )
        .unwrap();
    let lt = builder
        .build_float_compare(
            F::OLT,
            x,
            ft.const_float(9223372036854775808.0),
            &format!("{}_lt", nm),
        )
        .unwrap();
    let ok = builder.build_and(ge, lt, &format!("{}_ok", nm)).unwrap();
    let i = builder
        .build_float_to_signed_int(x, i64t, &format!("{}_i", nm))
        .unwrap();
    builder
        .build_select(
            ok,
            i,
            i64t.const_int(1u64 << 63, false),
            &format!("{}_cvt", nm),
        )
        .unwrap()
        .into_int_value()
}

/// Apply a queue-driven `tabplay~`'s pending command to its slot at `base` (before the
/// sample's signal). `cmd` is its three queue cells: the list's onset, its length and the command (0 none, 1 the list
/// method, 2 `stop`; the last message of the sample wins, as each method overwrites the phase). The command is
/// cleared. An onset of 2^31 or more (Pd's `(int)start` is out of the table's range: Pd reads outside the array) is
/// not modelled: the player stays silent. `tick`: in hvcc mode the queue delivers a message at its own sample, while
/// Pd runs it at the start of the 64-sample tick that holds its time; the command then waits in its cells until the
/// sample for which `tick` (an i1) is true. `None` in the pd modes, whose queue delivers at tick starts.
pub(in crate::lower) fn tabplay_apply<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    cmd: PointerValue<'ctx>,
    tick: Option<IntValue<'ctx>>,
    nm: &str,
) {
    use inkwell::FloatPredicate as F;
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let i64t = llctx.i64_type();
    let cell = |k: u64, s: &str| {
        unsafe { builder.build_in_bounds_gep(f32t, cmd, &[i32t.const_int(k, false)], s) }.unwrap()
    };
    let ldf = |p: PointerValue<'ctx>, s: &str| {
        builder
            .build_load(f32t, p, &format!("{}_{}", nm, s))
            .unwrap()
            .into_float_value()
    };
    let fp = cell(2, &format!("{}_fp", nm));
    let flag = ldf(fp, "flag");
    // hvcc mode: the decode (two f32 -> i64 conversions, `__aeabi_f2lz` on Cortex-M) runs in its own block, entered
    // only at a tick start with a command pending (`flag != 0`). Elsewhere every store below would write back the
    // value it loaded (no play, no stop, the flag kept), so skipping it changes nothing.
    let dec_end = tick.map(|t| {
        let func = builder
            .get_insert_block()
            .and_then(|b| b.get_parent())
            .expect("a function");
        let pend = builder
            .build_float_compare(F::UNE, flag, f32t.const_zero(), &format!("{}_pend", nm))
            .unwrap();
        let go = builder.build_and(t, pend, &format!("{}_go", nm)).unwrap();
        let bdec = llctx.append_basic_block(func, &format!("{}.dec", nm));
        let bend = llctx.append_basic_block(func, &format!("{}.decend", nm));
        builder.build_conditional_branch(go, bdec, bend).unwrap();
        builder.position_at_end(bdec);
        bend
    });
    let on = ldf(cell(0, &format!("{}_onp", nm)), "on");
    let len = ldf(cell(1, &format!("{}_lenp", nm)), "len");
    let play = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(1.0), &format!("{}_play", nm))
        .unwrap();
    let stop = builder
        .build_float_compare(F::OEQ, flag, f32t.const_float(2.0), &format!("{}_stop", nm))
        .unwrap();
    let s0 = cvtt_i64(builder, i64t, on, &format!("{}_s", nm));
    let sneg = builder
        .build_int_compare(I::SLT, s0, i64t.const_zero(), &format!("{}_sneg", nm))
        .unwrap();
    let start = builder
        .build_select(sneg, i64t.const_zero(), s0, &format!("{}_start", nm))
        .unwrap()
        .into_int_value();
    let l0 = cvtt_i64(builder, i64t, len, &format!("{}_l", nm));
    let lpos = builder
        .build_int_compare(I::SGT, l0, i64t.const_zero(), &format!("{}_lpos", nm))
        .unwrap();
    let sum = builder
        .build_int_add(start, l0, &format!("{}_sum", nm))
        .unwrap();
    let sum32 = builder
        .build_int_truncate(sum, i32t, &format!("{}_sum32", nm))
        .unwrap();
    let stopped = i32t.const_int(TABPLAY_STOPPED as u64, false);
    let lim_new = builder
        .build_select(lpos, sum32, stopped, &format!("{}_limn", nm))
        .unwrap()
        .into_int_value();
    let big = builder
        .build_int_compare(
            I::SGE,
            start,
            i64t.const_int(1u64 << 31, false),
            &format!("{}_big", nm),
        )
        .unwrap();
    let st32 = builder
        .build_int_truncate(start, i32t, &format!("{}_st32", nm))
        .unwrap();
    let ph_new = builder
        .build_select(big, stopped, st32, &format!("{}_phn", nm))
        .unwrap()
        .into_int_value();
    let word = |w: usize, s: &str| {
        tabw_word(
            builder,
            i32t,
            base,
            i32t.const_int(w as u64, false),
            &format!("{}_{}", nm, s),
        )
    };
    let php = word(TABPLAY_PH, "php");
    let limp = word(TABPLAY_LIM, "limp");
    let ph0 = builder
        .build_load(i32t, php, &format!("{}_ph0", nm))
        .unwrap()
        .into_int_value();
    let lim0 = builder
        .build_load(i32t, limp, &format!("{}_lim0", nm))
        .unwrap()
        .into_int_value();
    let ph_s = builder
        .build_select(stop, stopped, ph0, &format!("{}_phs", nm))
        .unwrap()
        .into_int_value();
    let ph1 = builder
        .build_select(play, ph_new, ph_s, &format!("{}_ph1", nm))
        .unwrap()
        .into_int_value();
    let lim1 = builder
        .build_select(play, lim_new, lim0, &format!("{}_lim1", nm))
        .unwrap()
        .into_int_value();
    builder.build_store(php, ph1).unwrap();
    builder.build_store(limp, lim1).unwrap();
    builder.build_store(fp, f32t.const_zero()).unwrap();
    if let Some(bend) = dec_end {
        builder.build_unconditional_branch(bend).unwrap();
        builder.position_at_end(bend);
    }
}

/// A pd-mode `tabplay~`'s phase word (Pd's `d_phase`) in its slot at `base`, now.
pub(in crate::lower) fn tabplay_phase<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let i32t = base.get_type().get_context().i32_type();
    let php = tabw_word(
        builder,
        i32t,
        base,
        i32t.const_int(TABPLAY_PH as u64, false),
        &format!("{}_p", nm),
    );
    builder.build_load(i32t, php, nm).unwrap().into_int_value()
}

/// 1.0 when this sample's [`tabplay_sample`] step reached the play's end, else 0.0: the
/// phase moved (from `ph0`, read before the step) and is now at `min(npoints, x_limit)`. That is Pd's
/// `phase + nxfer >= endphase` in the tick (d_array.c `tabplay_tilde_perform`, 0x149a), where it sets the done clock.
/// A player that is not playing never moves, so it never fires: after `stop`, for an onset at or past the end, or one
/// no message started.
pub(in crate::lower) fn tabplay_reached<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    ph0: IntValue<'ctx>,
    npoints: usize,
    nm: &str,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let llctx = base.get_type().get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ph1 = tabplay_phase(builder, base, &format!("{}_ph1", nm));
    let limp = tabw_word(
        builder,
        i32t,
        base,
        i32t.const_int(TABPLAY_LIM as u64, false),
        &format!("{}_limp", nm),
    );
    let lim = builder
        .build_load(i32t, limp, &format!("{}_lim", nm))
        .unwrap()
        .into_int_value();
    let n = i32t.const_int(npoints as u64, false);
    let lt = builder
        .build_int_compare(I::SLT, lim, n, &format!("{}_limlt", nm))
        .unwrap();
    let end = builder
        .build_select(lt, lim, n, &format!("{}_end", nm))
        .unwrap()
        .into_int_value();
    let moved = builder
        .build_int_compare(I::NE, ph1, ph0, &format!("{}_moved", nm))
        .unwrap();
    let at_end = builder
        .build_int_compare(I::SGE, ph1, end, &format!("{}_atend", nm))
        .unwrap();
    let hit = builder
        .build_and(moved, at_end, &format!("{}_hit", nm))
        .unwrap();
    builder
        .build_select(
            hit,
            f32t.const_float(1.0),
            f32t.const_zero(),
            &format!("{}_x", nm),
        )
        .unwrap()
        .into_float_value()
}

/// The [`Signal::TabPlay`] of the pd-mode `tabplay~` `n` with its state slot (and its
/// written table's slot) found or added in `lops_order` as the resolver does (lower/resolve.rs), and its table's
/// point count: a done-connected player is evaluated each sample even when its signal outlet reaches nothing.
pub(in crate::lower) fn tabplay_signal(
    patch: &Patch,
    n: &pdparse::Node,
    lops_order: &mut Vec<(usize, f32, FilterKind)>,
    mtabs: &[(String, u32, u32)],
) -> Result<(Signal, usize, usize), Diag> {
    let (data, writer) = pd_tabplay(patch, n, mtabs)?;
    let mut slot_of = |ni: usize, disc: f32, k: FilterKind| match lops_order
        .iter()
        .position(|(m, d, kk)| *m == ni && *d == disc && *kk == k)
    {
        Some(i) => i,
        None => {
            lops_order.push((ni, disc, k));
            lops_order.len() - 1
        }
    };
    let tslot = writer.map(|(w, disc)| slot_of(w, disc, FilterKind::PdTab));
    let slot = slot_of(n.index.untyped(), 0.0, FilterKind::PdTabPlay);
    let npts = data.len();
    Ok((
        Signal::TabPlay(
            MemoKey::node(n.index.untyped()),
            slot,
            Box::new(TabSig {
                interp: false,
                name: match n.args.first() {
                    Some(Arg::Sym(s)) => s.clone(),
                    _ => String::new(),
                },
                data,
                slot: tslot,
                alts: Vec::new(),
            }),
        ),
        slot,
        npts,
    ))
}

/// One sample of a pd-mode `tabplay~` over `t` with its state slot at `base`; `buf`: the
/// table's run-time points (a written table's slot from [`TABW_BUF`]), `None` reads the constant global.
pub(in crate::lower) fn tabplay_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    t: &TabSig,
    base: PointerValue<'ctx>,
    buf: Option<PointerValue<'ctx>>,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let n = i32t.const_int(t.data.len() as u64, false);
    let php = tabw_word(
        builder,
        i32t,
        base,
        i32t.const_int(TABPLAY_PH as u64, false),
        "tp_php",
    );
    let limp = tabw_word(
        builder,
        i32t,
        base,
        i32t.const_int(TABPLAY_LIM as u64, false),
        "tp_limp",
    );
    let ph = builder
        .build_load(i32t, php, "tp_ph")
        .unwrap()
        .into_int_value();
    let lim = builder
        .build_load(i32t, limp, "tp_lim")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(I::SLT, lim, n, "tp_limlt")
        .unwrap();
    let end = builder
        .build_select(lt, lim, n, "tp_end")
        .unwrap()
        .into_int_value();
    let nonneg = builder
        .build_int_compare(I::SGE, ph, i32t.const_zero(), "tp_nn")
        .unwrap();
    let before = builder.build_int_compare(I::SLT, ph, end, "tp_lt").unwrap();
    let on = builder.build_and(nonneg, before, "tp_on").unwrap();
    let idx = builder
        .build_select(on, ph, i32t.const_zero(), "tp_idx")
        .unwrap()
        .into_int_value();
    let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
    let v = load_at(builder, f32t, g, idx, "tp_v");
    let out = builder
        .build_select(on, v, f32t.const_zero(), "tp_out")
        .unwrap()
        .into_float_value();
    let ph1 = builder
        .build_int_add(ph, i32t.const_int(1, false), "tp_ph1")
        .unwrap();
    let ph2 = builder
        .build_select(on, ph1, ph, "tp_ph2")
        .unwrap()
        .into_int_value();
    builder.build_store(php, ph2).unwrap();
    out
}

/// The memo key under which the per-sample body seeds the sample's index in Pd's 64-sample tick (an f32 holding 0..63;
/// abi.rs `emit_block_loop`, from the tick cell `bgm_blk_rings` allocates for a patch with a `tabreceive~`), read by
/// [`tabrecv_sample`].
pub(in crate::lower) const TABRECV_TICK_KEY: MemoKey = MemoKey::TabrecvTick;

/// Pd's `block_set` arguments (d_ugen.c) of a `block~` / `switch~` box that leave the block length at the parent's
/// 64: block size 0 or 64, overlap 0 or 1, up-sampling 0 or 1 (a non-positive one is 1), offset 0.
fn block_args_keep_64(n: &pdparse::Node) -> bool {
    let ok = |i: usize, allowed: &[f64]| match n.args.get(i) {
        None => true,
        Some(Arg::Num(v)) => allowed.contains(v),
        Some(Arg::Sym(_)) => false,
    };
    n.args.len() <= 4
        && ok(0, &[0.0, 64.0])
        && ok(1, &[0.0, 1.0])
        && ok(2, &[0.0, 1.0])
        && ok(3, &[0.0])
}

/// The box of `patch` that may change the block length of a `tabreceive~`'s canvas (Pd copies `n` points a tick, `n` the
/// canvas's block length): a `block~` / `switch~` whose arguments reblock. The owner chain of a canvas is not recorded
/// in the pd modes, so any such box of the patch counts.
fn reblocking_box(patch: &Patch) -> Option<&pdparse::Node> {
    patch.nodes.iter().find(|m| {
        m.kind == NodeKind::Object
            && matches!(m.name.as_str(), "block~" | "switch~")
            && !block_args_keep_64(m)
    })
}

/// The block length of the canvas of the `tabreceive~` `src`, which sets how many points of its table Pd copies a block:
/// 64 for a canvas outside every reblocked one, the `block~` length `N` for one inside a region (`unit/region.rs`, whose
/// loop seeds the sample's index under [`TABRECV_TICK_KEY`]), or the first reblocking box of the patch when the canvas
/// cannot be placed: a root-canvas `block~` (it reblocks the whole patch), a reblocking `switch~`, a `block~` that is
/// not a region, or an owner chain the front end did not record to the root.
pub(in crate::lower) fn tabrecv_block<'a>(
    patch: &'a Patch,
    src: &pdparse::Node,
) -> Result<usize, &'a pdparse::Node> {
    use crate::lower::unit::region;
    let Some(first) = reblocking_box(patch) else {
        return Ok(64);
    };
    let k = region::canvas_of(src.index.untyped());
    let mut inside = None;
    for b in patch.nodes.iter().filter(|m| {
        m.kind == NodeKind::Object
            && matches!(m.name.as_str(), "block~" | "switch~")
            && !block_args_keep_64(m)
    }) {
        let c = region::canvas_of(b.index.untyped());
        if b.name != "block~" || c == 0 {
            return Err(b);
        }
        if region::strictly_within(patch, k, c) {
            match region::shape_of(patch, b) {
                Some(sh) => inside = Some(sh.n),
                None => return Err(b),
            }
        }
    }
    match inside {
        Some(n) => Ok(n),
        None if region::chain_recorded(patch, k) => Ok(64),
        None => Err(first),
    }
}

/// The number of points a tick of the `tabsend~` `s` stores from point 0, as the lowering builds it: 64 for a sender
/// of a canvas below one tick, whose window unit stores the table's first 64 points after the tick's runs
/// (`unit/subtab.rs`), [`tabrecv_block`] for every other one.
pub(in crate::lower) fn tabsend_block<'a>(
    patch: &'a Patch,
    s: &pdparse::Node,
) -> Result<usize, &'a pdparse::Node> {
    match crate::lower::unit::subtab::sender_sub_tick(patch, s) {
        Some(_) => Ok(64),
        None => tabrecv_block(patch, s),
    }
}

/// The region canvas node `i` runs in: the nearest canvas from `i`'s own up its recorded owner chain that holds a
/// `block~` or `switch~`, when that box makes a region (`unit/region.rs` `shape_of`). `None` for a node outside every
/// region, or whose chain the front end did not record.
pub(in crate::lower) fn region_canvas(patch: &Patch, i: usize) -> Option<usize> {
    use crate::lower::unit::region;
    let mut c = region::canvas_of(i);
    for _ in 0..64 {
        if c == 0 {
            return None;
        }
        if let Some(b) = patch.nodes.iter().find(|b| {
            b.kind == NodeKind::Object
                && matches!(b.name.as_str(), "block~" | "switch~")
                && region::canvas_of(b.index.untyped()) == c
        }) {
            return region::shape_of(patch, b).map(|_| c);
        }
        match patch.canvases.get(&c) {
            Some((parent, _)) if *parent != c => c = *parent,
            _ => return None,
        }
    }
    None
}

/// A `tabreceive~`'s table: its load-time points, the node of the `tabsend~` that writes it, if one, and the message-driven
/// `tabwrite~` that writes it, if one (its slot, [`WriterSlot`]); never both writers ([`pd_tabrecv`]).
type RecvTable = (Rc<[f32]>, Option<usize>, WriterSlot);

/// The table a pd-mode `tabreceive~` copies each tick, as Pd loads it, and the node that writes it, if one:
/// `Ok(Some((points, sender, writer)))` for a patch table that nothing writes or that a control `tabwrite` / `array set`
/// writes at run time (its load-time points; the lowering reads its queue cells), that one `tabsend~` writes (`sender`) or
/// that one message-driven top-level `tabwrite~` writes after the receiver in Pd's DSP order (`writer`), `Ok(None)` for a
/// box with no argument (Pd's empty array name: it outputs zeros and posts no error), or the refusal naming `tabreceive~`
/// and why the shape is not lowered. `mtabs` is the queue plan's run-time-written tables.
pub(in crate::lower) fn pd_tabrecv(
    patch: &Patch,
    src: &pdparse::Node,
    mtabs: &[(String, u32, u32)],
) -> Result<Option<RecvTable>, Diag> {
    let name = match src.args.as_slice() {
        [] => None,
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => Some(s.clone()),
        [_] => {
            return Err(refuse(
                src,
                "its argument is not a table name (Pd: \"expected symbolic array name, got number instead\", and the \
                 output is zeros)",
            ))
        }
        _ => {
            return Err(refuse(
                src,
                "it names more than one table (a multichannel `tabreceive~` is not lowered)",
            ))
        }
    };
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(true)
    };
    if let Some(e) = patch.edges.iter().find(|e| e.dst_node == src.index) {
        let set = patch
            .node(e.src_node)
            .map(|s| s.name == "msg" && s.body.first().map(|t| t == "set").unwrap_or(false))
            .unwrap_or(false);
        let why = if e.dst_inlet > InletIdx::new(0) {
            format!(
                "a connection from node {} reaches its inlet {}, out of its range (Pd's tabreceive~ has one inlet)",
                e.src_node, e.dst_inlet
            )
        } else if set {
            format!(
                "a `set` message (node {}) re-targets it at run time, which is not lowered (Pd's `set` renames the \
                 table it copies)",
                e.src_node
            )
        } else if !ctl(e.src_node.untyped()) && !pdlang_control::control::pd_ctl_edge(patch, e) {
            format!(
                "a signal from node {} reaches its inlet (Pd's tabreceive~ has no signal inlet: \"can't connect \
                 signal outlet to control inlet\")",
                e.src_node
            )
        } else {
            format!(
                "a message from node {} reaches its inlet (its only method is `set`: a float, bang or list into it \
                 is a Pd error)",
                e.src_node
            )
        };
        return Err(refuse(src, &why));
    }
    if let Some(e) = patch
        .edges
        .iter()
        .find(|e| e.src_node == src.index && e.src_outlet > OutletIdx::new(0))
    {
        return Err(refuse(
            src,
            &format!(
                "a connection from its outlet {} is out of its range (Pd's tabreceive~ has one outlet)",
                e.src_outlet
            ),
        ));
    }
    let block = match tabrecv_block(patch, src) {
        Ok(n) => n,
        Err(b) => {
            return Err(refuse(
                src,
                &format!(
                    "`{}` (node {}) may change the block length (Pd copies one block of the table per tick, which is not \
                     64 samples there)",
                    b.name, b.index
                ),
            ))
        }
    };
    let Some(name) = name else {
        return Ok(None);
    };
    // The `tabsend~` boxes that name the table: exactly one is the table's writer, lowered by `pd_tabsend`.
    let senders: Vec<&pdparse::Node> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && n.name == "tabsend~"
                && n.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if *s == name))
        })
        .collect();
    if senders.len() > 1 {
        return Err(refuse(
            src,
            &format!(
                "table `{}` is written by {} `tabsend~` objects (nodes {}): two writers of one table are not lowered",
                name,
                senders.len(),
                senders
                    .iter()
                    .map(|s| s.index.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    let sender = senders.first().map(|s| s.index.untyped());
    // A table a control `tabwrite` / `array set` writes at run time: its points are the queue's cells
    // (`mtab_buf`), which change only between DSP ticks. Pd's `tabreceive_perform` copies the first
    // `min(points, N)` points as they stand at each run of the receiver's canvas, so the copy is the cells at the
    // sample's place in the block, in a canvas of 64 or a reblocked one, and zeros past the table's end. The control
    // layer (`pd_mtab_init`) refused a second writer of the table (`tabwrite~` / `tabsend~` / `soundfiler`) first.
    // A table whose cells its one `tabsend~` stores into, for a control `tabread` (`pd_mtab_send_key`), is read
    // through the sender as below: the cells hold the sender's last run only between ticks.
    let send_cells = sender.is_some_and(|s| tabsend_in_cells(mtabs, s));
    if let (Some((_, _, len)), false) = (mtabs.iter().find(|(t, _, _)| *t == name), send_cells) {
        if let Some(s) = sender {
            return Err(refuse(
                src,
                &format!(
                    "table `{}` is written at run time by a control `tabwrite` / `array set` and by `tabsend~` (node \
                     {}): two writers of one table are not lowered",
                    name, s
                ),
            ));
        }
        let (data, _) = mtab_table(patch, src, &name, *len as usize)?;
        return Ok(Some((data, None, None)));
    }
    if let Some(s) = senders.first() {
        // Pd's `tabsend~` stores `min(N, points)` points at each run of its own canvas and a `tabreceive~` copies
        // `min(N', points)` at each run of its own, in the order of the whole patch's DSP sort. Only a sender and a
        // receiver of one region (one block length, one run, one sort: a plain sub-patch below the region's canvas runs
        // as one box of its parent's chain) are built across a block length other than 64.
        // A sender of a canvas below one tick stores, through its window, the table's first 64 points a tick as a
        // sender of 64 does (`unit/subtab.rs`). A region reading a table that a sender of 64 outside every reblocked
        // canvas writes copies the first 64 points of the tick it runs in, or of the tick before when Pd runs it
        // before the sender, and the load-time points after them (`unit/region.rs` `fed_receivers`).
        let sender_block = tabsend_block(patch, s);
        let same_region = region_canvas(patch, s.index.untyped())
            .is_some_and(|c| Some(c) == region_canvas(patch, src.index.untyped()));
        let fed = crate::lower::unit::region::fed_sender(patch, src) == Some(s.index.untyped());
        if !fed && (sender_block.ok() != Some(block) || (block != 64 && !same_region)) {
            return Err(refuse(
                src,
                &format!(
                    "table `{}` is written by `tabsend~` (node {}) in a canvas of {} samples and read in a canvas of {}: \
                     not built across canvases of different block lengths or two canvases of one reblocked length (Pd stores \
                     `min(N, points)` points at each run of the sender's canvas and the reader copies `min(N', points)` at \
                     each run of its own, in the order of the whole patch: measured against libpd, a plain reader holds the \
                     first 64 points of the region's last window for N / 64 ticks; a region reading a 64-sample sender's \
                     table is built only for a sender outside every canvas with a `block~` / `switch~`, and a reader below one \
                     tick not at all)",
                    name,
                    s.index,
                    sender_block.map_or_else(|b| format!("an unplaced `{}`", b.name), |n| n.to_string()),
                    block
                ),
            ));
        }
        if s.args.len() != 1 {
            return Err(refuse(
                src,
                &format!(
                    "`tabsend~` (node {}) names more than one table (a multichannel `tabsend~` is not lowered)",
                    s.index
                ),
            ));
        }
    }
    // The message-driven `tabwrite~` boxes that name the table: the one writer lowered below, beside the receiver (a
    // `tabwrite~` that nothing starts writes nothing and stays a writer `writer_of_skip` refuses).
    let tabwrites: Vec<usize> = patch
        .nodes
        .iter()
        .filter(|n| {
            pdlang_control::control::q_tabw_target(patch, n)
                && n.args
                    .iter()
                    .any(|a| matches!(a, Arg::Sym(s) if *s == name))
        })
        .map(|n| n.index.untyped())
        .collect();
    if let Some((n, why)) = pd_writer_of_skip(
        patch,
        &name,
        &sender
            .into_iter()
            .chain(tabwrites.iter().copied())
            .collect::<Vec<_>>(),
    ) {
        let also = match sender {
            Some(s) => format!(
                ", besides `tabsend~` (node {}): two writers of one table are not lowered",
                s
            ),
            None => String::new(),
        };
        return Err(refuse(
            src,
            &format!(
                "table `{}` is written at run time: {} (node {}){}",
                name, why, n, also
            ),
        ));
    }
    if let (Some(s), Some(w)) = (sender, tabwrites.first()) {
        return Err(refuse(
            src,
            &format!(
                "table `{}` is written by `tabsend~` (node {}) and by `tabwrite~` (node {}): two writers of one table are \
                 not lowered",
                name, s, w
            ),
        ));
    }
    // `table_of` reads the patch's `#X array` / `table` as Pd sizes and fills it, and finds the one `tabwrite~` writer
    // (refusing a second one, and a writer Pd runs before this receiver: `tabw_writer` checks the DSP order).
    let (data, writer) = table_of_skip(patch, src, &name, &[], sender.as_slice())?;
    if let Some((w, disc)) = writer {
        if disc != 0.0 {
            return Err(refuse(
                src,
                &format!(
                    "table `{}` is written by `tabwrite~` (node {}) after a `set` re-targets it (the table a `set` names \
                     is not copied by a `tabreceive~`)",
                    name, w
                ),
            ));
        }
        // The writer's staged stores are committed at the end of each tick, after the tick's region runs (a reblocked
        // canvas runs between the first segment and the last, `lower/unit.rs`), so a copy of the first `block` points
        // at a run of the region's canvas is the table as it stood at the tick's start, as in a canvas of 64. A writer
        // Pd runs before every reader ([`tabw_early`]) commits at the end of its own segment instead (segment 0 unless
        // its input reads a block unit), before the run of a region of that level or deeper and the last segment: the
        // copy then holds the tick's writes (`bgm_units` refuses a region that runs earlier).
        if data.len() < block {
            return Err(refuse(
                src,
                &format!(
                    "table `{}` of {} points is written by `tabwrite~` (node {}) and copied by a `tabreceive~`: a table \
                     shorter than the block (Pd zero-pads the copy) is not lowered over a written table",
                    name,
                    data.len(),
                    w
                ),
            ));
        }
    }
    Ok(Some((data, sender, writer)))
}

/// Whether the `tabreceive~` `recv` reads the input of the `tabsend~` `sender` at its own sample: when the sender runs
/// before it in Pd's DSP chain ([`tabsend_pd_first`]: a tick of the receiver then holds the sender's samples of the same
/// tick), except for a receiver of a region whose sender is outside it, which its region feeds from a copy of the
/// sender's tick whatever the order (`unit/region.rs` `fed_receivers`); or the refusal of [`tabsend_pd_first`].
pub(in crate::lower) fn tabsend_runs_first(
    patch: &Patch,
    recv: &pdparse::Node,
    sender: &pdparse::Node,
) -> Result<bool, Diag> {
    if crate::lower::unit::region::fed_sender(patch, recv) == Some(sender.index.untyped()) {
        return Ok(false);
    }
    tabsend_pd_first(patch, recv, sender)
}

/// Whether the `tabsend~` `sender` runs before the `tabreceive~` `recv` of its table in Pd's DSP chain, from the sort of
/// d_ugen.c (`delay::pd_dsp_order_tab`; a canvas's chain runs at its box's place in its parent's), or the refusal when the
/// patch's order is not modelled or one of the two is not scheduled.
pub(in crate::lower) fn tabsend_pd_first(
    patch: &Patch,
    recv: &pdparse::Node,
    sender: &pdparse::Node,
) -> Result<bool, Diag> {
    let what = |why: &str| {
        refuse(
            recv,
            &format!(
                "whether the `tabsend~` (node {}) that writes its table runs before it in Pd's DSP order: {}",
                sender.index, why
            ),
        )
    };
    let Some(ord) = crate::lower::delay::pd_dsp_order_tab(patch) else {
        return Err(what("Pd's DSP order of this patch is not modelled"));
    };
    let pos = |n: usize| ord.iter().position(|x| *x == n);
    match (pos(sender.index.untyped()), pos(recv.index.untyped())) {
        (Some(s), Some(r)) => Ok(s < r),
        _ => Err(what("one of the two is not scheduled (a DSP loop)")),
    }
}

/// A pd-mode `tabsend~`'s table: `Ok(Some(points))` for the patch table it writes (as Pd loads it, which a ring seeds with
/// its first `min(points, 64)`), `Ok(None)` for a box with no argument (Pd's empty array name: it writes nothing and posts
/// no error), or the refusal naming `tabsend~` and why the shape is not lowered. Checked for every `tabsend~` of the patch,
/// reached by a `tabreceive~` or not. `mtabs` is the queue plan's run-time-written tables.
pub(in crate::lower) fn pd_tabsend(
    patch: &Patch,
    src: &pdparse::Node,
    mtabs: &[(String, u32, u32)],
) -> Result<Option<Rc<[f32]>>, Diag> {
    let name = match src.args.as_slice() {
        [] => None,
        [Arg::Sym(s)] if !s.is_empty() && !s.contains(' ') => Some(s.clone()),
        [_] => {
            return Err(refuse(
                src,
                "its argument is not a table name (Pd: \"expected symbolic array name, got number instead\", and it \
                 writes nothing)",
            ))
        }
        _ => {
            return Err(refuse(
                src,
                "it names more than one table (a multichannel `tabsend~` is not lowered)",
            ))
        }
    };
    let ctl = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map(pdlang_control::control::tabw_ctl_src)
            .unwrap_or(true)
    };
    for e in patch.edges.iter().filter(|e| e.dst_node == src.index) {
        let why = if e.dst_inlet > InletIdx::new(0) {
            format!(
                "a connection from node {} reaches its inlet {}, out of its range (Pd's tabsend~ has one inlet)",
                e.src_node, e.dst_inlet
            )
        } else if !ctl(e.src_node.untyped()) && !pdlang_control::control::pd_ctl_edge(patch, e) {
            continue;
        } else {
            format!(
                "a message from node {} reaches its inlet (a `set` re-targets it at run time, and a float is the \
                 scalar it writes when no signal is connected; neither is lowered)",
                e.src_node
            )
        };
        return Err(refuse(src, &why));
    }
    if let Some(e) = patch.edges.iter().find(|e| e.src_node == src.index) {
        return Err(refuse(
            src,
            &format!(
                "a connection from its outlet {} to node {} is out of its range (Pd's tabsend~ has no outlet)",
                e.src_outlet, e.dst_node
            ),
        ));
    }
    // Pd stores `min(N, points)` points a run of the canvas, `N` its block length: 64 outside every reblocked canvas, the
    // `block~` length inside a region, and a box that cannot be placed is named. A canvas below one tick stores 64 points
    // a tick through its window ([`tabsend_block`]).
    if let Err(b) = tabsend_block(patch, src) {
        return Err(refuse(
            src,
            &format!(
                "`{}` (node {}) may change the block length (Pd copies one block of the input per tick, which is not \
                 64 samples there)",
                b.name, b.index
            ),
        ));
    }
    let Some(name) = name else {
        return Ok(None);
    };
    // A table a control `tabread` reads: the queue plan lists its cells, which this sender stores into
    // (`tabsend_store`); the control layer (`pd_sendtab_init`) refused every other writer and reader shape.
    let cells = tabsend_in_cells(mtabs, src.index.untyped());
    if !cells && mtabs.iter().any(|(t, _, _)| *t == name) {
        return Err(refuse(
            src,
            &format!(
                "table `{}` is written at run time by a control `tabwrite` / `array set` (two writers of one table are \
                 not lowered)",
                name
            ),
        ));
    }
    // In the cells, a `const` send is one more writer at message time (the queue's `Fill`), between the sender's runs.
    let mut skip = vec![src.index.untyped()];
    if cells {
        skip.extend(
            patch
                .nodes
                .iter()
                .filter(|n| pdlang_control::control::pd_table_send_writes_cells(patch, n, &name))
                .map(|n| n.index.untyped()),
        );
    }
    if let Some((n, why)) = writer_of_skip(patch, &name, &skip, false) {
        return Err(refuse(
            src,
            &format!(
                "table `{}` has a second writer: {} (node {}); two writers of one table are not lowered",
                name, why, n
            ),
        ));
    }
    if let Some((n, class)) = non_receive_reader(patch, &name, src.index.untyped(), cells) {
        return Err(refuse(
            src,
            &format!(
                "table `{}` is also read by `{}` (node {}): Pd's `tabsend~` writes the tick's 64 points in one call, so a \
                 reader other than `tabreceive~` sees all of them from the tick's first sample, which a per-sample body \
                 cannot show (only `tabreceive~`, which copies the table at its own place in the DSP order, is lowered \
                 over a table `tabsend~` writes)",
                name, class, n
            ),
        ));
    }
    let (data, writer) = table_of_skip(patch, src, &name, &[], &skip)?;
    if writer.is_some() {
        return Err(refuse(
            src,
            &format!("table `{}` is written by a `tabwrite~` too", name),
        ));
    }
    // A sender of a canvas below one tick stores the last of its canvas's runs, through a window unit in front of its
    // input (`unit/subtab.rs`), so the points past its block keep their load-time values. Its stores into queue
    // cells, and a sender with no input (which stores zeros over a block of 64 without a window), are not built.
    if let Some(n) = crate::lower::unit::subtab::sender_sub_tick(patch, src) {
        if cells {
            return Err(refuse(
                src,
                &format!(
                    "it is in a canvas below one tick (`block~ {}`) and a control `tabread` reads table `{}` between \
                     ticks: its stores of the last run into the table's queue cells are not built",
                    n, name
                ),
            ));
        }
        let fed = patch.edges.iter().any(|e| e.dst_node == src.index);
        if fed && !crate::lower::unit::subtab::windowed(patch, src.index.untyped()) {
            return Err(refuse(
                src,
                &format!(
                    "it is in a canvas below one tick (`block~ {}`) and its input is not the window that stores the \
                     canvas's last run of the tick: not built",
                    n
                ),
            ));
        }
        if !fed && data.iter().take(64).skip(n).any(|v| *v != 0.0) {
            return Err(refuse(
                src,
                &format!(
                    "it is in a canvas below one tick (`block~ {}`) with nothing connected, and table `{}` holds load-time \
                     points past its block: Pd stores zeros in its first {} points only, which is not built",
                    n, name, n
                ),
            ));
        }
    }
    Ok(Some(data))
}

/// The first object or message box of `patch` (other than `skip`) that reads or addresses the table `name` and is not a
/// `tabreceive~` / `tabsend~` / `table`, with its class: any box that names it, a table reader that names no table (a `set`
/// may point it at this one), or a message box that holds its name. [`writer_of`] finds the writers. With `ctl_read`
/// (the table is queue cells the sender stores into, [`tabsend_in_cells`]) a control `tabread` naming it is no such
/// reader: it reads the cells at message time.
fn non_receive_reader(
    patch: &Patch,
    name: &str,
    skip: usize,
    ctl_read: bool,
) -> Option<(usize, String)> {
    const READERS: &[&str] = &[
        "tabread~",
        "tabread4~",
        "tabosc4~",
        "tabplay~",
        "tabread",
        "tabread4",
    ];
    for n in &patch.nodes {
        if n.index == NodeId::from_untyped(skip) {
            continue;
        }
        match n.kind {
            NodeKind::Object => {
                if matches!(n.name.as_str(), "tabreceive~" | "tabsend~" | "table")
                    || (ctl_read
                        && n.name == "tabread"
                        && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name))
                    || (ctl_read
                        && pdlang_control::control::pd_table_send_writes_cells(patch, n, name))
                {
                    continue;
                }
                let names_it = n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
                let unnamed = READERS.contains(&n.name.as_str())
                    && !n.args.iter().any(|a| matches!(a, Arg::Sym(_)));
                if names_it || unnamed {
                    return Some((n.index.untyped(), n.name.clone()));
                }
            }
            NodeKind::Placeholder if n.name == "msg" => {
                if n.body
                    .iter()
                    .any(|t| t.trim_end_matches(['\\', ',', ';']) == name)
                {
                    return Some((n.index.untyped(), "a message box".to_string()));
                }
            }
            NodeKind::Placeholder => {}
        }
    }
    None
}

/// Does the queue plan (`mtabs`) hold the table of `tabsend~` node `sender` as cells the sender stores into (a control
/// `tabread` reads the table: `pdlang_control::control::pd_mtab_send_key`)?
pub(in crate::lower) fn tabsend_in_cells(mtabs: &[(String, u32, u32)], sender: usize) -> bool {
    let key = pdlang_control::control::pd_mtab_send_key(sender);
    mtabs.iter().any(|(k, _, _)| *k == key)
}

/// The first point of table `t`'s queue cells when the `tabsend~` node `sender` stores into them (a control `tabread`
/// reads the table between ticks, [`tabsend_in_cells`]), `None` for every other sender and without a run-time queue.
pub(in crate::lower) fn tabsend_cells<'ctx>(
    builder: &Builder<'ctx>,
    qrt: Option<&QueueRt<'ctx>>,
    sender: usize,
    t: &TabSig,
) -> Option<PointerValue<'ctx>> {
    let q = qrt?;
    let key = pdlang_control::control::pd_mtab_send_key(sender);
    q.mtab_words.iter().find(|(k, _, _)| *k == key)?;
    mtab_buf(builder, Some(q), t)
}

/// Pd's `tabsend_perform` store of one flushed sample `v` at the block position `at` (an i32 in 0 .. `cap` - 1, `cap`
/// the block length of the sender's canvas) into the table's cells `buf` of `points` points: point `at` when `at <
/// min(points, cap)`; past that the points keep their values (the store rewrites the last stored point with itself,
/// so a sample needs no branch).
pub(in crate::lower) fn tabsend_store<'ctx>(
    builder: &Builder<'ctx>,
    buf: PointerValue<'ctx>,
    at: IntValue<'ctx>,
    v: FloatValue<'ctx>,
    points: usize,
    cap: usize,
    tag: &str,
) {
    use inkwell::IntPredicate as I;
    let lim = points.min(cap) as u64;
    if lim == 0 {
        return;
    }
    let f32t = v.get_type();
    let it = at.get_type();
    if lim >= cap as u64 {
        let p = unsafe { builder.build_in_bounds_gep(f32t, buf, &[at], &format!("{}_p", tag)) }
            .unwrap();
        builder.build_store(p, v).unwrap();
        return;
    }
    let inside = builder
        .build_int_compare(I::ULT, at, it.const_int(lim, false), &format!("{}_in", tag))
        .unwrap();
    let j = builder
        .build_select(
            inside,
            at,
            it.const_int(lim - 1, false),
            &format!("{}_j", tag),
        )
        .unwrap()
        .into_int_value();
    // SAFETY: `j` lies in 0 .. lim - 1, inside the table's points.
    let p = unsafe { builder.build_in_bounds_gep(f32t, buf, &[j], &format!("{}_p", tag)) }.unwrap();
    let old = builder
        .build_load(f32t, p, &format!("{}_old", tag))
        .unwrap()
        .into_float_value();
    let w = builder
        .build_select(inside, v, old, &format!("{}_w", tag))
        .unwrap()
        .into_float_value();
    builder.build_store(p, w).unwrap();
}

/// Pd's `tabsend_perform` store of one input sample: 0 for a value `PD_BIGORSMALL` flags (very large or very small in
/// magnitude, or not finite), the value otherwise.
pub(in crate::lower) fn tabsend_flush<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    v: FloatValue<'ctx>,
    tag: &str,
) -> FloatValue<'ctx> {
    let big = crate::lower::eval::pd_cfilt_bigorsmall(builder, i32t, v, tag);
    builder
        .build_select(big, v.get_type().const_zero(), v, &format!("{}_fl", tag))
        .unwrap()
        .into_float_value()
}

/// A pd-mode `tabreceive~` over a table a `tabsend~` writes, at the block position `tick` (an f32 holding 0..`cap`-1,
/// [`TABRECV_TICK_KEY`]; `cap` the block length of the box's canvas, 64 or a region's `N`): `v` is the point the sender
/// stored for that position (the sender's flushed input of this sample, or the one it stored a block ago), and zero from
/// the table's `min(points, cap)` on, where Pd's `tabreceive_perform` writes zeros.
pub(in crate::lower) fn tabrecv_fed<'ctx>(
    builder: &Builder<'ctx>,
    t: &TabSig,
    tick: FloatValue<'ctx>,
    v: FloatValue<'ctx>,
    cap: usize,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let lim = t.data.len().min(cap) as u64;
    if lim >= cap as u64 {
        return v;
    }
    let i32t = builder.get_insert_block().unwrap().get_context().i32_type();
    let idx = builder
        .build_float_to_signed_int(tick, i32t, "trf_idx")
        .unwrap();
    let inside = builder
        .build_int_compare(I::SLT, idx, i32t.const_int(lim, false), "trf_in")
        .unwrap();
    builder
        .build_select(inside, v, v.get_type().const_zero(), "trf_out")
        .unwrap()
        .into_float_value()
}

/// A pd-mode `tabreceive~`'s output at the block position `tick` (an f32 holding 0..`cap`-1, [`TABRECV_TICK_KEY`]): Pd's
/// `tabreceive_perform` copies the table's first `min(points, cap)` points each block and writes zeros after them, `cap`
/// the block length of the box's canvas (64, or `N` in a reblocked canvas). `buf` is the first point of a table a
/// control object writes at run time ([`mtab_buf`]: its queue cells, as they stand during the tick), `None` for a
/// read-only table (its constant global).
pub(in crate::lower) fn tabrecv_sample<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    t: &TabSig,
    tick: FloatValue<'ctx>,
    cap: usize,
    buf: Option<PointerValue<'ctx>>,
) -> FloatValue<'ctx> {
    use inkwell::IntPredicate as I;
    let llctx = module.get_context();
    let f32t = llctx.f32_type();
    let i32t = llctx.i32_type();
    let idx = builder
        .build_float_to_signed_int(tick, i32t, "trc_idx")
        .unwrap();
    let g = buf.unwrap_or_else(|| table_global(module, f32t, t));
    let lim = t.data.len().min(cap) as u64;
    if lim >= cap as u64 {
        return load_at(builder, f32t, g, idx, "trc_v");
    }
    let inside = builder
        .build_int_compare(I::SLT, idx, i32t.const_int(lim, false), "trc_in")
        .unwrap();
    let safe = builder
        .build_select(inside, idx, i32t.const_zero(), "trc_safe")
        .unwrap()
        .into_int_value();
    let v = load_at(builder, f32t, g, safe, "trc_v");
    builder
        .build_select(inside, v, f32t.const_zero(), "trc_out")
        .unwrap()
        .into_float_value()
}

#[cfg(test)]
#[path = "arrsizesig_tests.rs"]
mod arrsizesig_tests;

#[cfg(test)]
#[path = "tabreceive_tests.rs"]
mod tabreceive_tests;

#[cfg(test)]
#[path = "tabsend_tests.rs"]
mod tabsend_tests;

#[cfg(test)]
#[path = "tabrecv_written_tests.rs"]
mod tabrecv_written_tests;

#[cfg(test)]
#[path = "tabrecv_ctl_tests.rs"]
mod tabrecv_ctl_tests;

#[cfg(test)]
#[path = "tabsendread_tests.rs"]
mod tabsendread_tests;

#[cfg(test)]
#[path = "setreach_tests.rs"]
mod setreach_tests;

#[cfg(test)]
#[path = "tr4clamp_tests.rs"]
mod tr4clamp_tests;
