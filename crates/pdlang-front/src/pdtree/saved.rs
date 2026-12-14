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
//! record's atoms followed by a [`RECORD_END`] atom. The control layer replays them (`desugar::savestate`). A record
//! bound to anything else, and one holding a `$` (Pd expands it against the arguments of the file that holds the
//! record), is refused by name. hvcc mode never comes here.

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
    /// The record indices of every `#A saved` record read here (dropped from the file's text).
    pub(super) records: HashSet<usize>,
}

/// What `#A` names while a file is read.
#[derive(Clone, Copy)]
enum Bound {
    /// Nothing: the file's start.
    Nothing,
    /// The abstraction instance of this `#X obj` record.
    Instance(usize),
    /// Another object, which has no `saved` method.
    Other(&'static str),
}

/// Is record `r` an `#A saved` record?
pub(super) fn is_saved_record(r: &super::Rec) -> bool {
    r.text(0) == Some("#A") && r.text(1) == Some("saved")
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
        if !f.records.iter().any(is_saved_record) {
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
                    } else if class == "clone" {
                        bound = Bound::Other("a `clone`");
                    }
                }
                (Some("#X"), Some("array")) => bound = Bound::Other("an array"),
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
                        Bound::Instance(_) if atoms.iter().any(|a| a.contains('$')) => Some(
                            "it holds a `$`, which Pd expands against the arguments of the file holding the \
                             record; pdlang does not model that"
                                .to_string(),
                        ),
                        Bound::Instance(_) => None,
                    };
                    match (why, bound) {
                        (Some(why), _) => self.err(
                            f,
                            r.start,
                            "saved-record",
                            format!("`#A saved` record: {why}, so the record is refused"),
                        ),
                        (None, Bound::Instance(b)) => out.by_box.entry(b).or_default().push(atoms),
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
