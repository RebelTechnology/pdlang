//! Cycle 146 (w2-tabsig, D5 step 2b): the pd-mode `tabread~` / `tabread4~` scalar model (`tabsig_ref`, d_array.c as
//! libpd.a computes it: harness/evidence/tabsig-cycle146/perform.dis) against hand-computed values, with wrong variants
//! that must fail; Pd's table sizing and the read-only refusals.
use super::tabsig::*;
use super::*;

fn pp(text: &str) -> Patch {
    crate::pdparse::parse(text).expect("parses")
}
