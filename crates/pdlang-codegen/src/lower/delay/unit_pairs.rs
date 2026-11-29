//! The `delwrite~` / `delread~` pairs a block unit's cut tick cannot keep (docs/DESIGN-block-unit.md section 2.2,
//! "Ordering inside one tick").
//!
//! A cut tick runs every delay read in its first segment and every delay write in its last, so a read never sees a
//! sample the same tick writes. Pd's `delread~` does when its `delwrite~` is sorted before it (`x_zerodel` 0,
//! `src/d_delay.c:284-285`): its delay is then `R` samples, `R >= 0`, and a delay below one tick reads samples the
//! writer stored a few frames earlier in the same tick. A reader sorted before its writer has a delay of at least one
//! tick (`x_zerodel` is the block size, `:243-247`) and reads only earlier ticks, as does a delay of a tick or more.
//! So the cut changes what a reader reads exactly when the writer is sorted first and the delay is below a tick.
//!
//! The delay in samples depends on the run-time sample rate (`pdlang_init`), which the compiler does not know; it grows
//! with the rate, so the pair is judged at the lowest rate pdlang supports a delay at ([`UNIT_PAIR_SR_FLOOR_HZ`]).

use super::{pd_delay_samples, DelayPlan, Patch};

/// The lowest sample rate (Hz) a delay below one tick is judged at: a reader whose delay is at least a tick at this
/// rate is at least a tick at every rate above it.
pub(super) const UNIT_PAIR_SR_FLOOR_HZ: u32 = 8000;

/// The Pd tick, in samples.
const TICK: u64 = 64;

/// Refuse a patch with the block units `units` and a `delread~` the cut would make read the wrong tick: Pd sorts its
/// `delwrite~` first and the delay is below a tick at [`UNIT_PAIR_SR_FLOOR_HZ`]. The refusal names the reader, the
/// writer and the first unit.
pub(in crate::lower) fn refuse_split_delay_pairs(
    plan: &DelayPlan,
    patch: &Patch,
    units: &[usize],
) -> Result<(), String> {
    let Some(&unit) = units.first() else {
        return Ok(());
    };
    let name_of = |i: usize| patch.node(i).map_or("", |n| n.name.as_str());
    let mut used: Vec<usize> = plan.used.borrow().clone();
    used.sort_by_key(|&i| plan.readers[i].node);
    for i in used {
        let rd = &plan.readers[i];
        let Some(pd) = rd.pd else { continue };
        if !pd.writer_first {
            continue;
        }
        let tb = &plan.tables[rd.table];
        let samples = pd_delay_samples(UNIT_PAIR_SR_FLOOR_HZ as f32, pd.ms, tb.wms, true);
        if samples >= TICK {
            continue;
        }
        return Err(format!(
            "{} (node {}) reads {} (node {}) in the same tick: Pd runs the writer first, and the delay of {} ms is {} \
             samples at {} Hz, below one tick ({} samples); the block unit {} (node {}) cuts the tick and runs every \
             delay read before every delay write, so the read would miss the samples the writer stores in that tick \
             (a delay of at least one tick, or a reader Pd runs before its writer, is built)",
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
        ));
    }
    Ok(())
}
