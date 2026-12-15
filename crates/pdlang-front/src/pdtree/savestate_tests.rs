use super::super::{load_patch_file_include, LoadError};
use crate::pdparse::{CompatMode, NodeKind, Patch};

const ST: &str = "#N canvas 0 0 450 300 10;\n#X obj 20 20 savestate;\n#X obj 20 60 print S;\n\
                  #X connect 0 0 1 0;\n";

/// Loads `root` (with the abstraction `pss_st.pd` = [`ST`] beside it) in `mode`.
fn load(tag: &str, root: &str, mode: CompatMode) -> Result<Patch, LoadError> {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("pdtree_saved_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pss_st.pd"), ST).unwrap();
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
