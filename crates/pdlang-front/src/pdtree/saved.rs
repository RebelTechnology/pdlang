//! libpd / pdlang mode: the `#A saved` records of a file, read as Pd's `savestate` reads them.
//!
//! Pd binds `#A` to an abstraction instance once its file has been read (`canvas_popabstraction`, src/g_canvas.c
//! :1238-1247 at f009fd8d) and to an array (`#X array`, `array define`, `table`: `graph_array`), a `text define`, a
//! `scalar define` or a `clone` when one is created; a `[pd]`
//! sub-patch's `#X restore` binds nothing, and `binbuf_evalfile` clears the binding before it reads a file (and
//! puts it back after). An `#A saved <atoms>` record is then the instance canvas's `saved` method (`canvas_saved`,
//! src/g_readwrite.c:80-88): every `savestate` box of the canvas, and of its sub-patches that are not abstractions,
//! sends the atoms from its list outlet, while the parent file is read.
//!
//! [`Expander::saved_records`] reads which instance box each `#A saved` record of a file restores. The expansion
//! drops those records from the file's text and writes them again, in file order, as `#A saved` records after each
//! `savestate` box of the instance's own file ([`saved_text`]), where the flat parse makes them the box's body, each
//! record's atoms followed by a [`RECORD_END`] atom. The control layer replays them (`desugar::savestate`).
//!
//! A `clone` binds `#A` to itself (`clone_new`, src/g_clone.c:711-712): an `#A set f` record after it sets its phase
//! to `(int)f` with no bound check (`clone_set`, :320-324), and an `#A saved` record goes to instance `phase`'s canvas
//! when `0 <= phase < n` and is dropped otherwise (`clone_saved`, :360-367); the phase starts at `n-1` (:707). The
//! records are read here by the clone box and instance ([`Saved::by_clone`]), and the phase the last `#A set` leaves
//! is kept with the box ([`Saved::clone_phase`]), the start of its round-robin phase. An `#A set` of anything but a
//! number is refused by name (`clone_set` is an `A_FLOAT` method: Pd posts "bad arguments"), and so is a record for
//! an instance after one for a later instance: the expansion replays each instance's records in instance order, the
//! order Pd's own saves write them in, where Pd sends them in file order.
//!
//! A record bound to anything else, and one holding a `$` (Pd expands it against the arguments of the file that
//! holds the record), is refused by name. hvcc mode never comes here.

use super::{is_text_define_args, Expander, PdFile, Role};
use std::collections::{HashMap, HashSet};

/// The atom that ends each record in a `savestate` box's body.
pub const RECORD_END: &str = ";";

thread_local! {
    /// The records of the instance the expansion reads next: set just before its [`Expander::expand`] call, taken
    /// when the call starts (and after it returns, for an instance refused before its file was read).
    static NEXT: std::cell::RefCell<Vec<Vec<String>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The records the next instance's `savestate` boxes get.
pub(super) fn set_next(records: Vec<Vec<String>>) {
    NEXT.with(|n| *n.borrow_mut() = records);
}

/// The records [`set_next`] set, cleared.
pub(super) fn take_next() -> Vec<Vec<String>> {
    NEXT.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

/// The `#A saved` records of one file.
#[derive(Default)]
pub(super) struct Saved {
    /// By the record index of the instance box they restore: each record's atoms, as the file spells them.
    pub(super) by_box: HashMap<usize, Vec<Vec<String>>>,
    /// By the record index of a `clone` box and the number of one of its instances (0 to n-1): the records Pd
    /// sends to that instance, as `by_box`'s.
    pub(super) by_clone: HashMap<(usize, usize), Vec<Vec<String>>>,
    /// By the record index of a `clone` box followed by `#A set` records: the phase the last of them leaves.
    pub(super) clone_phase: HashMap<usize, i64>,
    /// The record indices of every `#A saved` record read here, and of a clone's `#A set` records (dropped from the
    /// file's text).
    pub(super) records: HashSet<usize>,
}

impl Saved {
    /// The records of the `clone` box of record `rec` for each of its `n` instances, in instance order, taken.
    pub(super) fn take_clone(&mut self, rec: usize, n: usize) -> Vec<Vec<Vec<String>>> {
        (0..n)
            .map(|j| self.by_clone.remove(&(rec, j)).unwrap_or_default())
            .collect()
    }
}

/// What `#A` names while a file is read.
#[derive(Clone, Copy)]
enum Bound {
    /// Nothing: the file's start.
    Nothing,
    /// The abstraction instance of this `#X obj` record.
    Instance(usize),
    /// The `clone` box of record `rec`, of `n` instances (0 for a box the expansion refuses), its phase `phase`.
    Clone { rec: usize, n: usize, phase: i64 },
    /// Another object, which has no `saved` method.
    Other(&'static str),
}

/// Is record `r` an `#A saved` record?
pub(super) fn is_saved_record(r: &super::Rec) -> bool {
    r.text(0) == Some("#A") && r.text(1) == Some("saved")
}

/// Is record `r` an `#A set` record?
fn is_set_record(r: &super::Rec) -> bool {
    r.text(0) == Some("#A") && r.text(1) == Some("set")
}

/// The phase `clone_set` stores for the atom `t`: the float Pd reads (a binary32) truncated toward zero, C's
/// `(int)`; `None` when `t` is not a float.
fn set_phase(t: &str) -> Option<i64> {
    crate::pdlex::pd_float_text(t).map(|v| (v as f32).trunc() as i64)
}

/// The records written after a `savestate` box of an instance whose parent file restores it with `records`.
pub(super) fn saved_text(records: &[Vec<String>]) -> String {
    records
        .iter()
        .map(|r| {
            let mut s = "#A saved".to_string();
            for a in r {
                s.push(' ');
                s.push_str(a);
            }
            s + ";\n"
        })
        .collect()
}

impl Expander {
    /// Does the class `class` of a box in a file of the dir `local` load an abstraction instance, as
    /// [`Expander::expand`] decides it?
    fn loads_instance(&self, local: &std::path::Path, class: &str) -> bool {
        class != "block~"
            && !crate::vanilla_classes::is_vanilla_class(class)
            && self.find(local, class).is_some()
    }

    /// The `#A saved` records of `f` (a file of the dir `local`, read with the arguments `vals`) by the instance
    /// box each restores (module doc); a record Pd sends elsewhere, or that holds a `$`, is refused with an error.
    pub(super) fn saved_records(
        &mut self,
        f: &PdFile,
        local: &std::path::Path,
        vals: &[String],
    ) -> Saved {
        let mut out = Saved::default();
        if !f
            .records
            .iter()
            .any(|r| is_saved_record(r) || is_set_record(r))
        {
            return out;
        }
        let src = f.src.as_bytes();
        let mut bound = Bound::Nothing;
        for (ri, r) in f.records.iter().enumerate() {
            match (r.text(0), r.text(1)) {
                (Some("#X"), Some("obj")) if r.role == Role::Plain && r.atoms.len() > 4 => {
                    let raw = r.atoms[4].raw(src).into_owned();
                    let class = super::resolve_obj_pd(&raw, vals, super::HvArg::No, true)
                        .ok()
                        .flatten()
                        .unwrap_or(raw)
                        .replace("\\ ", " ");
                    let define = matches!(r.text(5), None | Some("define" | "d"));
                    if self.loads_instance(local, &class) {
                        bound = Bound::Instance(ri);
                    } else if class == "text" && is_text_define_args(r.text(5)) {
                        bound = Bound::Other("a `text define`");
                    } else if (class == "array" && define) || class == "table" {
                        bound = Bound::Other("an array");
                    } else if class == "scalar" && define {
                        bound = Bound::Other("a `scalar define`");
                    } else if class == super::clone::CLASS {
                        // the box's arguments as the expansion reads them; Pd's empty clone binds nothing
                        let atoms: Vec<String> = r.atoms[5..]
                            .iter()
                            .map(|t| {
                                let raw = t.raw(src).into_owned();
                                super::resolve_obj_pd(&raw, vals, super::HvArg::No, true)
                                    .ok()
                                    .flatten()
                                    .unwrap_or(raw)
                            })
                            .collect();
                        let n = match super::clone::read(&atoms) {
                            Ok(super::clone::Read::Empty) => None,
                            Ok(super::clone::Read::Spec(s)) => Some(s.n),
                            Err(_) => Some(0),
                        };
                        if let Some(n) = n {
                            bound = Bound::Clone {
                                rec: ri,
                                n,
                                phase: n as i64 - 1,
                            };
                        }
                    }
                }
                (Some("#X"), Some("array")) => bound = Bound::Other("an array"),
                _ if is_set_record(r) && matches!(bound, Bound::Clone { .. }) => {
                    out.records.insert(ri);
                    let Bound::Clone { rec, phase, .. } = &mut bound else {
                        unreachable!("matched")
                    };
                    match r.text(2).and_then(set_phase) {
                        Some(p) => {
                            *phase = p;
                            out.clone_phase.insert(*rec, p);
                        }
                        None => self.err(
                            f,
                            r.start,
                            "saved-record",
                            format!(
                                "clone: an `#A set` record needs a number ({} here): Pd posts \"bad arguments \
                                 for message 'set' to object 'clone'\" and keeps the phase",
                                r.atoms
                                    .get(2)
                                    .map(|t| format!("`{}`", t.raw(src)))
                                    .unwrap_or_else(|| "no atom".to_string())
                            ),
                        ),
                    }
                }
                _ if is_saved_record(r) => {
                    out.records.insert(ri);
                    let atoms: Vec<String> = r.atoms[2..]
                        .iter()
                        .map(|t| t.raw(src).into_owned())
                        .collect();
                    let why = match bound {
                        Bound::Nothing => Some(
                            "no abstraction instance comes before it in its file (Pd posts \"#A: no such \
                             object\")"
                                .to_string(),
                        ),
                        Bound::Other(what) => Some(format!(
                            "Pd sends it to {what} made after the last abstraction instance, which has no \
                             `saved` method"
                        )),
                        Bound::Instance(_) | Bound::Clone { .. }
                            if atoms.iter().any(|a| a.contains('$')) =>
                        {
                            Some(
                                "it holds a `$`, which Pd expands against the arguments of the file holding \
                                 the record; pdlang does not model that"
                                    .to_string(),
                            )
                        }
                        Bound::Instance(_) | Bound::Clone { .. } => None,
                    };
                    match (why, bound) {
                        (Some(why), _) => self.err(
                            f,
                            r.start,
                            "saved-record",
                            format!("`#A saved` record: {why}, so the record is refused"),
                        ),
                        (None, Bound::Instance(b)) => out.by_box.entry(b).or_default().push(atoms),
                        // `clone_saved` drops a record while the phase is outside the instances, with no post
                        (None, Bound::Clone { rec, n, phase })
                            if (0..n as i64).contains(&phase) =>
                        {
                            let j = phase as usize;
                            let later = out
                                .by_clone
                                .keys()
                                .filter(|&&(c, k)| c == rec && k > j)
                                .map(|&(_, k)| k)
                                .max();
                            match later {
                                Some(k) => self.err(
                                    f,
                                    r.start,
                                    "saved-record",
                                    format!(
                                        "`#A saved` record: it restores instance {j} of its `clone` after a \
                                         record restored instance {k}; Pd sends the records in file order, \
                                         pdlang in instance order (the order Pd saves them in), so the record \
                                         is refused"
                                    ),
                                ),
                                None => out.by_clone.entry((rec, j)).or_default().push(atoms),
                            }
                        }
                        (None, _) => {}
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "savestate_tests.rs"]
mod savestate_tests;
