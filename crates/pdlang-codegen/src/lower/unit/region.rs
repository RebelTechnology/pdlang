//! A reblocked canvas, `block~ N [overlap]` in a sub-patch, as a block unit (docs/DESIGN-block-unit.md 2.4; Pd's rule is
//! `src/d_ugen.c` 1113-1162 and `src/g_io.c` 198-309, 457-666 at f009fd8d).
//!
//! The canvas runs its objects over `N` samples every `hop / 64` ticks (`hop = N / overlap`). Each signal `inlet~` is a
//! ring of the last `N` samples the parent fed, 64 a tick; each signal `outlet~` an overlap-add ring that the parent
//! reads 64 samples a tick (zeroing them), so the output is delayed by `N - 64` samples and, for an overlap above 1,
//! the windows add. The unit's body does exactly that at the tick boundary:
//!
//! 1. the tick's 64 input samples are stored at slot `t` of each inlet ring (`t` counts ticks modulo `N / 64`);
//! 2. every `hop / 64` ticks (`t` a multiple of it: Pd's phase counts from the start of DSP) the inner graph runs as its
//!    own per-sample loop over `N` samples: sample `s` of the window is the ring's sample `(t + 1) * 64 + s` (the oldest
//!    first, zeros before the start), and each outlet's value is added to its ring at `t * 64 + s` (modulo `N`);
//! 3. 64 samples are read from each outlet ring at `t * 64` into the unit's output vector and zeroed.
//!
//! The inner graph is the self-contained subset of [`region_signal_ok`] and the units of [`region_unit_ok`]; its
//! objects' state (an `osc~`'s phase) lives in the ctx like any other and advances `N` samples a run. A canvas without
//! a transform is that one per-sample loop. A transform (`fft~`, `ifft~`, `rfft~`, `rifft~`: Pd's kernel runs over the
//! canvas's block, `src/d_fft.c:102-141`) is a unit of the inner graph, which is cut as the patch's own is
//! (`unit.rs`): a segment is a per-sample loop over the `N` samples, a unit runs its `N`-point kernel on `N`-word
//! vectors in the ctx between two segments, and the last segment adds the outlets into the rings.
//!
//! A `bang~` of the canvas emits no sample: its clock kernel is called in the patch's last segment like a root
//! `bang~`'s, and queues its bang only at the end of a tick in which the region ran ([`ran_this_tick`]).
//!
//! A plain sub-patch below the canvas (no `block~` / `switch~` of its own) runs as one box of its parent's DSP chain, so
//! its objects are the region's: a `tabsend~` there and a `tabreceive~` of its table in the region are ordered by Pd's
//! sort of the whole patch. A receiver that runs before its sender reads a ring of `N` words ([`tab_rings`]): in a
//! canvas with a transform, every segment of the cut reads the ring at the sample and the last stores the sender's input
//! there, after every read of the run. A `send~` / `receive~` pair of one region is the same: Pd's `send~` stores one
//! block of the canvas and its `receive~` copies it ([`region_receive`]).
//!
//! A region inside a canvas below one tick (a nested region, [`Shape::owner`], `nest.rs`) is the same unit at its
//! place in its owner's tick: its rings and slot are a root region's, but each tick's input is stored in two parts
//! around the run (step 1 split at the owner's first run of the tick), as Pd's `inlet~` stores each run of the owner.
//! One with an overlap whose hop is below one tick runs several times a tick: the tick is stored, run and read in
//! groups of one hop each ([`emit`]). One a `switch~` made ([`Body::phased`]) is stepped one run of its owner at a
//! time, by Pd's phase, which an on at any tick may set to any value ([`emit_phased`]).

use super::super::eval::sigmeth_md;
use super::super::eval::tabsig::{self, TABRECV_TICK_KEY};
use super::super::memo::*;
use super::super::queue_init::qwc;
use super::super::switch::{
    args_ok, region_switch_flag, BASE_SIGNAL_OK, BLOCK_REBLOCK_REFUSAL,
    SWITCH_SUB_TICK_TABSEND_REFUSAL, SWITCH_TWO_REFUSAL,
};
use super::super::{
    emit_pd_line_step, entry_alloca, eval_node, pd_osc_1word_node, pd_osc_word, q_bp_coefs,
    Builder, Context, FilterInstance, FilterKind, IntPredicate, IntValue, OscInstance, Patch,
    PointerValue, Signal,
};
use super::fft::{elem, for_range, load_f, store_f};
use super::nest;
use super::{TickEnv, UnitBody, UnitCall, UnitClass, UnitPlan, TICK};
use inkwell::types::{FloatType, IntType};
use inkwell::values::FloatValue;
use inkwell::FloatPredicate;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::{self, Arg, NodeKind};

/// The signal classes an inner graph may hold, with the canvas's own `inlet~` / `outlet~`.
/// These are the generators and arithmetic ([`BASE_SIGNAL_OK`]), the per-sample classes without state that
/// `eval_node` lowers (`sqrt~`, `q8_sqrt~`, `rsqrt~`, `q8_rsqrt~`, `clip~`, `expr~`), `tabreceive~`, which reads the
/// sample's index in the window ([`TABRECV_TICK_KEY`]), and `tabsend~`, which stores the window's samples where a
/// `tabreceive~` of the same region reads them ([`tab_rings`]); the resolver checks the shapes of both
/// (`tabsig::pd_tabrecv`, `pd_tabsend`). `tabread4~` reads its table per sample as at the root (its onset float a
/// value cell, a `set` its table-select cell), and `line~` steps its ramp once a run of the canvas
/// ([`Body::lines`]). `send~` / `receive~` (and `s~` / `r~`) pair inside the region only ([`region_receive`]: a
/// receiver reads its sender's window of the same run or of the previous one); [`check`] refuses a pair across the
/// region's edge. `cos~` is Pd's per-sample table lookup with no state and no use of the rate or the block length
/// (`src/d_osc.c` 159-170, `src/d_osc.h` 22-47), so it runs in a canvas of any overlap; `abs~` is a per-sample
/// `fabs` with neither (`abs_tilde_perform`, `src/d_math.c` 802-836). The per-sample filters of [`REGION_FILTERS`] run
/// their Pd loop over the canvas's `N` samples with their state carried across runs ([`Body::filt_slots`]).
pub(in crate::lower) fn region_signal_ok(name: &str) -> bool {
    BASE_SIGNAL_OK.contains(&name)
        || REGION_FILTERS.contains(&name)
        || matches!(
            name,
            "cos~"
                | "abs~"
                | "sqrt~"
                | "q8_sqrt~"
                | "rsqrt~"
                | "q8_rsqrt~"
                | "clip~"
                | "tabreceive~"
                | "tabsend~"
                | "expr~"
                | "tabread4~"
                | "line~"
                | "send~"
                | "s~"
                | "receive~"
                | "r~"
        )
}

/// The per-sample filters a region holds. Pd's perform routine of each is one loop over the canvas's block length `n`
/// with its state in the object (`src/d_filter.c`: `sighip_perform` 52-81, `siglop_perf_scalar` / `_vector` 170-222,
/// `sigbp_perform` 325-351, `sigbiquad_perform` 410-435, `sigsamphold_perform` 523-543, `sigrpole_perform` 599-618,
/// `sigrzero_perform` 672-690, `sigrzero_rev_perform` 744-762, `sigcpole_perform` 824-854, `sigczero_perform` 917-944,
/// `sigczero_rev_perform` 1007-1036, `slop_tilde_perform` 1106-1155; `sigvcf_perform`, `src/d_osc.h` 131-192): nothing
/// reads `n` but the loop count, so in a region each runs as at the root, over `N` samples a run. The ones with a
/// `PD_BIGORSMALL` flush of their state at the block's end (all but `biquad~`, which flushes per sample, `samphold~`,
/// `rzero~`, `rzero_rev~`, `czero~` and `czero_rev~`, which have none) flush after the run's `N`th sample
/// ([`Body::filt_slots`]). `lop~`, `hip~`, `bp~`, `vcf~` and `slop~` also take a coefficient from the canvas's sample
/// rate `sp[0]->s_sr` at DSP time (`siglop_dsp` 224-230, `sighip_dsp` 113-120, `sigbp_dsp` 353-360, `slop_tilde_dsp`
/// 1157-1163 in `src/d_filter.c`; `sigvcf_dsp`, `src/d_osc.c` 330-336): in a canvas with an overlap `O` and an
/// up-sampling `U` that is `O U` times the patch's rate, which their coefficients take ([`rate_factor`], `build.rs`
/// `bgm_filt_pd`).
pub(in crate::lower) const REGION_FILTERS: &[&str] = &[
    "lop~",
    "hip~",
    "bp~",
    "vcf~",
    "slop~",
    "rpole~",
    "rzero~",
    "rzero_rev~",
    "cpole~",
    "czero~",
    "czero_rev~",
    "biquad~",
    "samphold~",
];

/// A `send~` / `s~` (`true`) or `receive~` / `r~` (`false`) box and the name it binds (empty for none, as Pd's
/// `A_DEFSYM`); `None` for every other box, and for a name that is not one symbol.
fn sendrecv_of(n: &pdparse::Node) -> Option<(bool, &str)> {
    let send = match n.name.as_str() {
        "send~" | "s~" => true,
        "receive~" | "r~" => false,
        _ => return None,
    };
    match n.args.first() {
        None => Some((send, "")),
        Some(Arg::Sym(s)) => Some((send, s.as_str())),
        Some(Arg::Num(_)) => None,
    }
}

/// The `send~` / `receive~` boxes of the patch that bind `name`, senders (`true`) or receivers.
fn sendrecv_named<'a>(
    p: &'a Patch,
    name: &'a str,
    send: bool,
) -> impl Iterator<Item = &'a pdparse::Node> + 'a {
    p.nodes.iter().filter(move |m| {
        m.kind == NodeKind::Object && sendrecv_of(m).is_some_and(|(s, nm)| s == send && nm == name)
    })
}

/// A `receive~` `r` of a region (in its canvas or a plain sub-patch below it) and the one `send~` of its name, in the same
/// region ([`check`] refuses every other shape): `Ok(Some((sender, sender_first)))`, `sender_first` when Pd's DSP sort
/// runs the `send~` before the `receive~` (the receiver then copies the sender's samples of the same run of the canvas,
/// otherwise those of the previous run: Pd's `sigsend_perform` / `sigreceive_perform` copy one block of the canvas,
/// `src/d_global.c` 41-53, 131-149). `Ok(None)` for a receiver outside every region or with no sender of its name (the
/// root's plan reads it), the refusal when the order is not modelled.
pub(in crate::lower) fn region_receive(
    patch: &Patch,
    r: &pdparse::Node,
) -> Result<Option<(NodeId, bool)>, Diag> {
    let Some((false, name)) = sendrecv_of(r) else {
        return Ok(None);
    };
    let Some(c) = tabsig::region_canvas(patch, r.index) else {
        return Ok(None);
    };
    let mut senders = sendrecv_named(patch, name, true);
    let (Some(s), None) = (senders.next(), senders.next()) else {
        return Ok(None);
    };
    if tabsig::region_canvas(patch, s.index) != Some(c) {
        return Ok(None);
    }
    match crate::lower::delay::pd_writer_first(patch, s.index, r.index) {
        Ok(first) => Ok(Some((s.index, first))),
        Err(cause) => Err(err(
            r,
            &format!(
                "whether the `send~` (node {}) of its name runs before it in Pd's DSP order, which sets whether it reads \
                 the sender's samples of the same run of the reblocked canvas or of the previous one: {}",
                s.index, cause
            ),
        )),
    }
}

/// libpd / pdlang mode: the refusal, if any, of the `send~` / `receive~` boxes of the region canvas `c` (`block~ n`, the
/// box `b`). A pair of one region is built ([`region_receive`]); Pd binds a `receive~` to the `send~` of its name only
/// when both run at one block length and channel count (`sigreceive_set`, `src/d_global.c` 178-207), so a pair across
/// the region's edge is Pd's dimension mismatch, refused by name with what Pd does.
fn sendrecv_refusal(p: &Patch, b: &pdparse::Node, c: usize, n: usize) -> Result<(), Diag> {
    for m in p.nodes.iter().filter(|m| {
        m.kind == NodeKind::Object
            && matches!(m.name.as_str(), "send~" | "s~" | "receive~" | "r~")
            && strictly_within(p, canvas_of(m.index), c)
    }) {
        let Some((send, name)) = sendrecv_of(m) else {
            return Err(err_naming::<Diag>(
                b,
                &format!(
                    "`{}` (node {}) inside the reblocked canvas names no symbol (Pd: \"bad arguments\"): not built",
                    m.name, m.index
                ),
                &[m.index],
            )
            .code(Code::BadArgument));
        };
        if m.args.len() > 1 {
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) inside the reblocked canvas has more than one argument (a multichannel `send~` is not \
                     built)",
                    m.name, m.index
                ),
                &[m.index],
            ));
        }
        let senders: Vec<&pdparse::Node> = sendrecv_named(p, name, true).collect();
        if senders.len() > 1 {
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) inside the reblocked canvas: the name `{}` has {} `send~` boxes (nodes {}; Pd posts \
                     \"{}: multiply defined\" and binds one): not built",
                    m.name,
                    m.index,
                    name,
                    senders.len(),
                    senders
                        .iter()
                        .map(|s| s.index.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                    name
                ),
                &[m.index],
            ));
        }
        // The partners of `m`: the `send~` of a receiver's name, every `receive~` of a sender's.
        let partners: Vec<&pdparse::Node> = if send {
            sendrecv_named(p, name, false).collect()
        } else {
            senders
        };
        for o in partners {
            let other = tabsig::region_canvas(p, o.index);
            if other == Some(c) {
                continue;
            }
            let (rx, sx) = if send { (o, m) } else { (m, o) };
            let len = |x: &pdparse::Node| {
                tabsig::tabrecv_block(p, x).map_or_else(|_| "?".to_string(), |k| k.to_string())
            };
            let where_ = match other.and_then(|k| region_of_canvas(p, k)) {
                Some((_, sh)) if sh.n == n => format!(
                    "in another reblocked canvas of the same block length {}: Pd binds them, and the order of the two \
                     canvases' runs is not modelled",
                    n
                ),
                _ => format!(
                    "outside it: Pd binds a `receive~` only to a `send~` of its own block length, so it posts \
                     \"receive~ {}: dimensions 1x{} don't match the send~ (1x{})\" and the receiver outputs zeros",
                    name,
                    len(rx),
                    len(sx)
                ),
            };
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) inside the reblocked canvas (`block~ {}`) and `{}` (node {}) share the name `{}` {}: \
                     not built",
                    m.name, m.index, n, o.name, o.index, name, where_
                ),
                &[m.index, o.index],
            ));
        }
        if !send {
            region_receive(p, m)?;
        }
    }
    Ok(())
}

/// A `tabreceive~` of a region (in its canvas or a plain sub-patch below it) that runs before the `tabsend~` writing its
/// table in Pd's DSP order: it copies
/// what the sender stored at the previous run of the canvas, so the region keeps one ring of `N` words per such receiver
/// (the sender's input at each sample of the window, the table's load-time points before the first run). A `receive~`
/// that runs before the `send~` of its name ([`region_receive`]) reads the sender's buffer of `N` samples as it stood
/// after the previous run in the same way, from a ring of its own (zeros before the first run).
pub(in crate::lower) struct TabRing {
    /// The receiver, whose memo key ([`tabsig::tabrecv_ring_key`]) the window's loop seeds from the ring.
    pub(in crate::lower) recv: NodeId,
    /// The `tabsend~` or `send~` whose input the ring stores.
    pub(in crate::lower) sender: NodeId,
    /// The table's points as loaded: the ring's content before the first run (none for a `send~`).
    pub(in crate::lower) init: Vec<f32>,
}

/// The [`TabRing`]s of region canvas `c`, by receiver node: its receivers in the canvas and in the plain sub-patches below
/// it ([`tabsig::region_canvas`]). A receiver whose shape the resolver refuses has none.
pub(in crate::lower) fn tab_rings(patch: &Patch, c: usize) -> Vec<TabRing> {
    let mut rings = Vec::new();
    for r in patch.nodes.iter().filter(|r| {
        r.kind == NodeKind::Object
            && r.name == "tabreceive~"
            && tabsig::region_canvas(patch, r.index) == Some(c)
    }) {
        let Ok(Some((data, Some(sender), _))) = tabsig::pd_tabrecv(patch, r, &[]) else {
            continue;
        };
        let Some(s) = patch.node(sender) else {
            continue;
        };
        // A sender outside the region feeds its receivers from the unit's inputs instead ([`fed_receivers`]).
        if tabsig::region_canvas(patch, sender) != Some(c) {
            continue;
        }
        if tabsig::tabsend_runs_first(patch, r, s) == Ok(false) {
            rings.push(TabRing {
                recv: r.index,
                sender,
                init: data.to_vec(),
            });
        }
    }
    // A `receive~` that runs before its `send~` reads the sender's buffer of the previous run: zeros before the first.
    for r in patch.nodes.iter().filter(|r| {
        r.kind == NodeKind::Object
            && matches!(r.name.as_str(), "receive~" | "r~")
            && tabsig::region_canvas(patch, r.index) == Some(c)
    }) {
        if let Ok(Some((sender, false))) = region_receive(patch, r) {
            rings.push(TabRing {
                recv: r.index,
                sender,
                init: Vec::new(),
            });
        }
    }
    rings.sort_by_key(|t| t.recv);
    rings
}

/// A `tabsend~` of a region whose table a control `tabread` reads (`pdlang_control::control::pd_sendtab_sender`): Pd's
/// `tabsend_perform` stores `min(N, points)` samples of its input from point 0 at each run of the canvas, and the
/// `tabread` reads them at message time, between ticks. The table is queue cells (the queue plan's
/// `pd_mtab_send_key` entry), which the last segment of each run stores the sender's flushed input into.
pub(in crate::lower) struct TabStore {
    /// The `tabsend~`.
    pub(in crate::lower) sender: NodeId,
    /// Its table, with the points as loaded (their count sets how many the run stores).
    pub(in crate::lower) table: tabsig::TabSig,
}

/// The [`TabStore`]s of region canvas `c`: its `tabsend~` boxes and those of the plain sub-patches below it, by node.
pub(in crate::lower) fn tab_stores(patch: &Patch, c: usize) -> Vec<TabStore> {
    let senders: Vec<(NodeId, String)> = patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && n.name == "tabsend~"
                && tabsig::region_canvas(patch, n.index) == Some(c)
        })
        .filter_map(|n| match n.args.as_slice() {
            [Arg::Sym(t)]
                if pdlang_control::control::pd_sendtab_sender(patch, t)
                    == Some(n.index.untyped()) =>
            {
                Some((n.index, t.clone()))
            }
            _ => None,
        })
        .collect();
    if senders.is_empty() {
        return Vec::new();
    }
    let Ok(init) = pdlang_control::control::pd_sendtab_init(patch) else {
        return Vec::new();
    };
    senders
        .into_iter()
        .filter_map(|(sender, name)| {
            let data = init.get(&name)?;
            Some(TabStore {
                sender,
                table: tabsig::TabSig {
                    interp: false,
                    name,
                    data: data.clone().into(),
                    slot: None,
                    alts: Vec::new(),
                },
            })
        })
        .collect()
}

/// The `tabsend~` that feeds the `tabreceive~` `recv` of a region from outside every reblocked canvas: `recv`'s nearest
/// canvas with a `block~` / `switch~` (its own or an owner's, the plain sub-patches between them run as its boxes) is a
/// region, and its table's one `tabsend~` lies in a canvas whose owner chain to the root holds no `block~` / `switch~`.
/// Pd's sender then stores the table's first `min(64, points)` points each tick and the region copies `min(N, points)`
/// at each of its runs, the load-time points from 64 on ([`fed_receivers`]). `None` for every other receiver.
pub(in crate::lower) fn fed_sender(patch: &Patch, recv: &pdparse::Node) -> Option<NodeId> {
    if recv.kind != NodeKind::Object || recv.name != "tabreceive~" {
        return None;
    }
    let [Arg::Sym(name)] = recv.args.as_slice() else {
        return None;
    };
    let owner_up = |k: usize| match patch.canvases.get(&k) {
        Some((parent, _)) if *parent != k => Some(*parent),
        _ => None,
    };
    let mut k = canvas_of(recv.index);
    for _ in 0..64 {
        if k == 0 {
            return None;
        }
        if !blocks_of(patch, k).is_empty() {
            break;
        }
        k = owner_up(k)?;
    }
    match blocks_of(patch, k).as_slice() {
        [b] if is_region_block(b) => {}
        _ => return None,
    }
    let mut senders = patch.nodes.iter().filter(|s| {
        s.kind == NodeKind::Object
            && s.name == "tabsend~"
            && s.args.iter().any(|a| matches!(a, Arg::Sym(t) if t == name))
    });
    let (Some(s), None) = (senders.next(), senders.next()) else {
        return None;
    };
    let mut j = canvas_of(s.index);
    for _ in 0..64 {
        if !blocks_of(patch, j).is_empty() {
            return None;
        }
        if j == 0 {
            return Some(s.index);
        }
        j = owner_up(j)?;
    }
    None
}

/// The receivers of region canvas `c` that [`fed_sender`] feeds, each with its sender, by receiver node.
fn fed_pairs(patch: &Patch, c: usize) -> Vec<(NodeId, NodeId)> {
    let mut v: Vec<(NodeId, NodeId)> = patch
        .nodes
        .iter()
        .filter(|r| strictly_within(patch, canvas_of(r.index), c))
        .filter_map(|r| fed_sender(patch, r).map(|s| (r.index, s)))
        .filter(|(r, _)| {
            // `fed_sender` placed `r` in the nearest canvas with a `block~`; it is `c` when no canvas between holds one.
            let mut k = canvas_of(*r);
            while k != c {
                if !blocks_of(patch, k).is_empty() {
                    return false;
                }
                match patch.canvases.get(&k) {
                    Some((parent, _)) if *parent != k => k = *parent,
                    _ => return false,
                }
            }
            true
        })
        .collect();
    v.sort_unstable();
    v
}

/// A region's receiver that runs before its sender needs the previous window's samples in a ring of its region
/// ([`tab_rings`]): every segment of the region's run reads the ring, and its last stores the sender's input. `Ok` when
/// the receiver is tied to a region ([`tabsig::region_canvas`]), the refusal otherwise.
pub(in crate::lower) fn ring_refusal(patch: &Patch, recv: &pdparse::Node) -> Result<(), Diag> {
    match tabsig::region_canvas(patch, recv.index) {
        Some(_) => Ok(()),
        None => Err(err(
            recv,
            "it runs before the `tabsend~` of its table in a reblocked canvas it cannot be tied to (a canvas whose owner \
             the front end did not record): the previous window's samples are not built",
        )),
    }
}

/// The transforms an inner graph may hold, over the canvas's block length (a power of two).
pub(in crate::lower) const REGION_FFT_OK: &[&str] = &["fft~", "ifft~", "rfft~", "rifft~"];

/// The block units besides the transforms an inner graph may hold: `framp~` and `lrshift~` (`unit/lrshift.rs`) run over
/// the canvas's block length too (any multiple of 64, Pd needs no power of two there).
const REGION_UNITS: &[&str] = &["framp~", super::lrshift::LRSHIFT];

/// Is `name` a block unit that runs over the canvas's block length?
fn region_unit_ok(name: &str) -> bool {
    REGION_FFT_OK.contains(&name) || REGION_UNITS.contains(&name)
}

/// The ring state of one region in the ctx: the tick slot cell (`reg<R>_slot`), a ring of `N` words per `inlet~` and
/// per `outlet~` (an up-sampling region's `64 U`, one more for a `lin` inlet, [`Resample::Lin`]). Zeroed by
/// `pdlang_init`.
#[derive(Clone)]
pub(in crate::lower) struct RegionRt<'ctx> {
    pub(in crate::lower) slot: PointerValue<'ctx>,
    pub(in crate::lower) ins: Vec<PointerValue<'ctx>>,
    pub(in crate::lower) outs: Vec<PointerValue<'ctx>>,
    /// A canvas with a transform (the inner cut of [`Body::plan`]): the `N`-word input and output buffers of its units
    /// (`reg<R>_u<K>_in<E>` / `_out<P>`), the taps (`reg<R>_tap<T>`) and the work vectors the units share
    /// (`reg<R>_scratch`, absent when no unit needs any).
    pub(in crate::lower) unit_in: Vec<PointerValue<'ctx>>,
    pub(in crate::lower) unit_out: Vec<PointerValue<'ctx>>,
    pub(in crate::lower) taps: Vec<PointerValue<'ctx>>,
    pub(in crate::lower) scratch: Option<PointerValue<'ctx>>,
    /// The `N`-word rings of the canvas's [`TabRing`]s (`reg<R>_tabring<K>`), loaded with the tables' points.
    /// After them, the `N`-word table copies of the canvas's [`FedRecv`]s (`reg<R>_fed<K>`), loaded the same way.
    pub(in crate::lower) tab_rings: Vec<PointerValue<'ctx>>,
    /// The region's `bang~` boxes ([`Shape::bangs`]) and its ticks between two runs: the block loop calls a `bang~`'s
    /// clock kernel at the tick's last sample only in a tick in which the region ran ([`ran_this_tick`]).
    pub(in crate::lower) bangs: Vec<NodeId>,
    pub(in crate::lower) period: usize,
    /// A switched region with an overlap `O` above 1: its runs modulo `O` (`reg<R>_runs`, an i32), advanced only by a
    /// run. Its outlets add at `runs * hop`, as Pd's `voutlet_perform` advances its write head by the hop per run
    /// (`src/g_io.c:457-477`), so a run skipped while off does not move it. A nested region a `switch~` made
    /// ([`Body::phased`]) keeps another i32 here, `reg<R>_phase`: 0 while it was off in the last tick, else 1 + Pd's
    /// `x_phase`, the owner's runs modulo `N / N'` since its on ([`emit_phased`]). `None`: the outlets add at the
    /// tick's slot.
    pub(in crate::lower) runs: Option<PointerValue<'ctx>>,
}

/// Did the region whose slot cell is `rt.slot` run in this tick? Read after [`emit`] stored the next tick's slot, so
/// the run's slot `t` (due when `t mod period == 0`) is now `(t + 1) mod (N / 64)`, a multiple of the period plus 1
/// (`N / 64` is `period * overlap`; an up-sampling region's slot counts modulo the period). `None` for a region that
/// runs every tick.
pub(in crate::lower) fn ran_this_tick<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    rt: &RegionRt<'ctx>,
) -> Option<IntValue<'ctx>> {
    if rt.period <= 1 {
        return None;
    }
    let i32t = ctx.i32_type();
    let slot = builder
        .build_load(i32t, rt.slot, "reg.bslot")
        .unwrap()
        .into_int_value();
    let ph = builder
        .build_int_unsigned_rem(slot, i32t.const_int(rt.period as u64, false), "reg.bph")
        .unwrap();
    Some(
        builder
            .build_int_compare(IntPredicate::EQ, ph, i32t.const_int(1, false), "reg.ran")
            .unwrap(),
    )
}

/// What a lowered region is: its `block~` box, the canvas and the block shape.
#[derive(Clone, Debug)]
pub(in crate::lower) struct Shape {
    /// Pd's block length `N` in samples (a multiple of 64, or a power of two below 64 when the canvas down-samples).
    pub(in crate::lower) n: usize,
    /// The ticks between two runs, `N / overlap / 64` (1 for a nested region whose hop is below one tick).
    pub(in crate::lower) period: usize,
    /// The hop `N / overlap` in samples (`64 period` for a region that does not resample).
    pub(in crate::lower) hop: usize,
    /// The block length its owner runs at: 64, or `N' < 64` for a nested region, a canvas inside a canvas below one
    /// tick (`nest::region_owner`). Pd runs a nested region at the owner's first run of a due tick, after the owner's
    /// first `N'` samples of the tick have reached its `inlet~` rings; one whose hop is below one tick at each run of
    /// the owner whose piece starts at a multiple of the hop, after that piece ([`emit`]).
    pub(in crate::lower) owner: usize,
    /// The up-sampling factor `U` ([`resampling`]): 1, or a power of two with overlap 1 and period `N / 64 U` (1
    /// where that is below 1).
    pub(in crate::lower) up: usize,
    /// The down-sampling factor `D` ([`resampling`]): 1, or a power of two up to 64 with overlap 1, `U = 1` and `N` a
    /// power of two, period `N D / 64` (1 where that is below 1).
    pub(in crate::lower) down: usize,
    /// The canvas's signal `inlet~` nodes and `outlet~` nodes, in node order: the unit's inputs and outputs. After the
    /// `inlet~`s (the first [`Shape::lets`]) come the senders of [`Shape::fed`], each once: the unit's input there is
    /// the signal into that `tabsend~`.
    pub(in crate::lower) ins: Vec<NodeId>,
    pub(in crate::lower) outs: Vec<NodeId>,
    /// The number of the canvas's `inlet~` nodes, the first of [`Shape::ins`].
    pub(in crate::lower) lets: usize,
    /// The receivers of the region that a `tabsend~` outside every reblocked canvas feeds ([`fed_sender`]), each with
    /// its sender, by receiver node.
    pub(in crate::lower) fed: Vec<(NodeId, NodeId)>,
    /// The `bang~` boxes of the canvas and of the plain sub-patches below it, in node order. Each runs once per run of
    /// the region (Pd's `bang_tilde_perform`, `src/d_misc.c:97-102`, is in the canvas's DSP chain): its clock is
    /// queued at the end of a tick in which the region ran, and at no other.
    pub(in crate::lower) bangs: Vec<NodeId>,
    /// The hidden `sig~` flag of a region a `switch~` made (`switch::region_switch_flag`): the region runs on a due
    /// tick only while it is non-zero. `None` for a `block~`'s region, which runs on every due tick.
    pub(in crate::lower) flag: Option<NodeId>,
}

pub(in crate::lower) fn canvas_of(i: NodeId) -> usize {
    i.canvas()
}

fn err<T: From<Diag>>(n: &pdparse::Node, what: &str) -> T {
    T::from(diag!("control: `{}` (node {}): {}", n.name, n.index, what).at_node(n.index, &n.name))
}

/// [`err`] of a text that names the boxes `names` besides `n`, in its order ([`Diag::naming`]): the driver's
/// every-error listing neutralises the first of them in place of a refused `block~` / `switch~`.
fn err_naming<T: From<Diag>>(n: &pdparse::Node, what: &str, names: &[NodeId]) -> T {
    T::from(names.iter().fold(err::<Diag>(n, what), |d, &m| d.naming(m)))
}

/// A `block~` whose arguments reblock its canvas into a region unit (the ones [`args_ok`] does not take, except a block
/// size below one tick, [`sub_tick_n`]: that canvas has no ring and no latency, so it is no unit).
pub(in crate::lower) fn is_region_block(n: &pdparse::Node) -> bool {
    n.kind == NodeKind::Object && n.name == "block~" && !args_ok(n) && sub_tick_n(n).is_none()
}

/// The block size `N` of a `block~ N` that runs its canvas `64 / N` times a tick: a power of two below 64, overlap 1,
/// no resampling, no offset. Pd hands such a canvas the parent's 64 samples in pieces of `N` with no delay (`inlet~`
/// and `outlet~` of a canvas whose block is a divisor of the parent's pass the values straight through, measured at 1,
/// 2, 4, 8, 16 and 32 in `docs/DESIGN-block-unit.md` "BT5b4d"), so the canvas lowers as a plain sub-patch whose
/// delay lines see the smaller block ([`sub_tick_of_canvas`]). Its `outlet~` adds into a zeroed buffer, so the parent
/// reads `+0 + x` and a -0 leaves as +0 ([`nest::reblocks_below_tick`]).
pub(in crate::lower) fn sub_tick_n(n: &pdparse::Node) -> Option<usize> {
    if n.name != "block~" {
        return None;
    }
    sub_tick_args(n)
}

/// The block size `N` of a `switch~ N` in a sub-patch whose arguments [`sub_tick_n`] takes for a `block~`: Pd runs its
/// canvas `64 / N` times a tick while it is on (`switch~` is a `block~` that starts off, `src/d_ugen.c:254-261`).
/// `switch::lower_switches` gates the canvas and makes the box a `block~` of the same arguments, so the lowering sees a
/// canvas below one tick.
pub(in crate::lower) fn sub_tick_switch_n(n: &pdparse::Node) -> Option<usize> {
    if n.name != "switch~" || canvas_of(n.index) == 0 {
        return None;
    }
    sub_tick_args(n)
}

/// The block size of a `block~` / `switch~` box's arguments that run its canvas below one tick ([`sub_tick_n`]).
fn sub_tick_args(n: &pdparse::Node) -> Option<usize> {
    if n.kind != NodeKind::Object || n.args.is_empty() || n.args.len() > 4 {
        return None;
    }
    let mut v = [0f64; 4];
    for (i, a) in n.args.iter().enumerate() {
        match a {
            Arg::Num(x) => v[i] = *x,
            Arg::Sym(_) => return None,
        }
    }
    let size = v[0];
    if size.fract() != 0.0 || !(1.0..64.0).contains(&size) || !(size as u64).is_power_of_two() {
        return None;
    }
    if !(v[1] == 0.0 || v[1] == 1.0) || !(v[2] == 0.0 || v[2] == 1.0) || v[3] != 0.0 {
        return None;
    }
    Some(size as usize)
}

/// The block size of canvas `c` when a `block~` runs it below one tick ([`sub_tick_n`]): its own, or, for a plain
/// sub-patch (no `block~` / `switch~` of its own), that of the nearest owner canvas that has one. Pd gives a canvas
/// without `block~` its parent's block length (`ugen_done_graph`, `src/d_ugen.c`), so a plain sub-patch inside a
/// canvas below one tick runs at that canvas's `N`.
pub(in crate::lower) fn sub_tick_of_canvas(patch: &Patch, c: usize) -> Option<usize> {
    let mut k = c;
    for _ in 0..64 {
        if k == 0 {
            return None;
        }
        let own = blocks_of(patch, k);
        if !own.is_empty() {
            return own.into_iter().find_map(sub_tick_n);
        }
        match patch.canvases.get(&k) {
            Some((parent, _)) if *parent != k => k = *parent,
            _ => return None,
        }
    }
    None
}

/// The `block~` / `switch~` boxes of canvas `k`.
pub(in crate::lower) fn blocks_of(patch: &Patch, k: usize) -> Vec<&pdparse::Node> {
    patch
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && matches!(n.name.as_str(), "block~" | "switch~")
                && canvas_of(n.index) == k
        })
        .collect()
}

/// The block length, ticks per run and up- and down-sampling factors ([`resampling`]) of the region `b` makes, or the
/// refusal of its arguments.
fn params(b: &pdparse::Node) -> Result<(usize, usize, usize, usize), Diag> {
    let mut v = [0f64; 4];
    for (i, a) in b.args.iter().enumerate().take(4) {
        match a {
            Arg::Num(x) => v[i] = *x,
            Arg::Sym(s) => {
                return Err(err(
                    b,
                    &format!(
                        "the symbol argument `{}` of a reblocking `block~` is not built",
                        s
                    ),
                ))
            }
        }
    }
    if b.args.len() > 4 {
        return Err(err(
            b,
            "a `block~` with more than four arguments is not built",
        ));
    }
    let calc = if v[0] < 0.0 { 0 } else { v[0] as i64 };
    let n = if calc == 0 { 64 } else { calc };
    let overlap = if v[1] < 1.0 { 1 } else { v[1] as i64 };
    // A down-sampling canvas takes any power-of-two block size, below one tick's 64 samples too: [`resampling`]'s to
    // take or refuse.
    if down_factor(v[2]) > 1 {
        let (up, down) = resampling(b, v[2], n, overlap)?;
        if v[3] != 0.0 {
            return Err(err(b, "a `block~` with an offset argument is not built"));
        }
        // Pd's `period = calcsize * downsample / (64 * overlap * upsample)`, at least 1 (`src/d_ugen.c:1138-1144`).
        return Ok((n as usize, (n as usize * down / 64).max(1), up, down));
    }
    if n < 64 || n % 64 != 0 {
        return Err(err(
            b,
            &format!(
                "`block~ {}` is not built: a reblocked canvas is lowered only at a block size that is a multiple of 64 and at \
                 least 64, or a power of two below 64 with an overlap of 1, no resampling and no offset (Pd refuses a canvas \
                 whose size is not a multiple or divisor of the parent's: \"invalid reblocking\")",
                n
            ),
        ));
    }
    if ![1, 2, 4].contains(&overlap) {
        return Err(err(
            b,
            &format!(
                "`block~ {} {}`: an overlap of {} is not built (1, 2 and 4 are; Pd takes a power of 2)",
                n, overlap, overlap
            ),
        ));
    }
    if n / overlap < 64 {
        return Err(err(
            b,
            &format!(
                "`block~ {} {}`: the hop of {} samples is below one tick (64), whose start-up is not built",
                n,
                overlap,
                n / overlap
            ),
        ));
    }
    let (up, _) = resampling(b, v[2], n, overlap)?;
    if v[3] != 0.0 {
        return Err(err(b, "a `block~` with an offset argument is not built"));
    }
    // Pd's `period = calcsize / (64 * overlap * upsample)`, set to 1 where it rounds to 0 (`src/d_ugen.c:1138-1144`).
    Ok((
        n as usize,
        (n as usize / overlap as usize / 64 / up).max(1),
        up,
        1,
    ))
}

/// The block length, ticks per run and resampling factors (1, 1) of a nested region's `block~` `b`
/// (`nest::nest_region_m`) whose hop is at least its owner's block (`nest::region_owner_hop`): a hop below one tick
/// runs at least once a tick, period 1. `None` for any other `block~`.
fn nested_params(p: &Patch, b: &pdparse::Node) -> Option<(usize, usize, usize, usize)> {
    let (h, _) = nest::region_owner_hop(p, canvas_of(b.index))?;
    let m = nest::nest_region_m(p, b)?;
    Some((m, (h / TICK as usize).max(1), 1, 1))
}

/// The down-sampling factor Pd's `block_set` makes of a third argument `f` between 0 and 1: `1.0 / f` of the binary32
/// argument widened, truncated (`src/d_ugen.c:190`, so `0.4` is 2); 1 for every other `f`.
fn down_factor(f: f64) -> usize {
    if f > 0.0 && f < 1.0 {
        (1.0 / (f as f32 as f64)) as usize
    } else {
        1
    }
}

/// The up- and down-sampling factors `(U, D)` of a `block~ N O` whose third argument is `f`: `(1, 1)` for none (0 or
/// 1, Pd's `block_set`, `src/d_ugen.c:182-191`); `U` a power of two above 1 with overlap 1, the `inlet~`s making
/// `R = 64 U` samples from the parent's 64 each tick: the canvas runs `R / N` times a tick (`N <= R`) or once every
/// `N / R` ticks (`N > R`); or `D` ([`down_factor`]) a power of two up to 64 with overlap 1 and `N` a power of two,
/// the `inlet~`s decimating the parent's 64 samples to `R = 64 / D`: the canvas runs `R / N` times a tick (`N <= R`)
/// or once every `N D / 64` ticks (`N > R`), its input then heard `N D - 64` parent samples late. The refusal of every
/// other resampling.
fn resampling(b: &pdparse::Node, f: f64, n: i64, overlap: i64) -> Result<(usize, usize), Diag> {
    if f == 0.0 || f == 1.0 {
        return Ok((1, 1));
    }
    if f < 1.0 {
        let down = down_factor(f);
        if down > 1 && !down.is_power_of_two() {
            return Err(err(
                b,
                &format!(
                    "`block~ {} {} {}`: a `block~` that resamples down by {}, a factor that is not a power of two, is not \
                     built (Pd posts \"block~: downsampling not a power of 2\" and runs the canvas unresampled)",
                    n, overlap, f, down
                ),
            ));
        }
        if (2..=64).contains(&down) && overlap == 1 && (n as u64).is_power_of_two() {
            return Ok((1, down));
        }
        return Err(err(
            b,
            &format!(
                "`block~ {} {} {}`: a `block~` that resamples down (an argument below 1) is not built",
                n, overlap, f
            ),
        ));
    }
    if f.fract() != 0.0 || !(f as u64).is_power_of_two() || f > 4096.0 {
        return Err(err(
            b,
            &format!(
                "`block~ {} {} {}`: a `block~` that resamples by a factor that is not a power of two is not built",
                n, overlap, f
            ),
        ));
    }
    let up = f as i64;
    if overlap != 1 {
        return Err(err(
            b,
            &format!(
                "`block~ {} {} {}`: a `block~` that resamples with an overlap above 1 is not built",
                n, overlap, up
            ),
        ));
    }
    // Pd's rings and period at a block size that is no power of two (`max(R, N)` words, hop `period R` with the period
    // rounded down, `src/g_io.c:258`, `:273`) are not modelled.
    if !(n as u64).is_power_of_two() {
        return Err(err(
            b,
            &format!(
                "`block~ {} {} {}`: a `block~` that resamples is built only at a block size that is a power of two",
                n, overlap, up
            ),
        ));
    }
    Ok((up as usize, 1))
}

/// Is canvas `k` the canvas `c` or a canvas below it? A canvas whose owner chain the front end did not record counts as
/// below (so a signal object of an unrecorded canvas is checked, never skipped).
fn within(p: &Patch, mut k: usize, c: usize) -> bool {
    let mut hops = 0;
    loop {
        if k == c {
            return true;
        }
        match p.canvases.get(&k) {
            Some((parent, _)) if *parent != k && hops < 64 => {
                k = *parent;
                hops += 1;
            }
            Some(_) => return false,
            None => return k != 0,
        }
    }
}

/// Is canvas `k` the canvas `c` or a canvas below it, by an owner chain the front end recorded all the way? (A canvas
/// [`within`] counts as below for want of a record is not strictly within: it is not the region's.)
pub(in crate::lower) fn strictly_within(p: &Patch, mut k: usize, c: usize) -> bool {
    let mut hops = 0;
    loop {
        if k == c {
            return true;
        }
        match p.canvases.get(&k) {
            Some((parent, _)) if *parent != k && hops < 64 => {
                k = *parent;
                hops += 1;
            }
            _ => return false,
        }
    }
}

/// Does canvas `k` have an owner chain the front end recorded all the way to the root canvas?
pub(in crate::lower) fn chain_recorded(p: &Patch, mut k: usize) -> bool {
    let mut hops = 0;
    while k != 0 {
        match p.canvases.get(&k) {
            Some((parent, _)) if *parent != k && hops < 64 => {
                k = *parent;
                hops += 1;
            }
            _ => return false,
        }
    }
    true
}

fn is_signal(n: &pdparse::Node) -> bool {
    n.name.ends_with('~') || pdparse::is_sig_let(&n.name)
}

/// The binops whose right inlet takes a float as a scalar (`src/d_arithmetic.c`).
const REGION_SCALAR_BINOPS: &[&str] = &["*~", "+~", "-~", "/~", "max~", "min~"];

/// Is inlet `inlet` of the signal object `d` one whose float the region's run reads from a value cell: a binop's
/// scalar right inlet (the message-driven `sig~` of `insert_binop_vars`) or `clip~`'s bounds (`expand_clip_controls`
/// gives each such bound inlet the same kind of `sig~`, read by Pd's `CLIP_DO`). Only the shapes those passes rewrite count: every
/// edge into the inlet a message, the left inlet fed by signals only, numeric creation arguments.
fn scalar_cell_inlet(p: &Patch, d: &pdparse::Node, inlet: InletIdx) -> bool {
    let into = |k: usize| {
        p.edges
            .iter()
            .filter(move |e| e.dst_node == d.index && e.dst_inlet == InletIdx::new(k))
    };
    let signal_src = |e: &pdparse::Edge| p.node(e.src_node).is_some_and(is_signal);
    let signal_left = into(0).next().is_some() && into(0).all(signal_src);
    let numeric =
        |max: usize| d.args.len() <= max && d.args.iter().all(|a| matches!(a, Arg::Num(_)));
    if REGION_SCALAR_BINOPS.contains(&d.name.as_str()) {
        inlet == InletIdx::new(1) && numeric(1) && signal_left && !into(1).any(signal_src)
    } else if d.name == "tabread4~" {
        // The onset (Pd's second signal inlet's scalar): a message-driven `sig~` in front of it
        // (`tabsig::tabread4_onset_inlets`) when no signal reaches the inlet.
        inlet == InletIdx::new(1) && !into(1).any(signal_src)
    } else if d.name == "clip~" {
        matches!(inlet.index(), 1 | 2)
            && numeric(2)
            && signal_left
            && !into(1).chain(into(2)).any(signal_src)
            && !p
                .edges
                .iter()
                .any(|e| e.dst_node == d.index && e.dst_inlet > InletIdx::new(2))
    } else {
        false
    }
}

/// Does a signal reach inlet `inlet` of `d`?
fn signal_into(p: &Patch, d: &pdparse::Node, inlet: InletIdx) -> bool {
    p.edges.iter().any(|e| {
        e.dst_node == d.index && e.dst_inlet == inlet && p.node(e.src_node).is_some_and(is_signal)
    })
}

/// Is inlet `inlet` of the filter `d` one whose float sets a coefficient the region's run reads from the queue's cells:
/// `lop~` / `hip~`'s cutoff (inlet 1), `bp~`'s centre and q (inlets 1, 2), `vcf~`'s q (inlet 2), `rpole~` /
/// `rzero~` / `rzero_rev~`'s coefficient (inlet 1) and `slop~`'s cutoff and limits (inlets 1-5), with no signal into
/// the inlet. Pd reads `lop~`'s scalar once a run (`siglop_perf_scalar`, `src/d_filter.c` 169-193) and computes
/// `hip~` / `bp~`'s coefficients when the float arrives (`sighip_ft1` 41-50, `sigbp_ft1` / `sigbp_ft2` 310-320) from
/// the canvas's rate; `vcf~` stores its q when the float arrives (`sigvcf_ft1`, `src/d_osc.c` 323-328) and its kernel
/// computes the coefficients from it each block; `rpole~` / `rzero~` / `rzero_rev~`'s coefficient inlet and `slop~`'s
/// five right inlets are signal inlets whose float is their scalar (`sigrpole_new`, `src/d_filter.c` 591-593;
/// `sigrzero_new`, `sigrzero_rev_new` 736-737 the same; `slop_tilde_new` 1063-1074), which Pd's DSP chain copies into
/// the inlet's signal while no signal is connected: the message-driven `sig~` the pd-mode desugar puts in front of it
/// (`pd_filter_scalar_inlets`, `resolve.rs` `pd_slop_inlets`). So a float sent in any tick takes effect at the canvas's
/// next run.
fn filter_coef_inlet(p: &Patch, d: &pdparse::Node, inlet: InletIdx) -> bool {
    let ok = match d.name.as_str() {
        "lop~" | "hip~" | "rpole~" | "rzero~" | "rzero_rev~" => inlet == InletIdx::new(1),
        "bp~" => matches!(inlet.index(), 1 | 2),
        "vcf~" => inlet == InletIdx::new(2),
        "slop~" => (1..6).contains(&inlet.index()),
        _ => false,
    };
    ok && !signal_into(p, d, inlet)
}

/// Is inlet `inlet` of the filter `d` its main signal inlet with no signal into it, whose float Pd keeps as the
/// inlet's scalar (`CLASS_MAINSIGNALIN`) and copies into the inlet's signal each run: `lop~`, `slop~`, `rpole~`,
/// `rzero~` and `rzero_rev~`, each of which the pd-mode desugar gives a message-driven `sig~` in front of that inlet
/// (`expand_lop_controls`, `pd_slop_inlets`, `pd_filter_scalar_inlets`), a value cell the region's run reads.
fn filter_main_scalar(p: &Patch, d: &pdparse::Node, inlet: InletIdx) -> bool {
    inlet == InletIdx::new(0)
        && matches!(
            d.name.as_str(),
            "lop~" | "slop~" | "rpole~" | "rzero~" | "rzero_rev~"
        )
        && !signal_into(p, d, InletIdx::new(0))
}

/// Is inlet `inlet` of the filter `d` a signal inlet a signal reaches, where Pd ignores a float (it sets the inlet's
/// scalar, which Pd reads only while no signal is connected; no console line): the main inlet of `lop~`, `hip~`,
/// `bp~`, `vcf~`, `slop~`, `rpole~`, `rzero~` and `rzero_rev~`, `lop~`'s cutoff, `slop~`'s right inlets and the raw
/// filters' coefficient. The pd-mode desugar drops such a float's edge (`drop_plain_inlet_messages_named`,
/// `resolve.rs` `pd_lop_inlets`, `pd_slop_inlets`), so nothing of it reaches the region's run.
fn filter_ignored_inlet(p: &Patch, d: &pdparse::Node, inlet: InletIdx) -> bool {
    let sig_inlet = match d.name.as_str() {
        "hip~" | "bp~" | "vcf~" => inlet == InletIdx::new(0),
        "lop~" | "rpole~" | "rzero~" | "rzero_rev~" => inlet <= InletIdx::new(1),
        "slop~" => inlet < InletIdx::new(6),
        _ => false,
    };
    sig_inlet && signal_into(p, d, inlet)
}

/// Is the control box `s` a message box `[clear(`, with or without arguments (Pd's `pd_typedmess` drops the atoms past
/// those a method declares, and `clear` declares none): into `lop~` / `hip~` / `bp~` / `vcf~`'s left inlet it is
/// their `clear` method (`siglop_clear` / `sighip_clear` / `sigbp_clear`, `src/d_filter.c` 165, 122, 320: the state
/// `c_x` / `c_x1` and `c_x2` becomes 0 between DSP runs; `sigvcf_clear`, `src/d_osc.c` 345: `c_re` and `c_im`), which
/// the pd-mode desugar lowers to a count carrier the kernel compares at each sample (`eval.rs` `sigmeth_clear`,
/// `sigmeth_clear_words`); the region's run seeds that carrier ([`seed_ctl`]), so the state is cleared at the
/// canvas's next run, as in Pd. The body is one message: a `,` or `;` in it sends more than `clear`.
fn sends_only_clear(s: &pdparse::Node) -> bool {
    s.name == "msg"
        && s.body.first().is_some_and(|t| t == "clear")
        && !s.body.iter().any(|t| is_msg_separator(t))
}

/// Is `t` a message box's `,` or `;` (as the parser keeps them: escaped or bare)?
fn is_msg_separator(t: &str) -> bool {
    matches!(t, "," | ";" | "\\," | "\\;")
}

/// The control sources (box, outlet) of the control receive `r` (`r` / `receive NAME`, one symbol name): each box
/// wired into a `s` / `send` box of that name, `[s]`'s left inlet. `None` when something else may send to the name: a
/// message box with a `;` part, a bare `[s]` (its name set by a message), or another box naming it (a GUI's send name,
/// `value`, ...). A receive no box sends to is fed by the host alone.
fn receive_sources(p: &Patch, r: &pdparse::Node) -> Option<Vec<(NodeId, OutletIdx)>> {
    if !matches!(r.name.as_str(), "r" | "receive") {
        return None;
    }
    let name = match r.args.as_slice() {
        [Arg::Sym(s)] => s.as_str(),
        _ => return None,
    };
    let mut sends = Vec::new();
    for n in &p.nodes {
        if n.name == "msg"
            && n.body
                .iter()
                .any(|t| is_msg_separator(t) && t.ends_with(';'))
        {
            return None;
        }
        let names = n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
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
        p.edges
            .iter()
            .filter(|e| sends.contains(&e.dst_node) && e.dst_inlet == InletIdx::new(0))
            .map(|e| (e.src_node, e.src_outlet))
            .collect(),
    )
}

/// Can outlet `o` of the control box `s` send something other than a float into a scalar inlet: [`sends_non_float`],
/// or a receive one of whose sources may ([`receive_sources`], followed through further receives; a receive whose
/// sources are unknown may).
fn may_send_non_float(p: &Patch, s: &pdparse::Node, o: OutletIdx) -> bool {
    fn walk(p: &Patch, s: &pdparse::Node, o: OutletIdx, seen: &mut Vec<NodeId>) -> bool {
        if sends_non_float(s, o) {
            return true;
        }
        if !matches!(s.name.as_str(), "r" | "receive") || seen.contains(&s.index) {
            return false;
        }
        seen.push(s.index);
        match receive_sources(p, s) {
            None => true,
            Some(src) => src
                .iter()
                .any(|(i, k)| p.node(*i).is_some_and(|n| walk(p, n, *k, seen))),
        }
    }
    walk(p, s, o, &mut Vec::new())
}

/// Is `n` a `vcf~` with a control edge into its q inlet 2? The pd-mode desugar then lowers no `clear` for it (the
/// run-time queue that drives that q takes no carrier past Pd's inlets), so a `[clear(` into it would be ignored.
fn vcf_q_ctl(p: &Patch, n: &pdparse::Node) -> bool {
    n.name == "vcf~"
        && p.edges.iter().any(|e| {
            e.dst_node == n.index
                && e.dst_inlet == InletIdx::new(2)
                && p.node(e.src_node).is_some_and(|s| !is_signal(s))
        })
}

/// Is the control box `s` a receive that only `clear` reaches ([`receive_sources`]: one or more sources, each a
/// [`sends_only_clear`] box)? The pd-mode desugar wires it into the filter's `clear` count carrier as it does a
/// `[clear(` wired in (`desugar.rs` `receive_only_meth`).
fn receive_only_clear(p: &Patch, s: &pdparse::Node) -> bool {
    receive_sources(p, s).is_some_and(|src| {
        !src.is_empty()
            && src
                .iter()
                .all(|(i, _)| p.node(*i).is_some_and(sends_only_clear))
    })
}

/// Is the control box `s` a receive into the left inlet of the filter `d`, a signal also into that inlet, whose
/// sources ([`receive_sources`]) are each a [`sends_only_clear`] box or a message box of one number, of both kinds?
/// Pd calls `clear` for the first and ignores the float beside the signal; the pd-mode desugar wires each `clear` box
/// into the filter's count carrier in the receive's place (`desugar.rs` `pd_mixed_clear_receives`).
fn receive_clear_and_floats(p: &Patch, s: &pdparse::Node, d: &pdparse::Node) -> bool {
    let one_float = |n: &pdparse::Node| {
        n.name == "msg"
            && matches!(n.body.as_slice(), [t] if pdlang_front::pdlex::pd_float_text(t).is_some())
    };
    signal_into(p, d, InletIdx::new(0))
        && receive_sources(p, s).is_some_and(|src| {
            let clear = src
                .iter()
                .filter(|(i, _)| p.node(*i).is_some_and(sends_only_clear))
                .count();
            let floats = src
                .iter()
                .filter(|(i, _)| p.node(*i).is_some_and(one_float))
                .count();
            clear > 0 && floats > 0 && clear + floats == src.len()
        })
}

/// Is inlet `inlet` of `d` a filter coefficient's inlet ([`filter_typed_inlet`]), and `s` a message box of one
/// message such an inlet has no method for (led by a plain symbol other than a number, a `$` argument or a built-in
/// selector, e.g. `[set 3(`)? Pd's inlet posts `inlet: expected '<type>' but got '<sel>'` (`inlet_wrong`,
/// src/m_obj.c) and changes nothing; the pd-mode desugar re-points the edge into a hidden post of that line
/// (`desugar.rs` `pd_filter_inlet_wrong`), so nothing of it reaches the region's run.
fn filter_inlet_wrong(d: &pdparse::Node, inlet: InletIdx, s: &pdparse::Node) -> bool {
    filter_typed_inlet(d, inlet) && inlet_wrong_box(d, s)
}

/// Is the control box `s` a receive into a filter coefficient's inlet ([`filter_inlet_wrong`]'s) whose sources
/// ([`receive_sources`]) are each a message box of one message such an inlet has no method for (one selector or
/// several)? Pd's `[r NAME]` hands each on unchanged, so the inlet posts as for a box wired in; the pd-mode desugar
/// re-points the receive's edge into the hidden post (`desugar.rs` `receive_inlet_wrong_selector`), or each sender's
/// edge into a post of its own selector (`spread_receive_inlet_wrong`).
fn receive_inlet_wrong(p: &Patch, d: &pdparse::Node, inlet: InletIdx, s: &pdparse::Node) -> bool {
    filter_typed_inlet(d, inlet)
        && receive_sources(p, s).is_some_and(|src| {
            !src.is_empty()
                && src
                    .iter()
                    .all(|(i, _)| p.node(*i).is_some_and(|n| inlet_wrong_box(d, n)))
        })
}

/// Is the control box `s` a receive into a filter coefficient's inlet ([`filter_inlet_wrong`]'s) whose sources
/// ([`receive_sources`]) are each a message box of one message such an inlet has no method for or a source that
/// sends only floats (not [`may_send_non_float`])? The pd-mode desugar re-points each first kind's edge into its
/// `[s NAME]` into the hidden post and the receive's other targets (`desugar.rs` `mixed_receive_inlet_wrong`,
/// `spread_receive_inlet_wrong`), so only the floats reach the inlet.
fn receive_floats_beside_wrong(
    p: &Patch,
    d: &pdparse::Node,
    inlet: InletIdx,
    s: &pdparse::Node,
) -> bool {
    filter_typed_inlet(d, inlet)
        && receive_sources(p, s).is_some_and(|src| {
            src.iter().all(|(i, k)| {
                p.node(*i)
                    .is_some_and(|n| inlet_wrong_box(d, n) || !may_send_non_float(p, n, *k))
            })
        })
}

/// Is inlet `inlet` of `d` a filter coefficient's inlet that posts for a message of another selector: a float inlet
/// (`hip~`'s cutoff 1, `bp~`'s centre 1 and q 2, `vcf~`'s q 2) or `lop~`'s signal cutoff 1 (`expected 'signal'`)?
fn filter_typed_inlet(d: &pdparse::Node, inlet: InletIdx) -> bool {
    match d.name.as_str() {
        "hip~" | "lop~" => inlet == InletIdx::new(1),
        "bp~" => matches!(inlet.index(), 1 | 2),
        "vcf~" => inlet == InletIdx::new(2),
        _ => false,
    }
}

/// Is `s` a message box of one message the coefficient inlet of the filter `d` ([`filter_typed_inlet`]) has no method
/// for: led by a plain symbol other than a number, a `$` argument or a built-in selector, and other than `signal` into
/// `lop~` (its signal inlet hands that selector to the object, `inlet_anything`, src/m_obj.c)?
fn inlet_wrong_box(d: &pdparse::Node, s: &pdparse::Node) -> bool {
    s.name == "msg"
        && !(d.name == "lop~" && s.body.first().is_some_and(|t| t == "signal"))
        && !s.body.iter().any(|t| is_msg_separator(t))
        && s.body.first().is_some_and(|t| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| (0x21..0x7f).contains(&b) && b != b'\\' && b != b'$' && b != b'"')
                && pdlang_front::pdlex::pd_float_text(t).is_none()
                && !matches!(t.as_str(), "float" | "list" | "bang" | "symbol" | "pointer")
        })
}

/// Can outlet `o` of the control box `s` send something other than a float (a bang, a symbol, a list or a selector,
/// which a scalar inlet does not take: Pd posts "no method")? A message box other than one number or `$1`, a bang
/// source, a `symbol` / `list` box, a `trigger` outlet other than `f` / `a`. A number is Pd's float atom (`inf` and
/// `+5` are symbols): every caller is libpd / pdlang mode's.
pub(in crate::lower) fn sends_non_float(s: &pdparse::Node, o: OutletIdx) -> bool {
    if s.name == "msg" {
        return !matches!(s.body.as_slice(),
            [t] if pdlang_front::pdlex::pd_float_text(t).is_some() || t == "\\$1" || t == "$1");
    }
    match s.name.as_str() {
        "loadbang" | "bng" | "bang" | "b" | "symbol" | "list" | "symbolatom" | "listbox" => true,
        "t" | "trigger" => {
            !matches!(s.args.get(o.index()), Some(Arg::Sym(t)) if matches!(t.as_str(), "f" | "float" | "a" | "anything"))
        }
        _ => false,
    }
}

/// The shape of the region the `block~` box `b` makes in `patch`, if it is one (the checks of [`check`] have passed).
pub(in crate::lower) fn shape_of(patch: &Patch, b: &pdparse::Node) -> Option<Shape> {
    if !is_region_block(b) {
        return None;
    }
    let canvas = canvas_of(b.index);
    let owner = nest::region_owner(patch, canvas);
    let (n, period, up, down) = match owner {
        Some(_) => nested_params(patch, b)?,
        None => params(b).ok()?,
    };
    let lets = |name: &str| {
        let mut v: Vec<NodeId> = patch
            .nodes
            .iter()
            .filter(|x| x.name == name && canvas_of(x.index) == canvas)
            .map(|x| x.index)
            .collect();
        v.sort_unstable();
        v
    };
    let (mut ins, outs) = (lets(pdparse::SIG_LET_IN), lets(pdparse::SIG_LET_OUT));
    if ins.is_empty() && outs.is_empty() {
        return None;
    }
    let n_lets = ins.len();
    let fed = fed_pairs(patch, canvas);
    for (_, s) in &fed {
        if !ins[n_lets..].contains(s) {
            ins.push(*s);
        }
    }
    let mut bangs: Vec<NodeId> = patch
        .nodes
        .iter()
        .filter(|x| {
            x.kind == NodeKind::Object
                && x.name == "bang~"
                && strictly_within(patch, canvas_of(x.index), canvas)
        })
        .map(|x| x.index)
        .collect();
    bangs.sort_unstable();
    let hop = match owner {
        Some(_) => n / nest::nest_region_overlap(b),
        None => period * TICK as usize,
    };
    Some(Shape {
        n,
        period,
        hop,
        owner: owner.unwrap_or(TICK as usize),
        up,
        down,
        ins,
        outs,
        lets: n_lets,
        fed,
        bangs,
        flag: region_switch_flag(b).map(NodeId::from_untyped),
    })
}

/// The region of canvas `c`: its `block~` box and shape.
pub(in crate::lower) fn region_of_canvas(patch: &Patch, c: usize) -> Option<(NodeId, Shape)> {
    if c == 0 {
        return None;
    }
    patch
        .nodes
        .iter()
        .filter(|b| canvas_of(b.index) == c)
        .find_map(|b| shape_of(patch, b).map(|s| (b.index, s)))
}

impl Shape {
    /// The canvas's overlap `O`: `N / (64 period)`, 1 for a resampling canvas (an up-sampling one's period is 1 also
    /// where `N < 64 U`, and a down-sampling one's `N` is below `64 period`).
    pub(in crate::lower) fn overlap(&self) -> usize {
        if self.up > 1 || self.down > 1 {
            1
        } else {
            self.n / self.hop
        }
    }

    /// The runs a tick of a resampling canvas, `R / N` with `R = 64 U / D` (Pd's `frequency`,
    /// `src/d_ugen.c:1140-1145`, the count `block_epilog` runs the body for, `:321-336`); 1 for every other region
    /// (a nested region whose hop is below one tick runs at several of its owner's runs instead, [`emit`]).
    pub(in crate::lower) fn runs(&self) -> usize {
        if self.up == 1 && self.down == 1 {
            return 1;
        }
        (TICK as usize * self.up / (self.n * self.down)).max(1)
    }

    /// The canvas's sample rate as a ratio of the parent's, `O U / D` (`srate = parent_srate * realoverlap * upsample
    /// / downsample`, `src/d_ugen.c:1143`): every factor is a power of two.
    pub(in crate::lower) fn rate(&self) -> Rate {
        Rate {
            num: self.overlap() * self.up,
            den: self.down,
        }
    }
}

/// A canvas's sample rate as a ratio `num / den` of the patch's ([`Shape::rate`]): `O U` and `D`, powers of two, at
/// most one of them above 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::lower) struct Rate {
    pub(in crate::lower) num: usize,
    pub(in crate::lower) den: usize,
}

impl Rate {
    /// The patch's own rate.
    pub(in crate::lower) const ONE: Rate = Rate { num: 1, den: 1 };

    /// `num / den`, exact (both are powers of two).
    pub(in crate::lower) fn factor(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    pub(in crate::lower) fn is_one(self) -> bool {
        self.num == self.den
    }
}

/// The rate of node `i`: [`Shape::rate`] of the reblocked canvas that holds it (in the canvas or a plain sub-patch
/// below it), the ratio to the parent's sample rate at which Pd runs its signal objects (the overlap, the up- and the
/// down-sampling are powers of two, `block_set`, `src/d_ugen.c` 193-207); [`Rate::ONE`] outside every region.
pub(in crate::lower) fn rate_factor(patch: &Patch, i: NodeId) -> Rate {
    tabsig::region_canvas(patch, i)
        .and_then(|c| region_of_canvas(patch, c))
        .map_or(Rate::ONE, |(_, s)| s.rate())
}

/// The unit class of the region `block~` box `node` makes.
pub(in crate::lower) fn class_of(patch: &Patch, node: &pdparse::Node) -> Option<UnitClass> {
    shape_of(patch, node).map(|s| UnitClass {
        n_in: s.ins.len(),
        n_out: s.outs.len(),
        body: UnitBody::Region,
    })
}

/// libpd / pdlang mode: the refusal, if any, of the reblocking `block~` `b`; `Ok` when it is a region this build
/// lowers. A root-canvas `block~` is refused whenever its canvas holds a signal object (the toplevel sets the tick
/// length of the whole patch).
pub(in crate::lower) fn check(p: &Patch, b: &pdparse::Node) -> Result<(), Diag> {
    if sub_tick_n(b).is_some() {
        return check_sub_tick(p, b);
    }
    let c = canvas_of(b.index);
    // A canvas that holds no signal object (control objects and `samplerate~` only) runs no signal at the other block
    // size: its `block~` is not a region and keeps the rules of `samplerate~`.
    let signal: Vec<&pdparse::Node> = p
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && (n.name.ends_with('~') || pdparse::is_sig_let(&n.name))
                && !matches!(n.name.as_str(), "block~" | "switch~" | "samplerate~")
                && within(p, canvas_of(n.index), c)
        })
        .collect();
    if signal.is_empty() {
        return Ok(());
    }
    // A `bang~` emits no sample: it is a member whose clock the block loop queues at the end of each tick the region ran
    // in ([`Shape::bangs`]). It is not in [`region_signal_ok`], whose classes are signal sources (`dead.rs`).
    let outside = signal
        .iter()
        .filter(|n| {
            c == 0
                || !(region_signal_ok(&n.name)
                    || n.name == "bang~"
                    || region_unit_ok(&n.name)
                    || n.name == pdparse::SIG_LET_IN
                    || n.name == pdparse::SIG_LET_OUT)
        })
        .min_by_key(|n| n.index);
    if let Some(s) = outside {
        // A kept `inlet~` / `outlet~` carries an internal name ("@let inlet~"): show the class the patch spells.
        let shown = s
            .name
            .strip_prefix("@let ")
            .unwrap_or(&s.name)
            .split(' ')
            .next()
            .unwrap_or(&s.name);
        return Err(err_naming::<Diag>(
            b,
            &format!("{} `{}` (node {})", BLOCK_REBLOCK_REFUSAL, shown, s.index),
            &[s.index],
        )
        .code(Code::Reblock));
    }
    if c == 0 {
        return Ok(());
    }
    // A nested region's block and hop the check of its owner's canvas holds to (`check_sub_tick`'s nest walk).
    let nested = nested_params(p, b);
    let (n, _, up, down) = match nested {
        Some(v) => v,
        None => params(b)?,
    };
    // `control::line_block` gives a block of one tick with no overlap the root's `line~`, which the root's loop steps:
    // a nested region of that block (a `switch~ 64`'s) has no kernel for its run to step.
    if let Some(l) = signal
        .iter()
        .filter(|s| {
            nested.is_some()
                && n == TICK as usize
                && nest::nest_region_overlap(b) == 1
                && s.name == "line~"
        })
        .min_by_key(|s| s.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "`line~` (node {}) inside a `switch~ 64` canvas in a canvas below one tick is not built (its ramp's \
                 steps there are not modelled)",
                l.index
            ),
            &[l.index],
        ));
    }
    // A `line~` counts its ramp in runs at the canvas's rate (`control::line_block`), which takes a block and hop of
    // at least one tick.
    if let Some(l) = signal
        .iter()
        .filter(|s| {
            nested.is_some()
                && (n < TICK as usize || n / nest::nest_region_overlap(b) < TICK as usize)
                && s.name == "line~"
        })
        .min_by_key(|s| s.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "`line~` (node {}) inside a nested `block~` canvas whose block or hop is below one tick is not built \
                 (its ramp's rate there is not modelled)",
                l.index
            ),
            &[l.index],
        ));
    }
    // A `line~` counts its ramp in runs at the canvas's rate (`control::line_block`), which takes the overlap alone.
    if let Some(l) = signal
        .iter()
        .filter(|s| (up > 1 || down > 1) && s.name == "line~")
        .min_by_key(|s| s.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "`line~` (node {}) inside a `block~` canvas that resamples is not built (its ramp's rate there is not \
                 modelled)",
                l.index
            ),
            &[l.index],
        ));
    }
    // A down-sampling canvas's block is below one tick: the classes that keep a window of the canvas's block or of the
    // parent's 64 samples (the block units, the table and signal sends and receives) are built at `N >= 64` only.
    if let Some(w) = signal
        .iter()
        .filter(|s| {
            n < TICK as usize
                && (region_unit_ok(&s.name)
                    || matches!(
                        s.name.as_str(),
                        "tabsend~" | "tabreceive~" | "send~" | "s~" | "receive~" | "r~"
                    ))
        })
        .min_by_key(|s| s.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "`{}` (node {}) inside a `block~` canvas that resamples down to a block length of {}, below one tick \
                 (64), is not built (its window there is not modelled)",
                w.name, w.index, n
            ),
            &[w.index],
        ));
    }
    sendrecv_refusal(p, b, c, n)?;
    // A transform runs over the canvas's block length: Pd posts "fft: blocksize (N) not a power of 2" and outputs zeros
    // for any other (`src/d_fft.c:110-119`, `:206-214`), which is not built.
    if let Some(f) = signal
        .iter()
        .filter(|s| REGION_FFT_OK.contains(&s.name.as_str()))
        .min_by_key(|s| s.index)
    {
        if !n.is_power_of_two() {
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) inside a `block~` canvas whose block length {} is not a power of 2 is not built (Pd posts \
                     \"fft: blocksize ({}) not a power of 2\" and outputs zeros)",
                    f.name, f.index, n, n
                ),
                &[f.index],
            ));
        }
    }
    if let Some(f) = signal
        .iter()
        .filter(|s| {
            (region_unit_ok(&s.name) || s.name == "bang~")
                && !strictly_within(p, canvas_of(s.index), c)
        })
        .min_by_key(|s| s.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "`{}` (node {}) is in a canvas whose owner the front end did not record, so it cannot be tied to this \
                 reblocked canvas's block length: not built",
                f.name, f.index
            ),
            &[f.index],
        ));
    }
    // Pd runs a canvas with an overlap `O` and an up-sampling `U` at `O U` times the parent's sample rate
    // (`src/d_ugen.c` 1143). Of the classes
    // the region holds `osc~` and `phasor~` step by the rate (`src/d_osc.c` 116, 254) and `lop~`, `hip~`, `bp~`,
    // `vcf~` and `slop~` take a coefficient from it ([`REGION_FILTERS`]): both take the canvas's rate ([`rate_factor`]: the constant
    // step and each filter's rate-derived coefficient at init, `build.rs`; a signal frequency's scale in [`emit`]).
    let same_canvas = |n: &pdparse::Node| {
        n.kind == NodeKind::Object
            && n.index != b.index
            && matches!(n.name.as_str(), "block~" | "switch~")
    };
    if p.nodes
        .iter()
        .any(|n| same_canvas(n) && canvas_of(n.index) == c)
    {
        return Err(err(b, SWITCH_TWO_REFUSAL));
    }
    if p.nodes
        .iter()
        .any(|n| same_canvas(n) && canvas_of(n.index) != c && within(p, canvas_of(n.index), c))
    {
        return Err(err(
            b,
            "a `block~` / `switch~` canvas inside this reblocked `block~` canvas (or this one inside another) is not built",
        ));
    }
    if p.nodes
        .iter()
        .any(|n| is_region_block(n) && n.index != b.index && within(p, c, canvas_of(n.index)))
    {
        return Err(err(
            b,
            "a reblocked `block~` canvas inside another reblocked `block~` canvas is not built",
        ));
    }
    for e in &p.edges {
        let (Some(s), Some(d)) = (p.node(e.src_node), p.node(e.dst_node)) else {
            continue;
        };
        // A region `switch~`'s sources, which `switch::lower_region_switch` checked, set its flag.
        if d.index == b.index && b.name == "switch~" {
            continue;
        }
        if d.index == b.index {
            let what = if s.name == "msg" && s.body.first().is_some_and(|t| t == "set") {
                "a `set` message into a reblocking `block~` (a run-time block size) is not built"
            } else {
                "a message into a reblocking `block~` is not built"
            };
            return Err(err(b, what));
        }
        // A control box inside the canvas runs when a message reaches it, as at the root (Pd's reblocking changes only
        // when the canvas's signal objects run): only a message into a signal object is checked, and kept when a value
        // cell the region's run reads carries it ([`scalar_cell_inlet`]; a filter's coefficient cells,
        // [`filter_coef_inlet`], or its main inlet's scalar, [`filter_main_scalar`]; `lop~` / `hip~` / `bp~` /
        // `vcf~`'s `clear` count carrier, [`sends_only_clear`], also through a receive, [`receive_only_clear`],
        // [`receive_clear_and_floats`]), when Pd ignores it (a float into a filter's signal inlet a signal feeds,
        // [`filter_ignored_inlet`]) or only posts (a message a filter's float inlet has no method for,
        // [`filter_inlet_wrong`], also through a receive, [`receive_inlet_wrong`], and floats a receive mixes with such
        // messages, [`receive_floats_beside_wrong`]), when it is a `line~`'s (the queue writes
        // its cells at the tick start, its run consumes them) or a constant `set NAME` into a `tabread4~` (its
        // table-select cell). A float into a `sig~` is its value cell, which the region's run reads at its tick as
        // Pd's `sig~` copies its float at each block (`dsp_add_scalarcopy`, `src/d_ctl.c` 22-34): a user's own, one a rewrite
        // inserted in front of a scalar inlet (the pd-mode `expr~` inlets', `sigexpr/inlets.rs`; listed in
        // `tabosc_scalar_sigs`), and the one the binop rewrite inserts after this check.
        let carried = match d.name.as_str() {
            "line~" => true,
            "sig~" => e.dst_inlet == InletIdx::new(0) && !sends_non_float(s, e.src_outlet),
            "tabread4~" if e.dst_inlet == InletIdx::new(0) => {
                pdlang_control::control::pd_sigset_box(p, s)
            }
            "lop~" | "hip~" | "bp~" | "vcf~"
                if e.dst_inlet == InletIdx::new(0)
                    && (sends_only_clear(s)
                        || receive_only_clear(p, s)
                        || receive_clear_and_floats(p, s, d)) =>
            {
                !vcf_q_ctl(p, d)
            }
            _ if filter_inlet_wrong(d, e.dst_inlet, s)
                || receive_inlet_wrong(p, d, e.dst_inlet, s) =>
            {
                true
            }
            _ if filter_coef_inlet(p, d, e.dst_inlet)
                || filter_main_scalar(p, d, e.dst_inlet)
                || filter_ignored_inlet(p, d, e.dst_inlet) =>
            {
                !may_send_non_float(p, s, e.src_outlet)
                    || receive_floats_beside_wrong(p, d, e.dst_inlet, s)
            }
            _ => scalar_cell_inlet(p, d, e.dst_inlet) && !sends_non_float(s, e.src_outlet),
        };
        if within(p, canvas_of(d.index), c)
            && d.index != b.index
            && !is_signal(s)
            && is_signal(d)
            && !carried
        {
            return Err(err_naming(
                b,
                &format!(
                    "a float or message into `{}` (node {}) inside the reblocked canvas is not built (its kernel runs at the \
                     canvas's block size, which the message's tick does not reach)",
                    d.name.strip_prefix("@let ").unwrap_or(&d.name),
                    d.index
                ),
                &[d.index],
            ));
        }
    }
    if !p
        .nodes
        .iter()
        .any(|n| n.name == pdparse::SIG_LET_OUT && canvas_of(n.index) == c)
    {
        return Err(err(
            b,
            "a reblocking `block~` canvas without an `outlet~` is not built (its output is nothing to deliver)",
        ));
    }
    Ok(())
}

/// The signal classes a canvas below one tick may hold, with its `inlet~` / `outlet~`: the generators and arithmetic
/// ([`BASE_SIGNAL_OK`]), `lop~`, `cos~`, `wrap~`, `samphold~`, `clip~` and the raw filters `rpole~`, `cpole~`,
/// `rzero~`, `rzero_rev~`, `czero~`, `czero_rev~`, `biquad~` (Pd's kernels are per-sample loops, their state carried in
/// the object; `lop~`'s, `rpole~`'s and `cpole~`'s `PD_BIGORSMALL` flush runs after each `N` samples, as Pd's perform,
/// `eval::PD_FILT_SUB_MD`), `line~` (its ramp counted in runs of `N` samples and stepped once a run, its place in the
/// run `now & (N - 1)`: `control::line_block`, the root loop's `QueueRt::sub_lines`), and the delay line
/// `delwrite~` / `vd~` (`delread4~`) / `delread~`, whose
/// lag depends on the block size (`lower/delay.rs`, [`sub_tick_of_canvas`]), and `env~`, whose queue kernel runs Pd's
/// perform over each run's `N` samples (`QEnv::block`, `queue_init::emit_pd_env_sub`). Every other class whose Pd code
/// reads the block length (`tabreceive~`) is refused by name; `tabsend~`, which stores the last run's
/// samples, [`check_sub_tick`] takes in a canvas that runs at every run of its owner (`unit/subtab.rs`), and a transform
/// ([`is_sub_tick_transform`]) in the `block~` canvas itself (`UnitBody::Chunked`).
pub(in crate::lower) fn sub_tick_signal_ok(name: &str) -> bool {
    BASE_SIGNAL_OK.contains(&name)
        || matches!(
            name,
            "lop~"
                | "line~"
                | "vd~"
                | "delread4~"
                | "delwrite~"
                | "delread~"
                | "cos~"
                | "wrap~"
                | "samphold~"
                | "clip~"
                | "rpole~"
                | "cpole~"
                | "rzero~"
                | "rzero_rev~"
                | "czero~"
                | "czero_rev~"
                | "biquad~"
                | "env~"
        )
}

/// Is `name` a transform a canvas below one tick builds: Pd runs it at each of the canvas's `64 / N` runs a tick over
/// that run's `N` samples, which a block unit of `64 / N` transforms of `N` points over the tick's consecutive chunks is
/// (`UnitBody::Chunked`, `lower/unit.rs`). `framp~`, a block unit over its vector's `N` samples as the transforms are,
/// is one too.
pub(in crate::lower) fn is_sub_tick_transform(name: &str) -> bool {
    matches!(name, "fft~" | "ifft~" | "rfft~" | "rifft~" | "framp~")
}

/// The refusal, if any, of the transforms among `signal`, the signal objects of the canvas below one tick `c` of block
/// `n` and of the canvases below it. A transform is built only in `c` itself, when no canvas below one tick holds `c`
/// (whose runs would not be the tick's `64 / n` back to back), and with no delay line among `signal` (the unit cuts the
/// tick, and a delay line in a cut tick below one tick is not built). With the text, the boxes it names, in its order.
fn sub_tick_transform_refusal(
    p: &Patch,
    signal: &[&pdparse::Node],
    c: usize,
    n: usize,
) -> Option<(String, Vec<NodeId>)> {
    let t = signal
        .iter()
        .filter(|s| is_sub_tick_transform(&s.name))
        .min_by_key(|s| s.index)?;
    if n < 4 && t.name == "framp~" {
        // `sigframp_dsp` (`src/d_fft.c:388-398`) adds no perform routine below 4 points, so neither outlet is written.
        return Some((
            format!(
                "a canvas below one tick (`block~ {}`) holds `framp~` (node {}), which Pd does not run below 4 points \
                 (it posts `framp: minimum 4 points` and writes neither outlet): not built",
                n, t.index
            ),
            vec![t.index],
        ));
    }
    if n < 4 {
        return Some((
            format!(
                "a canvas below one tick (`block~ {}`) holds `{}` (node {}), which Pd does not run below 4 points (it \
                 posts `fft: minimum 4 points` and outputs zeros): not built",
                n, t.name, t.index
            ),
            vec![t.index],
        ));
    }
    let owner_below = match p.canvases.get(&c) {
        Some((parent, _)) if *parent != c => sub_tick_of_canvas(p, *parent).is_some(),
        _ => false,
    };
    if canvas_of(t.index) != c || owner_below {
        return Some((
            format!(
                "`{}` (node {}) is in a sub-patch of a canvas below one tick, or in a canvas below one tick inside \
                 another (`block~ {}`): a transform is built only in the `block~ N` canvas itself, inside no other \
                 canvas below one tick",
                t.name, t.index, n
            ),
            vec![t.index],
        ));
    }
    let d = signal
        .iter()
        .filter(|s| is_delay_class(&s.name))
        .min_by_key(|s| s.index)?;
    Some((
        format!(
            "`{}` (node {}) is a delay line beside `{}` (node {}) in a canvas below one tick (`block~ {}`): the \
             transform is a block unit, which cuts the tick, and a delay line in a cut tick below one tick is not built",
            d.name, d.index, t.name, t.index, n
        ),
        vec![d.index, t.index],
    ))
}

/// Is `name` a delay-line class: its box names the table in its first argument.
fn is_delay_class(name: &str) -> bool {
    matches!(name, "delwrite~" | "delread~" | "vd~" | "delread4~")
}

fn delay_table_name(n: &pdparse::Node) -> Option<&str> {
    match n.args.first() {
        Some(Arg::Sym(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// The refusal of signal object `s`, in a sub-patch whose `block~` / `switch~` boxes `own` make neither a canvas Pd
/// runs in step with the ticks ([`nest::nest_block_n`]) nor a nested region ([`nest::nest_region_m`]) inside the canvas
/// below one tick, of block length `n`, that holds it.
fn nested_refusal(s: &pdparse::Node, own: &[&pdparse::Node], n: usize) -> String {
    let name = s.name.strip_prefix("@let ").unwrap_or(&s.name);
    match own {
        [o] if o.name == "block~" => match o.args.first() {
            Some(Arg::Num(m))
                if *m > TICK as f64
                    && o.args.len() == 1
                    && m.fract() == 0.0
                    && !(*m as u64).is_power_of_two() =>
            {
                format!(
                    "`{}` (node {}) is in a `block~ {}` canvas inside a canvas below one tick (`block~ {}`): a block that \
                     is no power of two is not built there (Pd's phase `& (period - 1)` with a period of {} runs of its \
                     owner is no period)",
                    name,
                    s.index,
                    m,
                    n,
                    *m as usize / n
                )
            }
            Some(Arg::Num(m)) if *m > n as f64 => format!(
                "`{}` (node {}) is in a `block~ {}` canvas inside a canvas below one tick (`block~ {}`): a block larger \
                 than its owner's (Pd buffers it up, with a latency) is not built",
                name, s.index, m, n
            ),
            _ => format!(
                "`{}` (node {}) is in a sub-patch of a canvas below one tick (`block~ {}`) that reblocks it again: \
                 not built",
                name, s.index, n
            ),
        },
        _ => format!(
            "`{}` (node {}) is in a sub-patch of a canvas below one tick (`block~ {}`): the sub-patch's block length is not \
             built",
            name, s.index, n
        ),
    }
}

/// Does the `switch~` box `o` of a canvas inside a canvas below one tick gate it with no latency: no block size of its
/// own, or a block `M` that divides its owner's (`M <= N`)? Pd then skips its canvas's runs while it is off and has no
/// ring to fill. `switch~ 64`, no reblock at the root, is `M > N` here, so a size is compared before [`args_ok`] is
/// asked.
fn gated_nest(p: &Patch, o: &pdparse::Node) -> bool {
    if o.name != "switch~" {
        return false;
    }
    let sized = matches!(o.args.first(), Some(Arg::Num(x)) if *x != 0.0);
    if !sized {
        return args_ok(o);
    }
    matches!(
        (sub_tick_switch_n(o), nest::region_owner(p, canvas_of(o.index))),
        (Some(m), Some(n)) if m <= n
    )
}

/// The refusal of signal object `s` in a canvas whose `block~ M O` box `o` (`nest::nest_region_m`, an overlap `O`
/// above 1) has a hop `M / O` below the block `n` of its owner, a canvas below one tick: Pd runs it `n O / M` times
/// within one run of its owner (`frequency`, `src/d_ugen.c` 1139-1145), which is not built.
fn region_hop_refusal(s: &pdparse::Node, o: &pdparse::Node, m: usize, n: usize) -> String {
    let name = s.name.strip_prefix("@let ").unwrap_or(&s.name);
    let ov = nest::nest_region_overlap(o);
    format!(
        "`{}` (node {}) is in a `block~ {} {}` canvas inside a canvas below one tick (`block~ {}`): its hop of {} \
         samples is below its owner's block, so Pd runs it {} times within one run of its owner, which is not built",
        name,
        s.index,
        m,
        ov,
        n,
        m / ov,
        n * ov / m.max(1)
    )
}

/// The refusal, if any, of signal object `s` in the nested region canvas `k` of block `m` (`nest::nest_region_m`)
/// that the check of a canvas below one tick walks through: its owner's runs must be the tick's consecutive pieces, so
/// no canvas above it runs less often than its own owner (`nest::canvas_nest`: Pd runs such a canvas's runs, and the
/// region's owner's inside it, back to back at one run of its owner). (A `block~` inside a `switch~` canvas is
/// refused by `switch::lower_switches` first.)
fn region_owner_refusal(p: &Patch, s: &pdparse::Node, k: usize, m: usize) -> Option<String> {
    let name = s.name.strip_prefix("@let ").unwrap_or(&s.name);
    let n = nest::region_owner(p, k).unwrap_or(0);
    let mut a = k;
    for _ in 0..64 {
        a = match p.canvases.get(&a) {
            Some((parent, _)) if *parent != a && *parent != 0 => *parent,
            _ => return None,
        };
        if let Some((am, an)) = nest::canvas_nest(p, a) {
            return Some(format!(
                "`{}` (node {}) is in a `{} {}` canvas whose owner (`block~ {}`) is or is inside a `block~ {}` \
                 canvas that Pd runs once every {} runs of its own owner (`block~ {}`): a region there is not built",
                name,
                s.index,
                nest::block_class(p, k),
                m,
                n,
                am,
                am / an,
                an
            ));
        }
    }
    None
}

/// libpd / pdlang mode: the refusal, if any, of the `block~ N` box `b` whose block is below one tick ([`sub_tick_n`]),
/// or of such a `switch~ N` ([`sub_tick_switch_n`]); `Ok` when its canvas lowers as a plain sub-patch. A canvas that
/// holds no signal object runs nothing at the other block size and is `Ok` too. A `switch~`'s messages set its flag
/// (`switch::lower_switches` checks their sources).
pub(in crate::lower) fn check_sub_tick(p: &Patch, b: &pdparse::Node) -> Result<(), Diag> {
    let c = canvas_of(b.index);
    let n_here = sub_tick_args(b).unwrap_or(0);
    let signal: Vec<&pdparse::Node> = p
        .nodes
        .iter()
        .filter(|n| {
            n.kind == NodeKind::Object
                && is_signal(n)
                && !matches!(n.name.as_str(), "block~" | "switch~" | "samplerate~")
                && within(p, canvas_of(n.index), c)
        })
        .collect();
    if c == 0 {
        return match signal.iter().min_by_key(|n| n.index) {
            Some(s) => Err(err_naming::<Diag>(
                b,
                &format!(
                    "{} `{}` (node {})",
                    BLOCK_REBLOCK_REFUSAL,
                    s.name.strip_prefix("@let ").unwrap_or(&s.name),
                    s.index
                ),
                &[s.index],
            )
            .code(Code::Reblock)),
            None => Ok(()),
        };
    }
    if signal.is_empty() {
        return Ok(());
    }
    // A `tabsend~` stores the last run's samples, which a window unit in front of it builds (`unit/subtab.rs`), unless
    // a canvas between it and this one runs less often than its owner ([`nest::canvas_nest`], or a nested region,
    // [`nest::canvas_region_nest`]): that canvas's run is not the tick's last.
    let nested = |k0: usize| {
        let mut k = k0;
        for _ in 0..64 {
            if nest::canvas_nest(p, k).is_some() || nest::canvas_region_nest(p, k).is_some() {
                return true;
            }
            if k == c || k == 0 {
                return false;
            }
            match p.canvases.get(&k) {
                Some((parent, _)) if *parent != k => k = *parent,
                _ => return true,
            }
        }
        true
    };
    if let Some(s) = signal
        .iter()
        .filter(|n| {
            !(sub_tick_signal_ok(&n.name)
                || is_sub_tick_transform(&n.name)
                || n.name == pdparse::SIG_LET_IN
                || n.name == pdparse::SIG_LET_OUT
                || (n.name == "tabsend~" && !nested(canvas_of(n.index))))
        })
        .min_by_key(|n| n.index)
    {
        return Err(err_naming(
            b,
            &format!(
                "a canvas below one tick (`block~ {}`) holds `{}` (node {}), whose Pd code reads the block length: not built",
                n_here,
                s.name.strip_prefix("@let ").unwrap_or(&s.name),
                s.index
            ),
            &[s.index],
        ));
    }
    if let Some((e, names)) = sub_tick_transform_refusal(p, &signal, c, n_here) {
        return Err(err_naming(b, &e, &names));
    }
    // A plain sub-patch (or abstraction) below the canvas runs at its block length `N` inside the canvas's run, so it
    // lowers inline. A sub-patch whose own `block~ M` has `M <= N` is a canvas below one tick of its own, which Pd runs
    // `N / M` times a run of this one: its objects run sample by sample in the same order, and its own check holds it
    // to the rules of such a canvas. One with `N < M <= 64` Pd runs once every `M / N` runs of its owner, with its
    // `inlet~`s `M - N` samples late (`nest.rs`); one with `M > 64` (a power of two, overlap 1) is a nested region
    // (`nest::nest_region_m`), its own check holding it to the region's rules. One with a `switch~` that does not make
    // its block larger than its owner's ([`gated_nest`]) is a gate over the runs of this canvas, which
    // `switch::lower_switches` checks and puts on its exits; a larger one is a nested region at every size. Any other
    // `block~` / `switch~` between a signal object and this canvas is refused.
    for s in signal.iter().filter(|n| canvas_of(n.index) != c) {
        let mut k = canvas_of(s.index);
        let mut hops = 0;
        while k != c && k != 0 && hops < 64 {
            let own = blocks_of(p, k);
            let gated = matches!(own.as_slice(), [o] if gated_nest(p, o));
            if gated && s.name == "tabsend~" {
                return Err(err_naming(b, SWITCH_SUB_TICK_TABSEND_REFUSAL, &[s.index]));
            }
            if !own.is_empty() && !gated {
                let (m, region) = match own.as_slice() {
                    [o] => match nest::nest_block_n(o) {
                        Some(m) => (Some(m), false),
                        None => (nest::nest_region_m(p, o), true),
                    },
                    _ => (None, false),
                };
                let Some(m) = m else {
                    return Err(err_naming(b, &nested_refusal(s, &own, n_here), &[s.index]));
                };
                if region {
                    if let Some(e) = region_owner_refusal(p, s, k, m) {
                        return Err(err_naming(b, &e, &[s.index]));
                    }
                    if let (Some(n), None) =
                        (nest::region_owner(p, k), nest::region_owner_hop(p, k))
                    {
                        let e = region_hop_refusal(s, own[0], m, n);
                        return Err(err_naming(b, &e, &[s.index]));
                    }
                }
            }
            match p.canvases.get(&k) {
                Some((parent, _)) if *parent != k => k = *parent,
                _ => break,
            }
            hops += 1;
        }
    }
    if p.nodes.iter().any(|n| {
        n.kind == NodeKind::Object
            && n.index != b.index
            && matches!(n.name.as_str(), "block~" | "switch~")
            && canvas_of(n.index) == c
    }) {
        return Err(err(b, SWITCH_TWO_REFUSAL));
    }
    if let Some((e, i)) = nest::inlet_refusal(p, &|k| k != c && within(p, k, c), &is_signal) {
        return Err(err_naming(b, &e, &[i]));
    }
    if let Some((e, d)) = nest::delay_refusal(p, &|k| within(p, k, c), &|d| {
        d.kind == NodeKind::Object && is_delay_class(&d.name)
    }) {
        return Err(err_naming(b, &e, &[d]));
    }
    // The window in front of a `tabsend~` is a block unit too, which cuts the tick as the lagged `inlet~` does.
    if let (Some(t), Some(d)) = (
        signal.iter().find(|n| n.name == "tabsend~"),
        signal
            .iter()
            .filter(|n| is_delay_class(&n.name))
            .min_by_key(|n| n.index),
    ) {
        return Err(err_naming(
            b,
            &format!(
                "`{}` (node {}) is a delay line beside `tabsend~` (node {}) in a canvas below one tick (`block~ {}`): the \
                 `tabsend~` stores its canvas's last run through a block unit, which cuts the tick, and a delay line in a \
                 cut tick below one tick is not built",
                d.name,
                d.index,
                t.index,
                n_here
            ),
            &[d.index, t.index],
        ));
    }
    // An owner canvas with a `block~` / `switch~` of its own gives this one a block length of its own to divide: built
    // only when the owner is itself below one tick (with a block at least this one's, or a smaller one, which Pd runs
    // this canvas once every `N / M` runs of, `nest.rs`).
    let mut k = c;
    let mut hops = 0;
    while k != 0 {
        match p.canvases.get(&k) {
            Some((parent, _)) if *parent != k && hops < 64 => {
                k = *parent;
                hops += 1;
            }
            _ => {
                return Err(err(
                    b,
                    "the owner canvas of this canvas below one tick is not recorded, so its block length is not known: not built",
                ))
            }
        }
        let own = blocks_of(p, k);
        if let [o] = own.as_slice() {
            // An owner below one tick runs this canvas `N / M` times a run of its own, or, with a smaller block, once
            // every `M / N` runs (`nest.rs`); its check holds the canvases above it.
            if sub_tick_n(o).is_some() {
                break;
            }
        }
        if !own.is_empty() {
            return Err(err(
                b,
                "a canvas below one tick inside a canvas with its own `block~` / `switch~` is not built",
            ));
        }
    }
    for e in &p.edges {
        if e.dst_node == b.index && b.name == "block~" {
            return Err(err(b, "a message into a `block~` is not built"));
        }
    }
    // Pd gives every box of one table name the largest vector size among them (`sigdelwrite_check`), and the table's
    // length and every reader's lag follow it: a table is lowered at this canvas's block only when no box outside the
    // canvas names it, and every `vd~` has its `delwrite~` here.
    for d in signal.iter().filter(|n| is_delay_class(&n.name)) {
        let name = delay_table_name(d);
        if let Some(o) = p.nodes.iter().find(|o| {
            o.kind == NodeKind::Object
                && is_delay_class(&o.name)
                && delay_table_name(o) == name
                && !within(p, canvas_of(o.index), c)
        }) {
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) in this canvas below one tick (`block~ {}`) and `{}` (node {}) outside it name one delay line: \
                     Pd sizes the line and its reads by the largest block among them, which is not built",
                    d.name,
                    d.index,
                    n_here,
                    o.name,
                    o.index
                ),
                &[d.index, o.index],
            ));
        }
        if matches!(d.name.as_str(), "vd~" | "delread4~" | "delread~")
            && !signal
                .iter()
                .any(|w| w.name == "delwrite~" && delay_table_name(w) == name)
        {
            return Err(err_naming(
                b,
                &format!(
                    "`{}` (node {}) in a canvas below one tick (`block~ {}`) reads a delay line no `delwrite~` of the canvas writes: \
                     not built",
                    d.name,
                    d.index,
                    n_here
                ),
                &[d.index],
            ));
        }
    }
    Ok(())
}

/// The ring cell types: one i32 slot cell and `n` words per ring.
pub(in crate::lower) fn alloc<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    st: &super::super::StateAlloc<'ctx>,
    r: usize,
    (n_in, n_out): (usize, usize),
    body: &Body,
) -> Result<RegionRt<'ctx>, Diag> {
    let n = body.n;
    let c = st.ctxp.ok_or_else(|| {
        "a reblocked canvas needs the ctx ABI: the render ABI does not carry one".to_string()
    })?;
    let f32t = ctx.f32_type();
    let slot = st.alloc(builder, ctx.i32_type().into(), &format!("reg{}_slot", r));
    builder
        .build_store(slot, ctx.i32_type().const_zero())
        .unwrap();
    let ring_of = |name: String, words: usize| {
        let p = st.alloc_words(builder, c, f32t.into(), &name, words);
        builder
            .build_memset(
                p,
                4,
                ctx.i8_type().const_zero(),
                ctx.i32_type().const_int(words as u64 * 4, false),
            )
            .unwrap();
        p
    };
    let ring = |name: String| ring_of(name, n);
    // The unit's inputs past the `inlet~`s are the senders' inputs of the fed receivers, kept in their copies instead.
    // A `lin` inlet's ring has one word more, its interpolation's state ([`Resample::Lin`]). An up-sampling canvas
    // that runs several times a tick has `inlet~` / `outlet~` rings of the tick's `R = N runs` inner samples (Pd's
    // `max(R, N)`, `src/g_io.c:258`). A down-sampling canvas's `lin` outlet keeps its state in one more word.
    let words = n * body.runs;
    let ins = (0..n_in.min(body.in_keys.len()))
        .map(|e| {
            let lin = body.up > 1 && body.methods.get(e) == Some(&Resample::Lin);
            ring_of(format!("reg{}_in{}", r, e), words + usize::from(lin))
        })
        .collect();
    let outs = (0..n_out)
        .map(|p| {
            let lin = body.down > 1 && body.out_methods.get(p) == Some(&Resample::Lin);
            ring_of(format!("reg{}_out{}", r, p), words + usize::from(lin))
        })
        .collect();
    // The inner units' buffers are written in full by their segment or kernel before anything reads them: no zeroing.
    let (mut unit_in, mut unit_out, mut taps, mut scratch) =
        (Vec::new(), Vec::new(), Vec::new(), None);
    if let Some(plan) = &body.plan {
        let buf =
            |name: String, words: usize| st.alloc_words(builder, c, f32t.into(), &name, words);
        for (k, u) in plan.units.iter().enumerate() {
            for e in 0..u.class.n_in {
                unit_in.push(buf(format!("reg{}_u{}_in{}", r, k, e), n));
            }
            for p in 0..u.class.n_out {
                unit_out.push(buf(format!("reg{}_u{}_out{}", r, k, p), n));
            }
        }
        for t in 0..plan.n_taps {
            taps.push(buf(format!("reg{}_tap{}", r, t), n));
        }
        if plan.scratch_words > 0 {
            scratch = Some(buf(format!("reg{}_scratch", r), plan.scratch_words));
        }
    }
    // A ring, and a fed receiver's copy, starts as its table's points as loaded (the zeros of `ring` beyond them).
    let mut tab_rings = Vec::new();
    let rings = body
        .tab_rings
        .iter()
        .map(|t| (format!("reg{}_tabring", r), &t.init))
        .chain(body.fed.iter().map(|f| (format!("reg{}_fed", r), &f.init)));
    for (k, (stem, init)) in rings.enumerate() {
        let is_ring = k < body.tab_rings.len();
        let p = ring(format!(
            "{}{}",
            stem,
            if is_ring { k } else { k - body.tab_rings.len() }
        ));
        for (i, v) in init.iter().take(n).enumerate() {
            if *v != 0.0 {
                let at = unsafe {
                    builder.build_in_bounds_gep(
                        f32t,
                        p,
                        &[ctx.i64_type().const_int(i as u64, false)],
                        "reg.tr",
                    )
                }
                .unwrap();
                builder
                    .build_store(at, f32t.const_float(*v as f64))
                    .unwrap();
            }
        }
        tab_rings.push(p);
    }
    let runs = (body.flag.is_some() && (body.overlap > 1 || body.phased())).then(|| {
        let stem = if body.phased() { "phase" } else { "runs" };
        let p = st.alloc(
            builder,
            ctx.i32_type().into(),
            &format!("reg{}_{}", r, stem),
        );
        builder.build_store(p, ctx.i32_type().const_zero()).unwrap();
        p
    });
    Ok(RegionRt {
        slot,
        ins,
        outs,
        unit_in,
        unit_out,
        taps,
        scratch,
        tab_rings,
        bangs: body.bangs.clone(),
        period: body.period,
        runs,
    })
}

/// One ring of a region's `tabreceive~` that runs before its `tabsend~`: the memo key the loop seeds with the ring's
/// word at the sample's index, the sender's input stored there after the sample, and the ring's load-time points.
pub(in crate::lower) struct RingBody {
    pub(in crate::lower) key: MemoKey,
    pub(in crate::lower) store: Signal,
    pub(in crate::lower) init: Vec<f32>,
}

/// A receiver of the region that a `tabsend~` outside every reblocked canvas feeds ([`fed_sender`]). Pd's sender stores
/// the table's first `min(64, points)` points at each tick and the region copies `min(N, points)` at each of its runs, so
/// the window's sample `s < 64` is the sender's flushed input at sample `s` of the tick the region runs in when Pd runs the
/// sender first, of the tick before otherwise, and the samples from 64 on are the table's load-time points. The region
/// keeps an `N`-word copy of the table (`reg<R>_fed<K>`), loaded with those points, whose first 64 words it overwrites
/// with the tick's input of the sender (the unit's input [`FedRecv::input`]) before the run or after it.
pub(in crate::lower) struct FedRecv {
    /// The memo key the window's loop seeds with the copy's word at the sample ([`tabsig::tabrecv_ring_key`]).
    pub(in crate::lower) key: MemoKey,
    /// The unit input holding the sender's input of the tick.
    pub(in crate::lower) input: usize,
    /// Pd runs the sender before the receiver: the copy takes the tick's input before the run.
    pub(in crate::lower) first: bool,
    /// The table's points as loaded: the copy's content before the first tick.
    pub(in crate::lower) init: Vec<f32>,
}

/// The [`FedRecv`]s of region `sh`, in the order of [`Shape::fed`], or the refusal when Pd's DSP order of a pair is
/// not modelled.
fn fed_receivers(patch: &Patch, sh: &Shape) -> Result<Vec<FedRecv>, Diag> {
    let mut v = Vec::new();
    for (r, s) in &sh.fed {
        let (Some(rn), Some(sn)) = (patch.node(*r), patch.node(*s)) else {
            continue;
        };
        let init = match tabsig::pd_tabrecv(patch, rn, &[])? {
            Some((data, _, _)) => data.to_vec(),
            None => Vec::new(),
        };
        let input = sh.lets
            + sh.ins[sh.lets..]
                .iter()
                .position(|x| x == s)
                .expect("a fed receiver's sender is an input of its region");
        v.push(FedRecv {
            key: tabrecv_ring_key(*r),
            input,
            first: tabsig::tabsend_pd_first(patch, rn, sn)?,
            init,
        });
    }
    Ok(v)
}

/// How an `inlet~` of an up-sampling region makes its `64 U` inner samples from the parent's 64: its creation
/// argument (`symbol2resamplemethod`, `src/g_io.c:20-27`, the last one it names taking effect, `:334-342`); none is
/// `hold` (`:289-291`, Pd's compatibility level being the current one). The kernels are `src/d_resample.c`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::lower) enum Resample {
    /// `pad`: each parent sample, then `U - 1` zeros (`upsampling_perform_0`, `:26-46`).
    Pad,
    /// `hold`: each parent sample `U` times (`upsampling_perform_hold`, `:48-70`).
    Hold,
    /// `lin` / `linear`: from the previous parent sample to this one (`upsampling_perform_linear`, `:72-98`), the
    /// previous tick's last sample kept in the ring's word `N`.
    Lin,
}

impl Resample {
    fn of(n: &pdparse::Node) -> Resample {
        let mut m = Resample::Hold;
        for a in &n.args {
            match a {
                Arg::Sym(s) if s == "hold" => m = Resample::Hold,
                Arg::Sym(s) if s == "lin" || s == "linear" => m = Resample::Lin,
                Arg::Sym(s) if s == "pad" => m = Resample::Pad,
                _ => {}
            }
        }
        m
    }
}

/// The inner graph of one region: its block shape, the memo keys its `inlet~` leaves are seeded under, the tree of
/// each `outlet~` and, when the canvas holds a transform, the cut of the graph around its units.
pub(in crate::lower) struct Body {
    pub(in crate::lower) n: usize,
    pub(in crate::lower) period: usize,
    /// [`Shape::hop`].
    hop: usize,
    /// [`Shape::owner`].
    owner: usize,
    pub(in crate::lower) in_keys: Vec<MemoKey>,
    pub(in crate::lower) trees: Vec<Signal>,
    pub(in crate::lower) plan: Option<UnitPlan>,
    /// The canvas's [`TabRing`]s, one entry per ring in the order of [`tab_rings`].
    pub(in crate::lower) tab_rings: Vec<RingBody>,
    /// The canvas's [`FedRecv`]s.
    pub(in crate::lower) fed: Vec<FedRecv>,
    /// The canvas's [`TabStore`]s in the order of [`tab_stores`], each with the sender's input: the last segment of a
    /// run stores it into the table's queue cells.
    cell_stores: Vec<(TabStore, Signal)>,
    /// The graph holds a `tabreceive~`: each sample's loop seeds the sample's index in the window under
    /// [`TABRECV_TICK_KEY`].
    tabrecv: bool,
    /// The message-driven `sig~` nodes the graph reads (a binop's scalar inlet, `clip~`'s bounds): each sample's loop
    /// seeds their value cells (`CtlRt::sigs`), which the queue writes only at a tick start, before the run. A
    /// `line~` of the region is such a leaf too: the loop steps its kernel ([`seed_ctl`]).
    ctl: Vec<NodeId>,
    /// With a transform: the control leaves each segment of the cut reads (`plan.segs` order; the last also its
    /// outlets' trees and the rings' stores), so a `line~` steps in the one segment that reads it.
    seg_ctl: Vec<Vec<NodeId>>,
    /// [`Shape::bangs`].
    pub(in crate::lower) bangs: Vec<NodeId>,
    /// [`Shape::overlap`].
    overlap: usize,
    /// [`Shape::up`].
    up: usize,
    /// [`Shape::down`].
    down: usize,
    /// [`Shape::runs`]: the `inlet~` and `outlet~` rings hold `N runs` words, the samples of one tick when `N <= R`,
    /// of a period's ticks when the canvas runs once every several.
    runs: usize,
    /// With an up-sampling: the method of each `inlet~` ([`Resample`]), in the order of [`Body::in_keys`].
    methods: Vec<Resample>,
    /// With a down-sampling: the method of each `outlet~` ([`Resample`]), in the order of [`Body::trees`].
    out_methods: Vec<Resample>,
    /// With a rate above the patch's ([`Shape::rate`]): the oscillator slots of the signal-frequency `osc~` /
    /// `phasor~` boxes of the graph, whose per-sample step scale [`emit`] divides by the rate (the scale is one value
    /// per mode in the ctx).
    rate_slots: Vec<usize>,
    /// The oscillator slots of the graph's `osc~` boxes, at every overlap. Pd rounds an `osc~`'s phase at the end of
    /// each block of the canvas (`src/d_osc.h` 121-125), once per `N` samples; [`emit`] sets an exact pd slot's block
    /// count to `64 - N` at each run's start, so the kernel's rounding after its 64th counted sample falls there and
    /// not after every 64 samples of the run. (`phasor~` keeps its phase on Pd's 2^-32-cycle grid across a block, with
    /// no rounding at its end: `src/d_osc.c` 87-112.)
    osc_slots: Vec<usize>,
    /// The filter slots of the graph's filters ([`REGION_FILTERS`]). Pd flushes a pd filter's `PD_BIGORSMALL` state at
    /// the end of each block of the canvas, once per `N` samples; [`emit`] sets the block count of each slot that has one
    /// ([`filt_count_word`]) to `64 - N` at each run's start, so the flush after its 64th counted sample falls after the
    /// run's last sample and not after every 64 samples of the run.
    filt_slots: Vec<usize>,
    /// The filter nodes of [`Body::filt_slots`]. A float into a filter's method inlet (`bp~`'s q) and a `clear` into
    /// `lop~` / `hip~` / `bp~` / `vcf~` reach its kernel through a value carrier the kernel looks up by node (`eval.rs` `sigmeth_md`), not a leaf of the graph:
    /// [`seed_ctl`] seeds those carriers too.
    filt_nodes: Vec<NodeId>,
    /// [`Shape::flag`].
    flag: Option<NodeId>,
}

/// The [`Signal::Ctl`] leaves of `sig`, into `out`.
fn ctl_leaves(sig: &Signal, out: &mut Vec<NodeId>) {
    sig.visit_once(&mut |s| {
        if let Signal::Ctl(ni) = s {
            let n = ni.expect_node();
            if !out.contains(&n) {
                out.push(n);
            }
        }
        true
    });
}

/// Seed the memo with the value cell of each of `body`'s message-driven `sig~` nodes, and with the output at the
/// run's sample `s` (i64) of each of its `line~`s that `lines` holds (the ones the segment reads): a `line~` steps
/// once a sample of the run, in the one segment that reads it ([`Body::new`]).
fn seed_ctl<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    s: IntValue<'ctx>,
    lines: &[NodeId],
    cache: &mut std::collections::HashMap<MemoKey, inkwell::values::FloatValue<'ctx>>,
) {
    let Some(cl) = env.ctl else {
        return;
    };
    let ld = |p: PointerValue<'ctx>| {
        env.builder
            .build_load(env.ctx.f32_type(), p, "reg.ksig")
            .unwrap()
            .into_float_value()
    };
    // The value carriers of the body's filters' method inlets ([`Body::filt_nodes`]).
    let carriers: Vec<NodeId> = body
        .filt_nodes
        .iter()
        .filter_map(|n| sigmeth_md(env.module, *n))
        .flat_map(|(cs, _)| cs.into_iter().flatten())
        .collect();
    let seeded = |n: &NodeId| body.ctl.contains(n) || carriers.contains(n);
    // A run-time queue plan keeps the values in the queue's state words, a static one in its own cells.
    if let Some(q) = &cl.queue {
        for (node, w) in q
            .sig_words
            .iter()
            .filter(|(n, _)| n.as_node().is_some_and(|n| seeded(&n)))
        {
            cache.insert(*node, ld(qwc(env.builder, q.base, *w, "reg.qsig.p")));
        }
        let (f32t, i32t) = (env.ctx.f32_type(), env.ctx.i32_type());
        for (node, w, n) in q.region_lines.iter().filter(|(n, _, _)| lines.contains(n)) {
            let c: [PointerValue; 7] =
                std::array::from_fn(|i| qwc(env.builder, q.base, *w + i, "reg.ln.p"));
            let lo = env.builder.build_int_truncate(s, i32t, "reg.ln.s").unwrap();
            let y = emit_pd_line_step(env.builder, f32t, i32t, lo, *n as u64, c, None, "reg.ln");
            cache.insert(node_key(*node), y);
        }
        // A `line~` no message reaches outputs Pd's initial 0.
        for node in q.zero_lines.iter().filter(|n| body.ctl.contains(&(**n))) {
            cache.insert(node_key(*node), f32t.const_float(0.0));
        }
        // A queue-driven `lop~` / `hip~`'s stored cutoff and a `bp~`'s coefficients from its centre-frequency cell,
        // as the root's loop reads them (`abi.rs`); the queue writes them at a tick's start, so the run takes the
        // value of the latest message, as Pd's next run of the canvas does.
        for (slot, w) in q
            .lop_words
            .iter()
            .filter(|(s, _)| body.filt_slots.contains(s))
        {
            for j in 0..2 {
                cache.insert(
                    lop_coef_key(*slot, j),
                    ld(qwc(env.builder, q.base, *w + j, "reg.qlop.p")),
                );
            }
        }
        // A queue-driven `vcf~`'s stored q (`sigvcf_ft1`), as the root's loop reads it.
        for (slot, w) in q
            .vcf_words
            .iter()
            .filter(|(s, _)| body.filt_slots.contains(s))
        {
            for j in 0..3 {
                cache.insert(
                    vcf_coef_key(*slot, j),
                    ld(qwc(env.builder, q.base, *w + j, "reg.qvcf.p")),
                );
            }
        }
        for (k, (node, w)) in q.bp_words.iter().enumerate() {
            if !q.bp_pd[k].is_some_and(|(s, _)| body.filt_slots.contains(&s)) {
                continue;
            }
            let nm = ("reg.qbp.p", "reg.qbp");
            let v = q_bp_coefs(env.builder, f32t, q, env.lops, *w, q.bp_pd[k], nm);
            for (j, v) in v.into_iter().enumerate() {
                cache.insert(bp_coef_key(*node, j), v);
            }
        }
    }
    for (node, vp) in cl.sigs.iter().filter(|(n, _)| seeded(n)) {
        cache.insert(node_key(*node), ld(*vp));
    }
}

/// Does `sig` or a tree under it hold a `tabreceive~`?
fn holds_tabrecv(sig: &Signal) -> bool {
    // A receiver over a written table is the writer's slot read at the sample's index (`resolve.rs`).
    let mut held = false;
    sig.visit_once(&mut |s| {
        held = held
            || matches!(s, Signal::TabRecv(..))
            || matches!(s, Signal::TabRead(_, _, x, _) if x.memo_key() == TABRECV_TICK_KEY);
        !held
    });
    held
}

impl Body {
    /// `rings` are the canvas's [`tab_rings`] with the sender's input of each (the resolver's extra inputs after the
    /// outlets' trees), `stores` its [`tab_stores`] with theirs (after the rings'). A `line~` steps once a sample of the
    /// run, so with a transform the refusal of one that segments on both sides of a unit read.
    pub(in crate::lower) fn new(
        patch: &Patch,
        sh: &Shape,
        trees: Vec<Signal>,
        plan: Option<UnitPlan>,
        rings: Vec<(TabRing, Signal)>,
        stores: Vec<(TabStore, Signal)>,
    ) -> Result<Body, Diag> {
        let tab_rings: Vec<RingBody> = rings
            .into_iter()
            .map(|(t, store)| RingBody {
                key: tabrecv_ring_key(t.recv),
                store,
                init: t.init,
            })
            .collect();
        let tabrecv = trees.iter().any(holds_tabrecv)
            || plan.as_ref().is_some_and(|p| {
                p.segs.iter().any(|s| {
                    s.feeds.iter().any(|(_, g)| holds_tabrecv(g))
                        || s.tap_stores.iter().any(|(g, _)| holds_tabrecv(g))
                })
            });
        let (mut rate_slots, mut osc_slots, mut filt_slots) = (Vec::new(), Vec::new(), Vec::new());
        let mut filt_nodes = Vec::new();
        let mut all: Vec<&Signal> = trees.iter().collect();
        all.extend(tab_rings.iter().map(|r| &r.store));
        all.extend(stores.iter().map(|(_, s)| s));
        if let Some(p) = &plan {
            for s in &p.segs {
                all.extend(s.feeds.iter().map(|(_, g)| g));
                all.extend(s.tap_stores.iter().map(|(g, _)| g));
            }
        }
        for g in all {
            rate_slots_of(g, &mut rate_slots, &mut osc_slots);
            filt_slots_of(g, &mut filt_slots, &mut filt_nodes);
        }
        // At rate 1 the canvas runs at the patch's rate: the step scale stays.
        if sh.rate().is_one() {
            rate_slots.clear();
        }
        let methods = sh.ins[..sh.lets]
            .iter()
            .map(|i| patch.node(*i).map_or(Resample::Hold, Resample::of))
            .collect();
        let out_methods = sh
            .outs
            .iter()
            .map(|o| patch.node(*o).map_or(Resample::Hold, Resample::of))
            .collect();
        let mut ctl = Vec::new();
        for t in &trees {
            ctl_leaves(t, &mut ctl);
        }
        for r in &tab_rings {
            ctl_leaves(&r.store, &mut ctl);
        }
        for (_, s) in &stores {
            ctl_leaves(s, &mut ctl);
        }
        let mut seg_ctl = Vec::new();
        if let Some(p) = &plan {
            for (k, s) in p.segs.iter().enumerate() {
                let mut here = Vec::new();
                for (_, g) in &s.feeds {
                    ctl_leaves(g, &mut here);
                }
                for (g, _) in &s.tap_stores {
                    ctl_leaves(g, &mut here);
                }
                if k + 1 == p.segs.len() {
                    for t in &trees {
                        ctl_leaves(t, &mut here);
                    }
                    for r in &tab_rings {
                        ctl_leaves(&r.store, &mut here);
                    }
                    for (_, s) in &stores {
                        ctl_leaves(s, &mut here);
                    }
                }
                for n in &here {
                    if !ctl.contains(n) {
                        ctl.push(*n);
                    }
                }
                seg_ctl.push(here);
            }
        }
        for n in &ctl {
            let reads = seg_ctl.iter().filter(|s| s.contains(n)).count();
            if reads > 1 && patch.node(*n).is_some_and(|x| x.name == "line~") {
                return Err(diag!(
                    "control: `line~` (node {}): inside a reblocked canvas with a transform, read on both sides of one \
                     of its units: its ramp steps once a run, which a value read by two segments of the run is not \
                     built for",
                    n
                ).at_node(*n, "line~"));
            }
        }
        Ok(Body {
            n: sh.n,
            period: sh.period,
            hop: sh.hop,
            owner: sh.owner,
            in_keys: sh.ins[..sh.lets]
                .iter()
                .map(|i| unit_out_key(*i, 0))
                .collect(),
            trees,
            plan,
            tab_rings,
            fed: fed_receivers(patch, sh)?,
            cell_stores: stores,
            tabrecv,
            ctl,
            seg_ctl,
            bangs: sh.bangs.clone(),
            overlap: sh.overlap(),
            up: sh.up,
            down: sh.down,
            runs: sh.runs(),
            methods,
            out_methods,
            rate_slots,
            osc_slots,
            filt_slots,
            filt_nodes,
            flag: sh.flag,
        })
    }

    /// Is the region a nested one with a `switch~`'s flag: due by a phase of its owner's runs that every on sets anew
    /// ([`emit_phased`]), not by the tick's slot?
    fn phased(&self) -> bool {
        self.flag.is_some() && self.owner < TICK as usize
    }
}

/// The oscillator slots in `sig` of the signal-frequency `osc~` / `phasor~` boxes, into `sig_out`, and of the `osc~`
/// boxes, into `osc_out`.
fn rate_slots_of(sig: &Signal, sig_out: &mut Vec<usize>, osc_out: &mut Vec<usize>) {
    sig.visit_once(&mut |s| {
        if let Signal::OscSig(_, i, _) | Signal::PhasorSig(_, i, _) = s {
            if !sig_out.contains(i) {
                sig_out.push(*i);
            }
        }
        if let Signal::Osc(_, i) | Signal::OscSig(_, i, _) = s {
            if !osc_out.contains(i) {
                osc_out.push(*i);
            }
        }
        true
    });
}

/// The filter slots in `sig` of its filter nodes, into `out` (each kind's block count, if any: [`filt_count_word`]),
/// and those filter nodes, into `nodes`.
fn filt_slots_of(sig: &Signal, out: &mut Vec<usize>, nodes: &mut Vec<NodeId>) {
    sig.visit_once(&mut |s| {
        let slot = match s {
            Signal::RPole(_, i, _)
            | Signal::HipGain(_, i, _)
            | Signal::RPoleSig(_, i, ..)
            | Signal::Biquad(_, i, _)
            | Signal::CFilt(_, _, i, ..) => Some(*i),
            _ => None,
        };
        if let Some(i) = slot {
            if !out.contains(&i) {
                out.push(i);
            }
            if let Some(n) = s.memo_key().as_node() {
                if !nodes.contains(&n) {
                    nodes.push(n);
                }
            }
        }
        true
    });
}

/// The i32 word of a pd filter slot that counts the samples of Pd's block for the block-end `PD_BIGORSMALL` flush
/// (`eval.rs`: word 1 of a [`super::super::PD_FILT_WORDS`] slot, word 2 of a `cpole~` / `vcf~` one, `bp~`'s count
/// cell); `None` for a slot without one (an hvcc-mode filter, `biquad~`, `rzero~`, ...).
fn filt_count_word<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    f: &FilterInstance<'ctx>,
) -> Option<PointerValue<'ctx>> {
    match f.kind {
        FilterKind::PdLop
        | FilterKind::PdLopSig
        | FilterKind::PdHip
        | FilterKind::PdRPole
        | FilterKind::PdSlop => Some(pd_osc_word(builder, i32t, f.ym_ptr, 1, "reg.filt.cnt")),
        FilterKind::PdCPole | FilterKind::PdVcf => {
            Some(pd_osc_word(builder, i32t, f.ym_ptr, 2, "reg.filt.cnt"))
        }
        FilterKind::PdBp => f.bq.as_ref().map(|q| q.ym1),
        _ => None,
    }
}

/// Seed the memo with the window sample `s`'s index, the place `tabreceive~` reads its table at.
fn seed_tabrecv<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    s: IntValue<'ctx>,
    cache: &mut std::collections::HashMap<MemoKey, inkwell::values::FloatValue<'ctx>>,
) {
    let idx = builder
        .build_unsigned_int_to_float(s, ctx.f32_type(), "reg.tabrecv")
        .unwrap();
    cache.insert(TABRECV_TICK_KEY, idx);
}

/// The stores of the tick's input of each sender into the first 64 words of its fed receivers' copies ([`FedRecv`]): the
/// ones Pd runs the sender first for (`first`) before the run, the others after it. Each sample is flushed as Pd's
/// `tabsend_perform` stores it (`PD_BIGORSMALL`: 0).
fn fed_copy<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    ins: &[PointerValue<'ctx>],
    first: bool,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, i32t) = (ctx.f32_type(), ctx.i32_type());
    for (k, f) in body
        .fed
        .iter()
        .enumerate()
        .filter(|(_, f)| f.first == first)
    {
        let copy = rt.tab_rings[body.tab_rings.len() + k];
        let src = ins[f.input];
        for_range(
            ctx,
            builder,
            func,
            &format!("reg.fed{}", k),
            i32t.const_zero(),
            i32t.const_int(TICK, false),
            &mut |j| {
                let v = load_f(
                    builder,
                    f32t,
                    elem(builder, f32t, src, j, "reg.fedi"),
                    "reg.fedv",
                );
                let v = tabsig::tabsend_flush(builder, i32t, v, &format!("reg.fedf{}", k));
                store_f(builder, elem(builder, f32t, copy, j, "reg.fedo"), v);
            },
        );
    }
}

/// Seed the memo with the word at window sample `s` (an i64) of each fed receiver's copy ([`FedRecv`]).
fn seed_fed<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    s: IntValue<'ctx>,
    cache: &mut std::collections::HashMap<MemoKey, inkwell::values::FloatValue<'ctx>>,
) {
    let f32t = env.ctx.f32_type();
    for (k, f) in body.fed.iter().enumerate() {
        let copy = rt.tab_rings[body.tab_rings.len() + k];
        let p = elem(env.builder, f32t, copy, s, "reg.fedp");
        cache.insert(f.key, load_f(env.builder, f32t, p, "reg.fed"));
    }
}

/// Is the `switch~` of region `body` on in this tick (an `i1`)? Its flag's value cell is read once, at the region's call,
/// as Pd's `block_prolog` reads `x_switchon` once a tick (`src/d_ugen.c:301-321`): a patch with a block unit delivers
/// every message at a tick's start. A flag no message reaches (no source, or only dead ones) is never on. `None` for a
/// `block~`'s region.
fn switch_on<'ctx>(env: &TickEnv<'_, 'ctx>, body: &Body) -> Option<IntValue<'ctx>> {
    let flag = body.flag?;
    let (b, f32t) = (env.builder, env.ctx.f32_type());
    let cell = env.ctl.and_then(|cl| {
        cl.queue
            .as_ref()
            .and_then(|q| {
                q.sig_words
                    .iter()
                    .find(|(n, _)| n.as_node() == Some(flag))
                    .map(|(_, w)| qwc(b, q.base, *w, "reg.sw.p"))
            })
            .or_else(|| cl.sigs.iter().find(|(n, _)| *n == flag).map(|(_, p)| *p))
    });
    Some(match cell {
        Some(p) => {
            let v = b
                .build_load(f32t, p, "reg.sw.flag")
                .unwrap()
                .into_float_value();
            b.build_float_compare(FloatPredicate::UNE, v, f32t.const_zero(), "reg.sw.on")
                .unwrap()
        }
        None => env.ctx.bool_type().const_zero(),
    })
}

/// One output sample of Pd's linear up-sampler, `upsampling_perform_linear` (`src/d_resample.c:72-98`) as the
/// `-ffast-math` libpd build computes it, operation for operation, at place `k` (an i32) of `U` between the previous
/// input sample `a` and this one `x`: the fraction `f = (k + 1) / U` (exact, `U` a power of two), and unless it is a
/// whole sample (`whole`, `k = U - 1`, Pd's `frac = 1`: the sample `+ 0.0`), the binary32 product `f * x` widened and
/// added in binary64 to `a * (1 - f)`, rounded to binary32 once. `pfx` names the values.
fn lin_point<'ctx>(
    builder: &Builder<'ctx>,
    (f32t, f64t, i32t): (FloatType<'ctx>, FloatType<'ctx>, IntType<'ctx>),
    (a, x): (FloatValue<'ctx>, FloatValue<'ctx>),
    (k, whole): (IntValue<'ctx>, IntValue<'ctx>),
    up: u64,
    pfx: &str,
) -> FloatValue<'ctx> {
    let nm = |s: &str| format!("{}.{}", pfx, s);
    let k1 = builder
        .build_int_add(k, i32t.const_int(1, false), &nm("k1"))
        .unwrap();
    let k1 = builder
        .build_unsigned_int_to_float(k1, f32t, &nm("k1f"))
        .unwrap();
    let f = builder
        .build_float_mul(k1, f32t.const_float(1.0 / up as f64), &nm("f"))
        .unwrap();
    let fb = builder.build_float_mul(f, x, &nm("fb")).unwrap();
    let fb = builder.build_float_ext(fb, f64t, &nm("fbd")).unwrap();
    let fd = builder.build_float_ext(f, f64t, &nm("fd")).unwrap();
    let om = builder
        .build_float_sub(f64t.const_float(1.0), fd, &nm("om"))
        .unwrap();
    let ad = builder.build_float_ext(a, f64t, &nm("ad")).unwrap();
    let fa = builder.build_float_mul(ad, om, &nm("fa")).unwrap();
    let sum = builder.build_float_add(fb, fa, &nm("sum")).unwrap();
    let lin = builder.build_float_trunc(sum, f32t, &nm("lin")).unwrap();
    let same = builder
        .build_float_add(x, f32t.const_zero(), &nm("x0"))
        .unwrap();
    builder
        .build_select(whole, same, lin, &nm("v"))
        .unwrap()
        .into_float_value()
}

/// The inlet stores of a resampling region. Up-sampling: each `inlet~`'s ring gets the `R = 64 U` samples its
/// [`Resample`] makes from the tick's 64 at the parent rate, word `i` from parent sample `j = i / U` at place
/// `k = i mod U`; `lin` is [`lin_point`], `x[-1]` the previous tick's `x[63]`, kept in the ring's last word (0 at
/// load, as Pd's zeroed buffer). Down-sampling: each ring gets the `R = 64 / D` samples `x[0], x[D], ...`, whatever
/// the `inlet~`'s method (`downsampling_perform_0`, `src/d_resample.c:9-24`, `:135-143`). A ring of `N > R` words takes
/// the tick's `R` words from word `at` on (an i32), the whole ring otherwise.
fn resample_ins<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    ins: &[PointerValue<'ctx>],
    at: Option<IntValue<'ctx>>,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, f64t, i32t) = (ctx.f32_type(), ctx.f64_type(), ctx.i32_type());
    let (n, up) = ((body.n * body.runs) as u64, body.up as u64);
    if body.down > 1 {
        let count = if at.is_some() {
            TICK / body.down as u64
        } else {
            n
        };
        let shift = i32t.const_int(body.down.trailing_zeros() as u64, false);
        for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
            let ring = rt.ins[e];
            for_range(
                ctx,
                builder,
                func,
                &format!("reg.dec{}", e),
                i32t.const_zero(),
                i32t.const_int(count, false),
                &mut |i| {
                    let j = builder.build_left_shift(i, shift, "reg.dec.j").unwrap();
                    let x = load_f(
                        builder,
                        f32t,
                        elem(builder, f32t, *inp, j, "reg.dec.xp"),
                        "reg.dec.x",
                    );
                    let w = match at {
                        Some(at) => builder.build_int_add(at, i, "reg.dec.w").unwrap(),
                        None => i,
                    };
                    store_f(builder, elem(builder, f32t, ring, w, "reg.dec.p"), x);
                },
            );
        }
        return;
    }
    let count = if at.is_some() { TICK * up } else { n };
    let shift = i32t.const_int(up.trailing_zeros() as u64, false);
    let mask = i32t.const_int(up - 1, false);
    for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
        let ring = rt.ins[e];
        let method = body.methods.get(e).copied().unwrap_or(Resample::Hold);
        for_range(
            ctx,
            builder,
            func,
            &format!("reg.up{}", e),
            i32t.const_zero(),
            i32t.const_int(count, false),
            &mut |i| {
                let j = builder
                    .build_right_shift(i, shift, false, "reg.up.j")
                    .unwrap();
                let k = builder.build_and(i, mask, "reg.up.k").unwrap();
                let x = load_f(
                    builder,
                    f32t,
                    elem(builder, f32t, *inp, j, "reg.up.xp"),
                    "reg.up.x",
                );
                let v = match method {
                    Resample::Hold => x,
                    Resample::Pad => {
                        let first = builder
                            .build_int_compare(IntPredicate::EQ, k, i32t.const_zero(), "reg.up.k0")
                            .unwrap();
                        builder
                            .build_select(first, x, f32t.const_zero(), "reg.up.pad")
                            .unwrap()
                            .into_float_value()
                    }
                    Resample::Lin => {
                        let whole = builder
                            .build_int_compare(IntPredicate::EQ, k, mask, "reg.up.whole")
                            .unwrap();
                        let at0 = builder
                            .build_int_compare(IntPredicate::EQ, j, i32t.const_zero(), "reg.up.j0")
                            .unwrap();
                        let jm = builder
                            .build_int_sub(j, i32t.const_int(1, false), "reg.up.jm1")
                            .unwrap();
                        let jm = builder
                            .build_select(at0, i32t.const_zero(), jm, "reg.up.jm")
                            .unwrap()
                            .into_int_value();
                        let older = load_f(
                            builder,
                            f32t,
                            elem(builder, f32t, *inp, jm, "reg.up.ap"),
                            "reg.up.a1",
                        );
                        let state = load_f(
                            builder,
                            f32t,
                            elem(builder, f32t, ring, i32t.const_int(n, false), "reg.up.sp"),
                            "reg.up.s",
                        );
                        let a = builder
                            .build_select(at0, state, older, "reg.up.a")
                            .unwrap()
                            .into_float_value();
                        lin_point(
                            builder,
                            (f32t, f64t, i32t),
                            (a, x),
                            (k, whole),
                            up,
                            "reg.up",
                        )
                    }
                };
                let w = match at {
                    Some(at) => builder.build_int_add(at, i, "reg.up.w").unwrap(),
                    None => i,
                };
                store_f(builder, elem(builder, f32t, ring, w, "reg.up.p"), v);
            },
        );
        if method == Resample::Lin {
            let last = load_f(
                builder,
                f32t,
                elem(
                    builder,
                    f32t,
                    *inp,
                    i32t.const_int(TICK - 1, false),
                    "reg.up.lp",
                ),
                "reg.up.l",
            );
            store_f(
                builder,
                elem(builder, f32t, ring, i32t.const_int(n, false), "reg.up.sp"),
                last,
            );
        }
    }
}

/// The tick's output of a resampling region, then the tick's `R` words of each outlet ring zeroed
/// (`voutlet_doepilog_resample`, `src/g_io.c:498-512`). Up-sampling: each ring decimated to the parent's 64 samples,
/// word `U j` to sample `j` (`downsampling_perform_0`, `src/d_resample.c:9-24`: Pd decimates whatever the `outlet~`'s
/// argument). Down-sampling: the tick's `R = 64 / D` words up-sampled to 64 by the `outlet~`'s [`Resample`]
/// (`resampleto_dsp`, `src/d_resample.c:192-213`), sample `j` from word `i = j / D` at place `k = j mod D`; `lin` is
/// [`lin_point`] from word `i - 1`, the previous tick's last word kept in the ring's word past its `N runs` (0 at
/// load). A ring of `N > R` words gives the tick's `R` words from word `at` on (an i32) and zeroes those.
fn decimate_outs<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    outs: &[PointerValue<'ctx>],
    at: Option<IntValue<'ctx>>,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, i32t) = (ctx.f32_type(), ctx.i32_type());
    if body.down > 1 {
        upsample_outs(env, body, rt, outs, at);
        return;
    }
    let shift = i32t.const_int(body.up.trailing_zeros() as u64, false);
    let words = match at {
        Some(_) => TICK * body.up as u64,
        None => (body.n * body.runs) as u64,
    };
    for (p, o) in outs.iter().enumerate() {
        let ring = rt.outs[p];
        for_range(
            ctx,
            builder,
            func,
            &format!("reg.dn{}", p),
            i32t.const_zero(),
            i32t.const_int(TICK, false),
            &mut |j| {
                let w = builder.build_left_shift(j, shift, "reg.dn.w").unwrap();
                let w = match at {
                    Some(at) => builder.build_int_add(at, w, "reg.dn.at").unwrap(),
                    None => w,
                };
                let v = load_f(
                    builder,
                    f32t,
                    elem(builder, f32t, ring, w, "reg.dn.rp"),
                    "reg.dn.v",
                );
                store_f(builder, elem(builder, f32t, *o, j, "reg.dn.op"), v);
            },
        );
        let dst = match at {
            Some(at) => elem(builder, f32t, ring, at, "reg.dn.z"),
            None => ring,
        };
        builder
            .build_memset(
                dst,
                4,
                ctx.i8_type().const_zero(),
                i32t.const_int(words * 4, false),
            )
            .unwrap();
    }
}

/// [`decimate_outs`] of a down-sampling region.
fn upsample_outs<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    outs: &[PointerValue<'ctx>],
    at: Option<IntValue<'ctx>>,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, f64t, i32t) = (ctx.f32_type(), ctx.f64_type(), ctx.i32_type());
    let down = body.down as u64;
    let r = TICK / down;
    let len = (body.n * body.runs) as u64;
    let shift = i32t.const_int(down.trailing_zeros() as u64, false);
    let mask = i32t.const_int(down - 1, false);
    let word = |i: IntValue<'ctx>, name: &str| match at {
        Some(at) => builder.build_int_add(at, i, name).unwrap(),
        None => i,
    };
    for (p, o) in outs.iter().enumerate() {
        let ring = rt.outs[p];
        let method = body.out_methods.get(p).copied().unwrap_or(Resample::Hold);
        for_range(
            ctx,
            builder,
            func,
            &format!("reg.ups{}", p),
            i32t.const_zero(),
            i32t.const_int(TICK, false),
            &mut |j| {
                let i = builder
                    .build_right_shift(j, shift, false, "reg.ups.i")
                    .unwrap();
                let k = builder.build_and(j, mask, "reg.ups.k").unwrap();
                let x = load_f(
                    builder,
                    f32t,
                    elem(builder, f32t, ring, word(i, "reg.ups.w"), "reg.ups.xp"),
                    "reg.ups.x",
                );
                let v = match method {
                    Resample::Hold => x,
                    Resample::Pad => {
                        let first = builder
                            .build_int_compare(IntPredicate::EQ, k, i32t.const_zero(), "reg.ups.k0")
                            .unwrap();
                        builder
                            .build_select(first, x, f32t.const_zero(), "reg.ups.pad")
                            .unwrap()
                            .into_float_value()
                    }
                    Resample::Lin => {
                        let whole = builder
                            .build_int_compare(IntPredicate::EQ, k, mask, "reg.ups.whole")
                            .unwrap();
                        let at0 = builder
                            .build_int_compare(IntPredicate::EQ, i, i32t.const_zero(), "reg.ups.i0")
                            .unwrap();
                        let im = builder
                            .build_int_sub(i, i32t.const_int(1, false), "reg.ups.im1")
                            .unwrap();
                        let im = builder
                            .build_select(at0, i32t.const_zero(), im, "reg.ups.im")
                            .unwrap()
                            .into_int_value();
                        let older = load_f(
                            builder,
                            f32t,
                            elem(builder, f32t, ring, word(im, "reg.ups.wm"), "reg.ups.ap"),
                            "reg.ups.a1",
                        );
                        let state = load_f(
                            builder,
                            f32t,
                            elem(
                                builder,
                                f32t,
                                ring,
                                i32t.const_int(len, false),
                                "reg.ups.sp",
                            ),
                            "reg.ups.s",
                        );
                        let a = builder
                            .build_select(at0, state, older, "reg.ups.a")
                            .unwrap()
                            .into_float_value();
                        lin_point(
                            builder,
                            (f32t, f64t, i32t),
                            (a, x),
                            (k, whole),
                            down,
                            "reg.ups",
                        )
                    }
                };
                store_f(builder, elem(builder, f32t, *o, j, "reg.ups.op"), v);
            },
        );
        if method == Resample::Lin {
            let last = load_f(
                builder,
                f32t,
                elem(
                    builder,
                    f32t,
                    ring,
                    word(i32t.const_int(r - 1, false), "reg.ups.lw"),
                    "reg.ups.lp",
                ),
                "reg.ups.l",
            );
            store_f(
                builder,
                elem(
                    builder,
                    f32t,
                    ring,
                    i32t.const_int(len, false),
                    "reg.ups.sp",
                ),
                last,
            );
        }
        let dst = match at {
            Some(at) => elem(builder, f32t, ring, at, "reg.ups.z"),
            None => ring,
        };
        builder
            .build_memset(
                dst,
                4,
                ctx.i8_type().const_zero(),
                i32t.const_int(r * 4, false),
            )
            .unwrap();
    }
}

/// Emit one tick of region `body` over the ring state `rt`: `ins` are the tick's input vectors, `outs` its output vectors.
pub(in crate::lower) fn emit<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    ins: &[PointerValue<'ctx>],
    outs: &[PointerValue<'ctx>],
) {
    // A signal-frequency pd oscillator of a canvas at `O U / D` times the patch's rate steps by `in * conv` with Pd's
    // `conv` at the canvas's rate: `(float)(D / (sr * O U))`, exactly the patch rate's scale times `D / (O U)` (a power
    // of two).
    let scaled: Vec<OscInstance<'ctx>>;
    let local;
    let env = if body.rate_slots.is_empty() {
        env
    } else {
        let inv = env
            .ctx
            .f32_type()
            .const_float(body.down as f64 / (body.overlap * body.up) as f64);
        scaled = env
            .oscs
            .iter()
            .enumerate()
            .map(|(i, o)| OscInstance {
                f2sc: match o.f2sc {
                    Some(v) if o.pd && body.rate_slots.contains(&i) => Some(
                        env.builder
                            .build_float_mul(v, inv, &format!("reg.osc{}_conv", i))
                            .unwrap(),
                    ),
                    f => f,
                },
                ..*o
            })
            .collect();
        local = TickEnv {
            oscs: &scaled,
            ..*env
        };
        &local
    };
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, i32t, i64t) = (ctx.f32_type(), ctx.i32_type(), ctx.i64_type());
    let n = body.n as u64;
    // The `inlet~` / `outlet~` rings' length ([`Body::runs`]).
    let words = n * body.runs as u64;
    let c64 = |v: u64| i64t.const_int(v, false);
    let gep = |base: PointerValue<'ctx>, idx: IntValue<'ctx>| unsafe {
        builder
            .build_in_bounds_gep(f32t, base, &[idx], "reg.p")
            .unwrap()
    };
    let wrap = |v: IntValue<'ctx>, name: &str| {
        let ge = builder
            .build_int_compare(IntPredicate::UGE, v, c64(words), "reg.ge")
            .unwrap();
        let sub = builder.build_int_sub(v, c64(words), "reg.sub").unwrap();
        builder
            .build_select(ge, sub, v, name)
            .unwrap()
            .into_int_value()
    };
    // An up-sampling region with `N <= R` runs every tick over the whole ring (Pd's inlet and outlet rings are
    // `max(R, N)` long, `R = 64 U`, the inlet's hop `period R`, `src/g_io.c:258`, `:273`, `:634-636`): its slot stays
    // 0, the window and the add head start at word 0 (at `k N` for run `k` of several). With `N > R` (`ring_up`) the
    // slot counts the ticks modulo the period, as a plain region's: the tick's `R` resampled words go at the slot's `R`
    // words, the run reads the ring oldest-first and adds at the slot's words, and each tick decimates and zeroes them.
    // A down-sampling region is addressed the same way with `R = 64 / D`, its edges run the other way.
    let up = body.up > 1 || body.down > 1;
    let ring_up = up && body.period > 1;
    let step = if ring_up {
        TICK * body.up as u64 / body.down as u64
    } else {
        TICK
    };
    let phased = body.phased();
    let slots = if ring_up {
        body.period as u64
    } else if phased {
        // The tick count modulo the owner's runs a period, which an on sets the phase to.
        n / body.owner as u64
    } else {
        (n / TICK).max(1)
    };
    let slot = if up && !ring_up {
        c64(0)
    } else {
        let slot = builder
            .build_load(i32t, rt.slot, "reg.slot")
            .unwrap()
            .into_int_value();
        builder
            .build_int_z_extend(slot, i64t, "reg.slot64")
            .unwrap()
    };
    let off = builder.build_int_mul(slot, c64(step), "reg.off").unwrap();
    let at = ring_up.then(|| builder.build_int_truncate(off, i32t, "reg.off32").unwrap());
    let bytes = i32t.const_int(TICK * 4, false);
    // A nested region ([`Shape::owner`] `N' < 64`) stores tick sample `s` at ring word `64 t + s + 64 - N'` (mod
    // `N`): the owner's first run of the tick, its first `N'` samples, before the run, so the window the run reads
    // (from the slot after this tick's, oldest first) ends `N'` samples into the tick, and the other `64 - N'` after
    // it (Pd's `vinlet_doprolog` at each run of the owner, the body between the first and the second).
    // A nested region whose hop is below one tick runs at several of the owner's runs a tick (`pieces`): each group
    // of `hop / N'` owner runs stores its first piece, runs, stores the rest and reads its `hop` output samples.
    let owner = body.owner as u64;
    let hop = body.hop as u64;
    let pieces = !up && owner < TICK && hop < TICK && !phased;
    let split = !up && owner < TICK && !pieces && !phased;
    if up {
        resample_ins(env, body, rt, ins, at);
    } else if pieces || phased {
        // Stored group by group, or run of the owner by run, below.
    } else if split {
        let first = builder
            .build_int_add(off, c64(TICK - owner), "reg.off.nest")
            .unwrap();
        for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
            builder
                .build_memcpy(
                    gep(rt.ins[e], first),
                    4,
                    *inp,
                    4,
                    i32t.const_int(owner * 4, false),
                )
                .unwrap();
        }
    } else {
        for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
            builder
                .build_memcpy(gep(rt.ins[e], off), 4, *inp, 4, bytes)
                .unwrap();
        }
    }
    fed_copy(env, body, rt, ins, true);
    let run = ctx.append_basic_block(func, "reg.run");
    let after = ctx.append_basic_block(func, "reg.after");
    let due = (body.period > 1 && !phased).then(|| {
        let ph = builder
            .build_int_unsigned_rem(slot, c64(body.period as u64), "reg.phase")
            .unwrap();
        builder
            .build_int_compare(IntPredicate::EQ, ph, c64(0), "reg.due")
            .unwrap()
    });
    let on = switch_on(env, body);
    let cond = match (due, on) {
        _ if phased => None,
        (Some(d), Some(on)) => Some(builder.build_and(d, on, "reg.due.on").unwrap()),
        (d, on) => d.or(on),
    };
    match cond {
        Some(c) => builder.build_conditional_branch(c, run, after).unwrap(),
        None => builder.build_unconditional_branch(run).unwrap(),
    };
    builder.position_at_end(run);
    // The outlets' add head ([`RegionRt::runs`]); the inlet stores and the outlet read and zero keep the tick's slot.
    let head = match rt.runs {
        Some(rp) if !phased => {
            let ov = body.overlap as u64;
            let k = builder
                .build_load(i32t, rp, "reg.runs")
                .unwrap()
                .into_int_value();
            let k64 = builder.build_int_z_extend(k, i64t, "reg.runs64").unwrap();
            let head = builder.build_int_mul(k64, c64(n / ov), "reg.head").unwrap();
            let k1 = builder
                .build_int_add(k, i32t.const_int(1, false), "reg.runs1")
                .unwrap();
            let k1 = builder
                .build_int_unsigned_rem(k1, i32t.const_int(ov, false), "reg.runsw")
                .unwrap();
            builder.build_store(rp, k1).unwrap();
            head
        }
        _ => off,
    };
    // One run of the body: `at` is the ring words its add head and its window start at when the canvas runs several
    // times a tick, `None` for the one run of every other region.
    let one_run = |at: Option<(IntValue<'ctx>, IntValue<'ctx>)>| {
        // Pd's block-end rounding of an exact pd `osc~` falls after the run's `N`th sample ([`Body::osc_slots`]).
        for &i in &body.osc_slots {
            let o = &env.oscs[i];
            if o.pd && !pd_osc_1word_node(env.module, o.node_index) {
                let cp = pd_osc_word(builder, i32t, o.phase_ptr, 3, "reg.osc.cnt");
                let start = i32t.const_int((TICK as i64 - n as i64) as u64, true);
                builder.build_store(cp, start).unwrap();
            }
        }
        // Pd's block-end flush of a pd filter's state falls after the run's `N`th sample ([`Body::filt_slots`]).
        for &i in &body.filt_slots {
            if let Some(cp) = filt_count_word(builder, i32t, &env.lops[i]) {
                let start = i32t.const_int((TICK as i64 - n as i64) as u64, true);
                builder.build_store(cp, start).unwrap();
            }
        }
        // The window starts at the oldest of the last `N` samples: the slot after this tick's.
        let (head, base) = match at {
            Some(at) => at,
            None if up && !ring_up => (head, c64(0)),
            None => {
                let next = builder.build_int_add(off, c64(step), "reg.next").unwrap();
                (head, wrap(next, "reg.base"))
            }
        };
        if let Some(plan) = &body.plan {
            emit_cut(env, body, plan, rt, head, base);
        } else {
            let s_slot = entry_alloca(builder, i64t, "reg.s");
            builder.build_store(s_slot, c64(0)).unwrap();
            let check = ctx.append_basic_block(func, "reg.s.check");
            let sbody = ctx.append_basic_block(func, "reg.s.body");
            let send = ctx.append_basic_block(func, "reg.s.end");
            builder.build_unconditional_branch(check).unwrap();
            builder.position_at_end(check);
            let s = builder
                .build_load(i64t, s_slot, "reg.s.cur")
                .unwrap()
                .into_int_value();
            let more = builder
                .build_int_compare(IntPredicate::ULT, s, c64(n), "reg.s.lt")
                .unwrap();
            builder.build_conditional_branch(more, sbody, send).unwrap();
            builder.position_at_end(sbody);
            let mut cache: std::collections::HashMap<MemoKey, inkwell::values::FloatValue<'ctx>> =
                std::collections::HashMap::new();
            if body.tabrecv {
                seed_tabrecv(ctx, builder, s, &mut cache);
            }
            seed_ctl(env, body, s, &body.ctl, &mut cache);
            let rd = wrap(builder.build_int_add(base, s, "reg.rd0").unwrap(), "reg.rd");
            for (e, key) in body.in_keys.iter().enumerate() {
                let v = builder
                    .build_load(f32t, gep(rt.ins[e], rd), "reg.in")
                    .unwrap()
                    .into_float_value();
                cache.insert(*key, v);
            }
            // A `tabreceive~` that runs before its `tabsend~` reads the sample the sender stored at the previous run.
            for (k, ring) in body.tab_rings.iter().enumerate() {
                let v = builder
                    .build_load(f32t, gep(rt.tab_rings[k], s), "reg.tr")
                    .unwrap()
                    .into_float_value();
                cache.insert(ring.key, v);
            }
            seed_fed(env, body, rt, s, &mut cache);
            let wr = wrap(builder.build_int_add(head, s, "reg.wr0").unwrap(), "reg.wr");
            let qrt = env.ctl.and_then(|c| c.queue.as_ref());
            for (p, tree) in body.trees.iter().enumerate() {
                let v = eval_node(
                    tree,
                    env.module,
                    builder,
                    env.fma_fn,
                    f32t,
                    i32t,
                    env.oscs,
                    env.lops,
                    env.noises,
                    &[],
                    qrt,
                    &mut cache,
                );
                let dst = gep(rt.outs[p], wr);
                let old = builder
                    .build_load(f32t, dst, "reg.acc")
                    .unwrap()
                    .into_float_value();
                let sum = builder.build_float_add(old, v, "reg.sum").unwrap();
                builder.build_store(dst, sum).unwrap();
            }
            // The `tabsend~` of each ring stores its input for the next run (Pd's `PD_BIGORSMALL` flush: 0).
            for (k, ring) in body.tab_rings.iter().enumerate() {
                let v = eval_node(
                    &ring.store,
                    env.module,
                    builder,
                    env.fma_fn,
                    f32t,
                    i32t,
                    env.oscs,
                    env.lops,
                    env.noises,
                    &[],
                    qrt,
                    &mut cache,
                );
                let v = tabsig::tabsend_flush(builder, i32t, v, &format!("reg.tsf{}", k));
                builder.build_store(gep(rt.tab_rings[k], s), v).unwrap();
            }
            let mut eval = |sig: &Signal| {
                eval_node(
                    sig,
                    env.module,
                    builder,
                    env.fma_fn,
                    f32t,
                    i32t,
                    env.oscs,
                    env.lops,
                    env.noises,
                    &[],
                    qrt,
                    &mut cache,
                )
            };
            store_cells(builder, i32t, body, qrt, s, &mut eval);
            let s_next = builder.build_int_add(s, c64(1), "reg.s.next").unwrap();
            builder.build_store(s_slot, s_next).unwrap();
            builder.build_unconditional_branch(check).unwrap();
            builder.position_at_end(send);
        }
    };
    // An up-sampling canvas with `N < R` runs `R / N` times in a row (Pd's `block_epilog` jumps back to the body,
    // `src/d_ugen.c:321-336`), run `k` over the ring words `k N .. k N + N - 1` and adding there (the inlet's read
    // head and the outlet's write head advance `N` a run, `src/g_io.c:145-161`, `:459-477`, `:634-636`).
    if body.runs > 1 {
        let runs = i32t.const_int(body.runs as u64, false);
        for_range(
            ctx,
            builder,
            func,
            "reg.run",
            i32t.const_zero(),
            runs,
            &mut |k| {
                let k = builder.build_int_z_extend(k, i64t, "reg.k").unwrap();
                let at = builder.build_int_mul(k, c64(n), "reg.at").unwrap();
                one_run(Some((at, at)));
            },
        );
    } else if pieces {
        // Owner run `j` (piece `i` of tick `t`, `j = 64 t / N' + i`) holds input samples `j N' ..` at ring words
        // `(j N') mod N` (the slot's 64 words of a tick, or the whole ring when `N <= 64`). A run is due at each owner
        // run whose piece starts at a multiple of the hop (`j mod (hop / N') = 0`, Pd's phase from the start of DSP):
        // after that piece's store it reads the newest `N` words (from the word after the piece, oldest first) and
        // adds its `N` outputs from the piece's word on, which each owner run reads and zeroes `N'` at a time
        // (`vinlet_doprolog`, `voutlet_perform`'s hop, `voutlet_doepilog`).
        debug_assert!(body.flag.is_none(), "a nested region has no switch~ flag");
        for_range(
            ctx,
            builder,
            func,
            "reg.grp",
            i32t.const_zero(),
            i32t.const_int(TICK / hop, false),
            &mut |g| {
                let g = builder.build_int_z_extend(g, i64t, "reg.g").unwrap();
                let start = builder.build_int_mul(g, c64(hop), "reg.gs").unwrap();
                let at0 = builder.build_int_add(off, start, "reg.ga0").unwrap();
                let at = builder
                    .build_int_unsigned_rem(at0, c64(n), "reg.ga")
                    .unwrap();
                let store = |from: u64, len: u64| {
                    let src = builder.build_int_add(start, c64(from), "reg.gsrc").unwrap();
                    let dst = builder.build_int_add(at, c64(from), "reg.gdst").unwrap();
                    for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
                        builder
                            .build_memcpy(
                                gep(rt.ins[e], dst),
                                4,
                                gep(*inp, src),
                                4,
                                i32t.const_int(len * 4, false),
                            )
                            .unwrap();
                    }
                };
                store(0, owner);
                let base0 = builder.build_int_add(at, c64(owner), "reg.gb0").unwrap();
                let base = builder
                    .build_int_unsigned_rem(base0, c64(n), "reg.gb")
                    .unwrap();
                one_run(Some((at, base)));
                if hop > owner {
                    store(owner, hop - owner);
                }
                let hb = i32t.const_int(hop * 4, false);
                for (p, o) in outs.iter().enumerate() {
                    let src = gep(rt.outs[p], at);
                    builder.build_memcpy(gep(*o, start), 4, src, 4, hb).unwrap();
                    builder
                        .build_memset(src, 4, ctx.i8_type().const_zero(), hb)
                        .unwrap();
                }
            },
        );
    } else if phased {
        let on = on.expect("a phased region has a flag");
        let mut run_at_0 = || one_run(Some((c64(0), c64(0))));
        emit_phased(env, body, rt, (ins, outs), (slot, on), &mut run_at_0);
    } else {
        one_run(None);
    }
    builder.build_unconditional_branch(after).unwrap();
    builder.position_at_end(after);
    if split {
        let rest = wrap(
            builder.build_int_add(off, c64(TICK), "reg.rest0").unwrap(),
            "reg.rest",
        );
        for (e, inp) in ins.iter().enumerate().take(rt.ins.len()) {
            builder
                .build_memcpy(
                    gep(rt.ins[e], rest),
                    4,
                    gep(*inp, c64(owner)),
                    4,
                    i32t.const_int((TICK - owner) * 4, false),
                )
                .unwrap();
        }
    }
    fed_copy(env, body, rt, ins, false);
    if up {
        decimate_outs(env, body, rt, outs, at);
        if !ring_up {
            return;
        }
    } else if pieces || phased {
        // Read group by group, or run of the owner by run, above.
    } else {
        // The tick's output: 64 samples of each ring at this tick's slot, read and zeroed.
        for (p, o) in outs.iter().enumerate() {
            let src = gep(rt.outs[p], off);
            builder.build_memcpy(*o, 4, src, 4, bytes).unwrap();
            builder
                .build_memset(src, 4, ctx.i8_type().const_zero(), bytes)
                .unwrap();
        }
    }
    let inc = builder.build_int_add(slot, c64(1), "reg.inc").unwrap();
    let wrapped = builder
        .build_int_compare(IntPredicate::EQ, inc, c64(slots), "reg.wrap")
        .unwrap();
    let nxt = builder
        .build_select(wrapped, c64(0), inc, "reg.nxt")
        .unwrap()
        .into_int_value();
    let nxt32 = builder.build_int_truncate(nxt, i32t, "reg.nxt32").unwrap();
    builder.build_store(rt.slot, nxt32).unwrap();
}

/// One tick of a nested region with a `switch~`'s flag ([`Body::phased`]), block `N` in an owner of block `N'`, stepped
/// one run of the owner at a time in Pd's own ring addressing. `slot` is the tick count `t` modulo `P = N / N'`, `on`
/// the flag, `run` one run of the body with its window and its add head at ring word 0.
///
/// Owner run `j = (64 / N') t + i` stores its `N'` input samples at word `((j - 1) mod P) N'` (`vinlet_dspprolog`'s
/// first write position and `vinlet_doprolog`, `src/g_io.c` 198-218, 242-277), runs the body when it is due, and
/// reads and zeroes `N'` output words at `(j mod P) N'` (`voutlet_doepilog`, 480-493); both ring steps happen whether
/// or not the region is on. An on after off sets the phase to `t mod P` (`block_float`, `src/d_ugen.c` 263-274); while
/// on it counts the owner's runs modulo `P`, the body due at 0 (`block_prolog`, 301-321). As a tick is `64 / N'` runs,
/// that phase agrees with `j mod P` only after some ons: after any other the run falls at a `j` with `j mod P` not 0,
/// and the words it reads in storage order from 0 are not the oldest first.
fn emit_phased<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    rt: &RegionRt<'ctx>,
    (ins, outs): (&[PointerValue<'ctx>], &[PointerValue<'ctx>]),
    (slot, on): (IntValue<'ctx>, IntValue<'ctx>),
    run: &mut dyn FnMut(),
) {
    let (ctx, b) = (env.ctx, env.builder);
    let (f32t, i32t, i64t) = (ctx.f32_type(), ctx.i32_type(), ctx.i64_type());
    let (n, owner) = (body.n as u64, body.owner as u64);
    let (c32, c64) = (|v| i32t.const_int(v, false), |v| i64t.const_int(v, false));
    let cell = rt.runs.expect("a phased region has a phase cell");
    let load = |name: &str| b.build_load(i32t, cell, name).unwrap().into_int_value();
    let select = |c, x: IntValue<'ctx>, y: IntValue<'ctx>, name: &str| {
        b.build_select(c, x, y, name).unwrap().into_int_value()
    };
    let last = load("reg.ph.last");
    let was = b
        .build_int_compare(IntPredicate::NE, last, c32(0), "reg.ph.was")
        .unwrap();
    let t = b.build_int_truncate(slot, i32t, "reg.ph.t").unwrap();
    let fresh = b.build_int_add(t, c32(1), "reg.ph.fresh").unwrap();
    let now = select(was, last, fresh, "reg.ph.cont");
    b.build_store(cell, select(on, now, c32(0), "reg.ph.now"))
        .unwrap();
    let tick = b.build_int_mul(slot, c64(TICK), "reg.ph.off").unwrap();
    let bytes = c32(owner * 4);
    let runs = c32(TICK / owner);
    for_range(ctx, b, env.func, "reg.own", c32(0), runs, &mut |i| {
        let i = b.build_int_z_extend(i, i64t, "reg.own.i64").unwrap();
        let at = b.build_int_mul(i, c64(owner), "reg.own.at").unwrap();
        let j = b.build_int_add(tick, at, "reg.own.j").unwrap();
        let rd = b.build_and(j, c64(n - 1), "reg.own.rd").unwrap();
        let wr = b.build_int_add(j, c64(n - owner), "reg.own.wr0").unwrap();
        let wr = b.build_and(wr, c64(n - 1), "reg.own.wr").unwrap();
        for (ring, inp) in rt.ins.iter().zip(ins) {
            let dst = elem(b, f32t, *ring, wr, "reg.own.in");
            let src = elem(b, f32t, *inp, at, "reg.own.src");
            b.build_memcpy(dst, 4, src, 4, bytes).unwrap();
        }
        // 0 while off, 1 + the phase while on: 1 is a due run.
        let ph = load("reg.ph");
        let due = b
            .build_int_compare(IntPredicate::EQ, ph, c32(1), "reg.own.due")
            .unwrap();
        let (go, done) = (
            ctx.append_basic_block(env.func, "reg.own.run"),
            ctx.append_basic_block(env.func, "reg.own.done"),
        );
        b.build_conditional_branch(due, go, done).unwrap();
        b.position_at_end(go);
        run();
        b.build_unconditional_branch(done).unwrap();
        b.position_at_end(done);
        let full = b
            .build_int_compare(IntPredicate::EQ, ph, c32(n / owner), "reg.ph.full")
            .unwrap();
        let next = b.build_int_add(ph, c32(1), "reg.ph.inc").unwrap();
        let next = select(full, c32(1), next, "reg.ph.next");
        b.build_store(cell, select(on, next, c32(0), "reg.ph.st"))
            .unwrap();
        for (ring, out) in rt.outs.iter().zip(outs) {
            let src = elem(b, f32t, *ring, rd, "reg.own.out");
            let dst = elem(b, f32t, *out, at, "reg.own.dst");
            b.build_memcpy(dst, 4, src, 4, bytes).unwrap();
            b.build_memset(src, 4, ctx.i8_type().const_zero(), bytes)
                .unwrap();
        }
    });
}

/// The stores of `body`'s [`TabStore`]s at window sample `s` (an int below `N`) of a run, in the run's last segment: each
/// sender's flushed input into its table's queue cells (`tabsig::tabsend_store`: point `s` while `s < min(N, points)`).
/// A sender the queue plan holds no cells for (its `tabread` not built on the queue) stores nothing.
fn store_cells<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    body: &Body,
    qrt: Option<&super::super::QueueRt<'ctx>>,
    s: IntValue<'ctx>,
    eval: &mut dyn FnMut(&Signal) -> inkwell::values::FloatValue<'ctx>,
) {
    for (k, (st, input)) in body.cell_stores.iter().enumerate() {
        let Some(buf) = tabsig::tabsend_cells(builder, qrt, st.sender, &st.table) else {
            continue;
        };
        let v = eval(input);
        let v = tabsig::tabsend_flush(builder, i32t, v, &format!("reg.tcf{}", k));
        tabsig::tabsend_store(
            builder,
            buf,
            s,
            v,
            st.table.data.len(),
            body.n,
            &format!("reg.tcs{}", k),
        );
    }
}

/// One run of a region whose canvas holds units, at the builder's position, which is left after it: per segment of the
/// inner cut a per-sample loop over the `N` samples of the window, then the segment's units over the whole `N`-word
/// vectors. `head` is the outlet rings' add head ([`RegionRt::runs`]), `base` the ring word of the window's first sample. A segment
/// seeds the memo as the patch's own segments do (`abi.rs` `emit_block_loop`): the `inlet~` rings, the outputs of the
/// units it reads, the taps; it stores the units' inputs and the taps a later segment reads; the last adds the outlets.
fn emit_cut<'ctx>(
    env: &TickEnv<'_, 'ctx>,
    body: &Body,
    plan: &UnitPlan,
    rt: &RegionRt<'ctx>,
    head: IntValue<'ctx>,
    base: IntValue<'ctx>,
) {
    let (ctx, builder, func) = (env.ctx, env.builder, env.func);
    let (f32t, i32t, i64t) = (ctx.f32_type(), ctx.i32_type(), ctx.i64_type());
    let n = body.n as u64;
    let words = n * body.runs as u64;
    let c64 = |v: u64| i64t.const_int(v, false);
    let wrap = |v: IntValue<'ctx>, name: &str| {
        let ge = builder
            .build_int_compare(IntPredicate::UGE, v, c64(words), "reg.ge")
            .unwrap();
        let sub = builder.build_int_sub(v, c64(words), "reg.sub").unwrap();
        builder
            .build_select(ge, sub, v, name)
            .unwrap()
            .into_int_value()
    };
    let qrt = env.ctl.and_then(|c| c.queue.as_ref());
    let nseg = plan.segs.len();
    for (s, sp) in plan.segs.iter().enumerate() {
        let last = s + 1 == nseg;
        for_range(
            ctx,
            builder,
            func,
            &format!("reg.seg{}", s),
            i32t.const_zero(),
            i32t.const_int(n, false),
            &mut |smp| {
                let s64 = builder.build_int_z_extend(smp, i64t, "reg.smp").unwrap();
                let mut cache: std::collections::HashMap<
                    MemoKey,
                    inkwell::values::FloatValue<'ctx>,
                > = std::collections::HashMap::new();
                if body.tabrecv {
                    seed_tabrecv(ctx, builder, s64, &mut cache);
                }
                seed_ctl(env, body, s64, &body.seg_ctl[s], &mut cache);
                let rd = wrap(
                    builder.build_int_add(base, s64, "reg.rd0").unwrap(),
                    "reg.rd",
                );
                for (e, key) in body.in_keys.iter().enumerate() {
                    let p = elem(builder, f32t, rt.ins[e], rd, "reg.inp");
                    cache.insert(*key, load_f(builder, f32t, p, "reg.in"));
                }
                for (key, buf) in &sp.unit_seeds {
                    let p = elem(builder, f32t, rt.unit_out[*buf], smp, "reg.uop");
                    cache.insert(*key, load_f(builder, f32t, p, "reg.uo"));
                }
                for (key, tap) in &sp.tap_seeds {
                    let p = elem(builder, f32t, rt.taps[*tap], smp, "reg.tapp");
                    cache.insert(*key, load_f(builder, f32t, p, "reg.tap"));
                }
                // A ring's word at the sample is the previous run's until the last segment stores this run's, after
                // every segment's reads of it.
                for (k, ring) in body.tab_rings.iter().enumerate() {
                    let p = elem(builder, f32t, rt.tab_rings[k], smp, "reg.trp");
                    cache.insert(ring.key, load_f(builder, f32t, p, "reg.tr"));
                }
                seed_fed(env, body, rt, s64, &mut cache);
                let mut eval = |sig: &Signal| {
                    eval_node(
                        sig,
                        env.module,
                        builder,
                        env.fma_fn,
                        f32t,
                        i32t,
                        env.oscs,
                        env.lops,
                        env.noises,
                        &[],
                        qrt,
                        &mut cache,
                    )
                };
                for (buf, sig) in &sp.feeds {
                    let v = eval(sig);
                    let p = elem(builder, f32t, rt.unit_in[*buf], smp, "reg.uip");
                    store_f(builder, p, v);
                }
                for (sig, tap) in &sp.tap_stores {
                    let v = eval(sig);
                    let p = elem(builder, f32t, rt.taps[*tap], smp, "reg.tsp");
                    store_f(builder, p, v);
                }
                if last {
                    let wr = wrap(
                        builder.build_int_add(head, s64, "reg.wr0").unwrap(),
                        "reg.wr",
                    );
                    for (p, tree) in body.trees.iter().enumerate() {
                        let v = eval(tree);
                        let dst = elem(builder, f32t, rt.outs[p], wr, "reg.outp");
                        let old = load_f(builder, f32t, dst, "reg.acc");
                        let sum = builder.build_float_add(old, v, "reg.sum").unwrap();
                        store_f(builder, dst, sum);
                    }
                    // The `tabsend~` of each ring stores its input for the next run (Pd's `PD_BIGORSMALL` flush: 0).
                    for (k, ring) in body.tab_rings.iter().enumerate() {
                        let v = eval(&ring.store);
                        let v = tabsig::tabsend_flush(builder, i32t, v, &format!("reg.tsf{}", k));
                        let p = elem(builder, f32t, rt.tab_rings[k], smp, "reg.tsr");
                        store_f(builder, p, v);
                    }
                    store_cells(builder, i32t, body, qrt, smp, &mut eval);
                }
            },
        );
        for &u in &sp.calls {
            let inst = &plan.units[u];
            let ins = &rt.unit_in[inst.in_base..inst.in_base + inst.class.n_in];
            let outs = &rt.unit_out[inst.out_base..inst.out_base + inst.class.n_out];
            let call = UnitCall {
                ctx,
                module: env.module,
                builder,
                float: inst.float,
                n: body.n,
                scratch: rt.scratch,
                ins,
                outs,
            };
            match inst.class.body {
                UnitBody::Emitted(kernel) => kernel(&call),
                UnitBody::Shift(s) => super::lrshift::lrshift_body(&call, s),
                _ => unreachable!("a reblocked canvas holds only emitted units"),
            }
        }
    }
}

#[cfg(test)]
#[path = "regionctl_tests.rs"]
mod regionctl_tests;

#[cfg(test)]
#[path = "tabsub_tests.rs"]
mod tabsub_tests;

#[cfg(test)]
#[path = "regionline_tests.rs"]
mod regionline_tests;

#[cfg(test)]
#[path = "regionsr_tests.rs"]
mod regionsr_tests;

#[cfg(test)]
#[path = "regionexpr_tests.rs"]
mod regionexpr_tests;

#[cfg(test)]
#[path = "regionfilt_tests.rs"]
mod regionfilt_tests;
