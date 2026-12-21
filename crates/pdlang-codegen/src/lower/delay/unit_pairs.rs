//! The `delwrite~` / `delread~` pairs a block unit's cut tick splits (docs/DESIGN-block-unit.md section 2.2,
//! "Ordering inside one tick").
//!
//! A cut tick runs every delay read in its first segment and, unless the line is written there, every delay write in
//! its last, so a read never sees a sample the same tick writes. Pd's `delread~` does when its `delwrite~` is sorted
//! before it (`x_zerodel` 0, `src/d_delay.c:284-285`): its delay is then `R` samples, `R >= 0`, and a delay below one
//! tick reads samples the writer stored a few frames earlier in the same tick. A reader sorted before its writer has a
//! delay of at least one tick (`x_zerodel` is the block size, `:243-247`) and reads only earlier ticks, as does a delay
//! of a tick or more. So the cut changes what a reader reads exactly when the writer is sorted first and the delay is
//! below a tick: such a line is written in the first segment, beside its reads, when its `delwrite~` input reads no
//! unit output (`unit::plan_lines`), and refused otherwise.
//!
//! The delay in samples depends on the run-time sample rate (`pdlang_init`), which the compiler does not know; it grows
//! with the rate, so the pair is judged at the lowest rate pdlang supports a delay at ([`UNIT_PAIR_SR_FLOOR_HZ`]).

use super::{pd_delay_samples, DelayPlan, Patch};
use pdlang_front::diag;
use pdlang_front::diag::Diag;
use pdlang_front::ids::NodeId;

/// The lowest sample rate (Hz) a delay below one tick is judged at: a reader whose delay is at least a tick at this
/// rate is at least a tick at every rate above it.
pub(super) const UNIT_PAIR_SR_FLOOR_HZ: u32 = 8000;

/// The Pd tick, in samples.
const TICK: u64 = 64;

/// The used readers that read their line in the same tick (Pd sorts the `delwrite~` first and the delay is below a
/// tick at [`UNIT_PAIR_SR_FLOOR_HZ`]): `(DelayPlan::readers index, the delay in samples there)`, by reader node.
fn same_tick_readers(plan: &DelayPlan) -> Vec<(usize, u64)> {
    let mut used: Vec<usize> = plan.used.borrow().clone();
    used.sort_by_key(|&i| plan.readers[i].node);
    used.into_iter()
        .filter_map(|i| {
            let rd = &plan.readers[i];
            let pd = rd.pd?;
            if !pd.writer_first {
                return None;
            }
            let tb = &plan.tables[rd.table];
            let samples = pd_delay_samples(UNIT_PAIR_SR_FLOOR_HZ as f32, pd.ms, tb.wms, true);
            (samples < TICK).then_some((i, samples))
        })
        .collect()
}

/// The `DelayPlan::tables` indices of the lines a same-tick reader reads (a cut tick must write them beside it).
pub(in crate::lower) fn same_tick_tables(plan: &DelayPlan) -> Vec<usize> {
    let mut t: Vec<usize> = same_tick_readers(plan)
        .into_iter()
        .map(|(i, _)| plan.readers[i].table)
        .collect();
    t.sort_unstable();
    t.dedup();
    t
}

/// Refuse a patch with the block units `units` and a `delread~` the cut would make read the wrong tick: Pd sorts its
/// `delwrite~` first, the delay is below a tick at [`UNIT_PAIR_SR_FLOOR_HZ`], and `last(table)` is `Some(why)`: the
/// line (a `DelayPlan::tables` index) is written in the tick's last segment, `why` the reason (empty: none given). The
/// refusal names the reader, the writer and the first unit.
pub(in crate::lower) fn refuse_split_delay_pairs(
    plan: &DelayPlan,
    patch: &Patch,
    units: &[usize],
    last: impl Fn(usize) -> Option<String>,
) -> Result<(), Diag> {
    let Some(&unit) = units.first() else {
        return Ok(());
    };
    let name_of = |i: usize| {
        patch
            .node(NodeId::from_untyped(i))
            .map_or("", |n| n.name.as_str())
    };
    for (i, samples) in same_tick_readers(plan) {
        let rd = &plan.readers[i];
        let Some(why) = last(rd.table) else { continue };
        let Some(pd) = rd.pd else { continue };
        let tb = &plan.tables[rd.table];
        let why = if why.is_empty() {
            String::new()
        } else {
            format!("; {}", why)
        };
        return Err(diag!(
            "{} (node {}) reads {} (node {}) in the same tick: Pd runs the writer first, and the delay of {} ms is {} \
             samples at {} Hz, below one tick ({} samples); the block unit {} (node {}) cuts the tick and runs every \
             delay read before every delay write, so the read would miss the samples the writer stores in that tick \
             (a delay of at least one tick, or a reader Pd runs before its writer, is built){}",
            name_of(rd.node),
            rd.node,
            name_of(tb.writer),
            tb.writer,
            pd.ms,
            samples,
            UNIT_PAIR_SR_FLOOR_HZ,
            TICK,
            name_of(unit),
            unit,
            why,
        ).at_node(NodeId::from_untyped(rd.node), name_of(rd.node)));
    }
    Ok(())
}
