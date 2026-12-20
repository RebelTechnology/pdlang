use super::super::{load_patch_file_include, LoadError};
use crate::pdparse::{CompatMode, NodeKind, Patch};

const ST: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 savestate;\n#X obj 20 60 print S;\n\
                  #X connect 0 0 1 0;\n";

/// Loads `root` (with the abstraction `pss_st.pd` = [`ST`] beside it) in `mode`.
fn load(tag: &str, root: &str, mode: CompatMode) -> Result<Patch, LoadError> {
    load_with(tag, root, &[], mode)
}

/// [`load`], with the files `more` (name, text) beside `root` too.
fn load_with(
    tag: &str,
    root: &str,
    more: &[(&str, &str)],
    mode: CompatMode,
) -> Result<Patch, LoadError> {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdtree_saved_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pss_st.pd"), ST).unwrap();
    for (name, text) in more {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let p = dir.join("root.pd");
    std::fs::write(&p, root).unwrap();
    let r = load_patch_file_include(p.to_str().unwrap(), root, mode, &[]);
    let _ = std::fs::remove_dir_all(&dir);
    r.map(|r| r.0)
}

fn refusals(r: Result<Patch, LoadError>) -> String {
    match r {
        Err(LoadError::Refused(e)) => e
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        Err(e) => panic!("not a refusal: {e:?}"),
        Ok(_) => panic!("loaded"),
    }
}

fn savestate_bodies(p: &Patch) -> Vec<Vec<String>> {
    p.nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Object && n.name == "savestate")
        .map(|n| n.body.clone())
        .collect()
}

/// The records after an instance's box (another box between them) become its `savestate`'s body, each ended by
/// `;`, in both pd modes; a second instance with none gets none.
#[test]
fn saved_records_fill_the_instances_savestate_body() {
    let root =
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 pss_st;\n#X obj 10 40 t b;\n#A saved 1 2 3;\n\
                #A saved foo 4;\n#A saved;\n#X obj 10 70 pss_st;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = load("fill", root, mode).expect("loads");
        let want: Vec<String> = ["1", "2", "3", ";", "foo", "4", ";", ";"]
            .map(String::from)
            .to_vec();
        assert_eq!(savestate_bodies(&p), vec![want, Vec::new()], "{mode:?}");
    }
}

/// A `clone`'s `#A saved` records go to the instance its phase names: n-1 before any `#A set`, then each `#A set`'s
/// number truncated toward zero; a record while the phase is outside the instances is dropped, as `clone_saved`
/// drops it. In both pd modes.
#[test]
fn a_clones_saved_records_fill_its_instances_savestate_bodies() {
    let root = "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st 3;\n#A set 0;\n#A saved 5 a;\n\
                #A saved 6;\n#A set 5;\n#A saved 4;\n#A set -1;\n#A saved 8;\n#A set -0.5;\n#A saved 3;\n\
                #A set 1.7;\n#A saved 7;\n#A set 2;\n";
    let unset = "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st 3;\n#A saved 9 b;\n";
    let body = |s: &[&str]| s.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = load("clone", root, mode).expect("loads");
        assert_eq!(
            savestate_bodies(&p),
            vec![
                body(&["5", "a", ";", "6", ";", "3", ";"]),
                body(&["7", ";"]),
                Vec::new(),
            ],
            "{mode:?}"
        );
        let p = load("cloneunset", unset, mode).expect("loads");
        assert_eq!(
            savestate_bodies(&p),
            vec![Vec::new(), Vec::new(), body(&["9", "b", ";"])],
            "{mode:?}"
        );
    }
}

/// A clone's record for an instance after one for a later instance is refused by name: Pd sends them in file
/// order, the expansion in instance order.
#[test]
fn a_clones_record_for_an_earlier_instance_after_a_later_one_is_refused() {
    let root = "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st 3;\n#A set 1;\n#A saved 4;\n#A set 0;\n\
                #A saved 3;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let e = refusals(load("order", root, mode));
        assert!(
            e.contains(
                "`#A saved` record: it restores instance 0 of its `clone` after a record restored instance 1; \
                 Pd sends the records in file order, pdlang in instance order"
            ),
            "{mode:?}: {e}"
        );
    }
}

/// A saved clone inside an abstraction: its count read with that file's arguments, its records bound in that file.
#[test]
fn a_saved_clone_in_an_abstraction_reads_its_count_with_the_files_arguments() {
    let holder =
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st \\$1;\n#A set 1;\n#A saved x;\n\
                  #A set 4;\n#A saved y;\n";
    let root = "#N canvas 0 0 450 300 10;\n#X obj 10 10 pss_hold 5;\n#X obj 10 40 pss_hold 2;\n";
    let p = load_with(
        "cloneabs",
        root,
        &[("pss_hold.pd", holder)],
        CompatMode::Libpd,
    )
    .expect("loads");
    let x = vec!["x".to_string(), ";".to_string()];
    let y = vec!["y".to_string(), ";".to_string()];
    let none = Vec::new;
    assert_eq!(
        savestate_bodies(&p),
        vec![
            none(),
            x.clone(),
            none(),
            none(),
            y,
            // the second holder's clone has 2 instances: the phase 4 is past them, `y` dropped
            none(),
            x,
        ]
    );
}

/// A clone's `#A set` record of anything but a number is refused by name.
#[test]
fn a_clones_set_record_of_no_number_is_refused() {
    for (rec, what) in [
        ("#A set foo;", "(`foo` here)"),
        ("#A set;", "(no atom here)"),
    ] {
        let root = format!("#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st 2;\n{rec}\n");
        for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
            let e = refusals(load("setsym", &root, mode));
            assert!(
                e.contains(&format!(
                    "clone: an `#A set` record needs a number {what}: Pd posts \"bad arguments for message \
                     'set' to object 'clone'\" and keeps the phase"
                )),
                "{mode:?} {rec}: {e}"
            );
        }
    }
}

/// An `#A saved` record Pd does not send to an abstraction instance, or that holds a `$`, is refused by name.
#[test]
fn saved_records_pd_sends_elsewhere_are_refused() {
    let cases = [
        (
            "#N canvas 0 0 450 300 10;\n#A saved 1;\n#X obj 10 10 pss_st;\n",
            "`#A saved` record: no abstraction instance comes before it in its file",
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 pss_st;\n#X obj 10 40 text define t;\n#A saved 1;\n",
            "Pd sends it to a `text define` made after the last abstraction instance",
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 pss_st;\n#X obj 10 40 table tb 4;\n#A saved 1;\n",
            "Pd sends it to an array made after the last abstraction instance",
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 pss_st;\n#A saved \\$1;\n",
            "it holds a `$`",
        ),
        (
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone pss_st 2;\n#A set 0;\n#A saved a\\$1;\n",
            "it holds a `$`",
        ),
        // a `clone` with no argument is Pd's empty box, which binds nothing
        (
            "#N canvas 0 0 450 300 10;\n#X obj 10 10 clone;\n#A saved 1;\n",
            "no abstraction instance comes before it in its file",
        ),
    ];
    for (k, (root, want)) in cases.iter().enumerate() {
        let e = refusals(load(&format!("ref{k}"), root, CompatMode::Libpd));
        assert!(e.contains(want), "{root}: {e}");
        assert!(e.contains("so the record is refused"), "{e}");
    }
}

/// hvcc mode reads no `#A saved` record: the class stays refused later, by the class check.
#[test]
fn hvcc_mode_reads_no_saved_record() {
    let root = "#N canvas 0 0 450 300 10;\n#A saved 1;\n#X obj 10 10 pss_st;\n#A saved 2;\n";
    let p = load("hvcc", root, CompatMode::Hvcc).expect("loads");
    assert_eq!(savestate_bodies(&p), vec![Vec::<String>::new()]);
}
