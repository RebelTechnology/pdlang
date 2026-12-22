//! A lowering error or warning on a box of a sub-patch or an abstraction, or on a root box of a patch with
//! sub-patches, is placed at the box: its file, line and column, the line echoed with a caret, and notes giving
//! the box text, its canvas position, its sub-patch path and the abstraction instances it is inside (an instance box
//! of a sub-patch with its sub-patch path); in JSON the same file, line, column and notes. A message or atom box is
//! placed in a flat root canvas too. A load diagnostic at a record of a sub-patch (a bad `#X connect`) names its
//! sub-patch, one in an abstraction's file the instances. A node with no box (one the lowering inserts) is not
//! placed and is named as a box the compiler adds.

use super::super::{run_io, tests::without_summary, tests::CWD, EXIT_ERROR};
use super::{from_lowering, render_text, Where};
use pdlang_front::ids::NodeId;
use std::path::PathBuf;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_driver_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Puts the working directory back when dropped (also when the test panics).
struct Cwd(PathBuf);

impl Drop for Cwd {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

/// Compile `file` of `d` with `flags`, from inside `d` (a diagnostic starts with the short name, so a long
/// scratch path does not push a line past the printer's limit): the exit code and standard error.
fn compile(d: &Dir, flags: &[&str], file: &str) -> (u8, String) {
    let mut args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
    args.extend(["-c", file, "-o", "o.o"].map(str::to_string));
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = {
        let _g = CWD.lock().unwrap_or_else(|e| e.into_inner());
        let _back = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&d.0).unwrap();
        run_io(&args, &mut o, &mut e)
    };
    // The count at the end is `allerrs_tests`'.
    (rc, without_summary(&String::from_utf8_lossy(&e)))
}

const MODES: [&str; 2] = ["-fcompat=libpd", "-fcompat=pdlang"];

/// Each pd mode gives `text` and the help line that hvcc mode builds the patch (a fed `[lop~ foo]`, which hvcc
/// builds), and refuses the patch; hvcc mode builds it; libpd mode's JSON is `json`.
fn refused_with(d: &Dir, file: &str, text: &str, json: &str) {
    let at = text.split(": error:").next().unwrap_or_default();
    let text = format!(
        "{}{}: help: this patch builds with -fcompat=hvcc\n",
        text, at
    );
    for mode in MODES {
        let (rc, err) = compile(d, &[mode], file);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert_eq!(err, text, "{}", mode);
    }
    let (rc, err) = compile(d, &["-fcompat=hvcc"], file);
    assert_eq!(rc, 0, "-fcompat=hvcc: {}", err);
    let (rc, err) = compile(d, &["-fcompat=libpd", "-fdiagnostics-format=json"], file);
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    let json = format!(
        "{},\"help\":[\"this patch builds with -fcompat=hvcc\"]}}]",
        json.strip_suffix("}]").unwrap_or(json)
    );
    assert_eq!(err.trim_end(), json);
}

/// `noise~ -> pd inner [inlet~ -> lop~ <arg> -> outlet~] -> dac~`, with `extra` boxes in the root canvas.
fn sub_patch(arg: &str, extra: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 120 20 noise~;\n#N canvas 0 0 450 300 inner 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 60 lop~ {arg};\n#X obj 20 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 30 80 pd inner;\n{extra}#X obj 30 160 dac~;\n#X connect 0 0 1 0;\n"
    )
}

#[test]
fn a_root_box_beside_a_sub_patch_is_placed_as_in_a_flat_root() {
    let d = Dir::new("place_root");
    d.write(
        "p_root.pd",
        &(sub_patch("100", "#X obj 30 120 hip~ bar;\n")
            + "#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"),
    );
    refused_with(
        &d,
        "p_root.pd",
        "p_root.pd:10:15: error: hip~ (object 2) cutoff arg is not a number [bad-argument]\n\
         #X obj 30 120 hip~ bar;\n              ^\n\
         p_root.pd:10:15: note: 'bar' is not a number; this argument must be a number\n\
         p_root.pd:10:15: note: object 2 is [hip~ bar] at canvas position (30, 120)\n",
        "[{\"file\":\"p_root.pd\",\"line\":10,\"column\":15,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"hip~ (object 2) cutoff arg is not a number\",\"notes\":[\"'bar' is not a number; this \
         argument must be a number\",\"object 2 is [hip~ bar] at canvas position (30, 120)\"],\"box\":{\"object\":2,\
         \"class\":\"hip~\",\"text\":\"hip~ bar\",\"x\":30,\"y\":120,\"canvas\":[],\"instances\":[]}}]",
    );
}

#[test]
fn a_sub_patch_box_is_placed_with_its_canvas_path() {
    let d = Dir::new("place_sub");
    d.write(
        "p_sub.pd",
        &(sub_patch("foo", "") + "#X connect 1 0 2 0;\n"),
    );
    refused_with(
        &d,
        "p_sub.pd",
        "p_sub.pd:5:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
         #X obj 20 60 lop~ foo;\n             ^\n\
         p_sub.pd:5:14: note: 'foo' is not a number; this argument must be a number\n\
         p_sub.pd:5:14: note: object 1 is [lop~ foo] at canvas position (20, 60) in the sub-patch [pd inner]\n",
        "[{\"file\":\"p_sub.pd\",\"line\":5,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
         argument must be a number\",\"object 1 is [lop~ foo] at canvas position (20, 60) in the sub-patch \
         [pd inner]\"],\"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ foo\",\"x\":20,\"y\":60,\
         \"canvas\":[\"pd inner\"],\"instances\":[]}}]",
    );
}

#[test]
fn a_box_two_sub_patches_deep_is_placed_with_both() {
    let d = Dir::new("place_deep");
    d.write(
        "p_deep.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 120 20 noise~;\n#N canvas 0 0 450 300 outer 0;\n#X obj 20 20 inlet~;\n\
         #N canvas 0 0 450 300 inner 0;\n#X obj 20 20 inlet~;\n#X obj 20 60 lop~ foo;\n#X obj 20 100 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 20 60 pd inner;\n#X obj 20 100 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 30 80 pd outer;\n#X obj 30 140 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    refused_with(
        &d,
        "p_deep.pd",
        "p_deep.pd:7:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
         #X obj 20 60 lop~ foo;\n             ^\n\
         p_deep.pd:7:14: note: 'foo' is not a number; this argument must be a number\n\
         p_deep.pd:7:14: note: object 1 is [lop~ foo] at canvas position (20, 60) in the sub-patch [pd outer] / \
         [pd inner]\n",
        "[{\"file\":\"p_deep.pd\",\"line\":7,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
         argument must be a number\",\"object 1 is [lop~ foo] at canvas position (20, 60) in the sub-patch \
         [pd outer] / [pd inner]\"],\"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ foo\",\"x\":20,\
         \"y\":60,\"canvas\":[\"pd outer\",\"pd inner\"],\"instances\":[]}}]",
    );
}

/// `inlet~ -> <box> -> outlet~`: an abstraction body.
fn body(boxtext: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 inlet~;\n#X obj 20 60 {boxtext};\n#X obj 20 100 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

/// `noise~ -> [<class>] -> dac~` in the root canvas.
fn main_of(class: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 120 20 noise~;\n#X obj 30 80 {class};\n#X obj 30 140 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
    )
}

#[test]
fn an_abstraction_box_is_placed_in_the_abstraction_file() {
    let d = Dir::new("place_abs");
    d.write("abs/main.pd", &main_of("pdg_a"));
    d.write("abs/pdg_a.pd", &body("lop~ foo"));
    refused_with(
        &d,
        "abs/main.pd",
        "abs/pdg_a.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
         #X obj 20 60 lop~ foo;\n             ^\n\
         abs/pdg_a.pd:3:14: note: 'foo' is not a number; this argument must be a number\n\
         abs/pdg_a.pd:3:14: note: object 1 is [lop~ foo] at canvas position (20, 60)\n\
         abs/pdg_a.pd:3:14: note: in the abstraction instance [pdg_a] at abs/main.pd:3:14\n",
        "[{\"file\":\"abs/pdg_a.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
         argument must be a number\",\"object 1 is [lop~ foo] at canvas position (20, 60)\",\"in the abstraction \
         instance [pdg_a] at abs/main.pd:3:14\"],\"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ foo\",\
         \"x\":20,\"y\":60,\"canvas\":[],\"instances\":[{\"file\":\"abs/main.pd\",\"line\":3,\"column\":14,\
         \"text\":\"pdg_a\",\"canvas\":[]}]}}]",
    );
}

/// The refused box is `lop~ $1` in `pdg_c`, an instance `[pdg_c foo]` inside `pdg_b`: the box as written, the
/// value the lowering refused, both instances from the root file down.
#[test]
fn a_nested_abstraction_box_is_placed_with_the_instance_chain() {
    let d = Dir::new("place_nest");
    d.write("nest/main.pd", &main_of("pdg_b"));
    d.write("nest/pdg_b.pd", &body("pdg_c foo"));
    d.write("nest/pdg_c.pd", &body("lop~ \\$1"));
    refused_with(
        &d,
        "nest/main.pd",
        "nest/pdg_c.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
         #X obj 20 60 lop~ \\$1;\n             ^\n\
         nest/pdg_c.pd:3:14: note: 'foo' is not a number; this argument must be a number\n\
         nest/pdg_c.pd:3:14: note: object 1 is [lop~ $1] at canvas position (20, 60)\n\
         nest/pdg_c.pd:3:14: note: in the abstraction instances [pdg_b] at nest/main.pd:3:14 / [pdg_c foo] at \
         nest/pdg_b.pd:3:14\n",
        "[{\"file\":\"nest/pdg_c.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
         argument must be a number\",\"object 1 is [lop~ $1] at canvas position (20, 60)\",\"in the abstraction \
         instances [pdg_b] at nest/main.pd:3:14 / [pdg_c foo] at nest/pdg_b.pd:3:14\"],\"box\":{\"object\":1,\
         \"class\":\"lop~\",\"text\":\"lop~ $1\",\"x\":20,\"y\":60,\"canvas\":[],\"instances\":[{\"file\":\
         \"nest/main.pd\",\"line\":3,\"column\":14,\"text\":\"pdg_b\",\"canvas\":[]},{\"file\":\"nest/pdg_b.pd\",\
         \"line\":3,\"column\":14,\"text\":\"pdg_c foo\",\"canvas\":[]}]}}]",
    );
}

/// hvcc mode's `unproven-signal-order` warning on an `s~` of a sub-patch: at the box, with its sub-patch path.
#[test]
fn a_warning_in_a_sub_patch_is_placed_at_its_box() {
    let d = Dir::new("place_warn");
    d.write(
        "w_order.pd",
        "#N canvas 0 0 450 300 10;\n#N canvas 0 0 450 300 sends 0;\n#X obj 10 10 osc~ 220;\n#X obj 10 40 s~ a;\n\
         #X obj 100 10 phasor~ 330;\n#X obj 100 40 s~ b;\n#X obj 10 70 r~ a;\n#X obj 100 70 r~ b;\n#X obj 10 100 +~;\n\
         #X obj 10 130 outlet~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 4 0 6 0;\n#X connect 5 0 6 1;\n\
         #X connect 6 0 7 0;\n#X restore 10 10 pd sends;\n#X obj 10 40 dac~;\n#X connect 0 0 1 0;\n",
    );
    let (rc, err) = compile(
        &d,
        &["-fcompat=hvcc", "-fdiagnostics-format=json"],
        "w_order.pd",
    );
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        err.trim_end(),
        "[{\"file\":\"w_order.pd\",\"line\":4,\"column\":14,\"severity\":\"warning\",\
         \"code\":\"unproven-signal-order\",\"message\":\"s~ (object 1): a sub-patch holds connected signal sends of \
         2 names, whose order in hvcc's schedule is not proven; pdlang assumes hvcc writes them in the order their \
         names first appear (`a` (object 1), then `b` (object 3)), so a signal receive's value may differ from \
         hvcc's by one block\",\"notes\":[\"object 1 is [s~ a] at canvas position (10, 40) in the sub-patch \
         [pd sends]\"],\"box\":{\"object\":1,\"class\":\"s~\",\"text\":\"s~ a\",\"x\":10,\"y\":40,\"canvas\":\
         [\"pd sends\"],\"instances\":[]}}]"
    );
}

/// A node the loader has no box for (a `sig~` the lowering inserts in front of a binop takes a free index) keeps
/// the unplaced form; a node whose box is of another class than the message names is not placed on that box.
#[test]
fn a_node_with_no_box_keeps_the_unplaced_form() {
    let d = Dir::new("place_none");
    let path = d.write(
        "p_sub.pd",
        &(sub_patch("foo", "") + "#X connect 1 0 2 0;\n"),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        &path,
        &text,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let base = pdlang_front::pdparse::SUB_BASE;
    // the sub-patch's `lop~` is placed; no box has the index one past the sub-patch's last box
    assert_eq!(
        info.places
            .get(&(NodeId::new(base + 1)))
            .map(|p| p.class.as_str()),
        Some("lop~")
    );
    assert!(!info.places.contains_key(&(NodeId::new(base + 3))));
    let tree = pdlang_front::pdtree::PdFile::parse(&path, &text);
    let w = Where {
        file: &path,
        tree: &tree,
        flat: false,
        places: &info.places,
    };
    // A node with no box is not placed and is named as one the compiler adds; a box of another class than the text
    // names is not placed at either (the text's own word is kept).
    for (msg, text) in [
        (
            format!("sig~ (node {}) has no source", base + 3),
            "sig~ (a box the compiler adds) has no source",
        ),
        (
            format!("sig~ (node {}) has no source", base + 1),
            "sig~ (object 1 in the sub-patch [pd inner]) has no source",
        ),
    ] {
        let x = from_lowering(&msg.as_str().into(), &w);
        assert_eq!(x.pos, None, "{}", msg);
        assert_eq!(
            render_text(&x),
            vec![format!("{}: error: {} [refused]", path, text)]
        );
    }
    // Placed at the sub-patch's `lop~`, a root box the message also names says its canvas: a bare `object 2` would
    // read as the sub-patch's third box.
    let x = from_lowering(
        &pdlang_front::diag::Diag::from(
            format!("lop~ (node {}) feeds `dac~` (node 2)", base + 1).as_str(),
        )
        .at_node(NodeId::new(base + 1), "lop~"),
        &w,
    );
    assert_eq!(x.pos, Some((5, 14)));
    assert_eq!(
        x.message,
        "lop~ (object 1) feeds `dac~` (object 2 in the root canvas)"
    );
}

/// `osc~ -> pd sub [inlet~ -> *~ 0.5 -> outlet~] -> dac~`, the sub-patch's `*~` also connected to a box 9 it does not
/// have.
const BAD_SUB_CONNECT: &str = "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 sub 0;\n\
                               #X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n\
                               #X connect 1 0 2 0;\n#X connect 1 0 9 0;\n#X restore 10 40 pd sub;\n#X obj 10 70 dac~;\n\
                               #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";

/// A bad `#X connect` of a sub-patch, the pd modes' warning and hvcc mode's error: at the record, with a note naming
/// its sub-patch, in text and JSON.
#[test]
fn a_bad_connection_in_a_sub_patch_names_its_sub_patch() {
    let d = Dir::new("place_badsub");
    d.write("p_badsub.pd", BAD_SUB_CONNECT);
    let what = "`#X connect 1 0 9 0`: destination object 9 does not exist (the sub-patch `sub` has 3 object(s))";
    let (rc, err) = compile(&d, &["-fcompat=libpd"], "p_badsub.pd");
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        err,
        format!(
            "p_badsub.pd:9:1: warning: {what}; the connection is dropped, as vanilla Pd drops it (\"connection \
             failed\") [-Wdropped-connection]\n#X connect 1 0 9 0;\n^\n\
             p_badsub.pd:9:1: note: in the sub-patch [pd sub]\n"
        )
    );
    let (_, err) = compile(
        &d,
        &["-fcompat=libpd", "-fdiagnostics-format=json"],
        "p_badsub.pd",
    );
    assert_eq!(
        err.trim_end(),
        format!(
            "[{{\"file\":\"p_badsub.pd\",\"line\":9,\"column\":1,\"severity\":\"warning\",\
             \"code\":\"dropped-connection\",\"message\":\"{what}; the connection is dropped, as vanilla Pd drops it \
             (\\\"connection failed\\\")\",\"notes\":[\"in the sub-patch [pd sub]\"]}}]"
        )
    );
    let (rc, err) = compile(&d, &["-fcompat=hvcc"], "p_badsub.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert_eq!(
        err,
        format!(
            "p_badsub.pd:9:1: error: {what}: hvcc refuses the patch [bad-connection]\n#X connect 1 0 9 0;\n^\n\
             p_badsub.pd:9:1: note: in the sub-patch [pd sub]\n\
             p_badsub.pd:9:1: help: this patch builds with -fcompat=libpd or -fcompat=pdlang\n"
        )
    );
}

/// A bad `#X connect` of an abstraction's file, a pd-mode warning: at the record of the abstraction's file, with a
/// note naming the instance; an abstraction with two instances (one in a sub-patch) names both.
#[test]
fn a_bad_connection_in_an_abstraction_names_its_instances() {
    let d = Dir::new("place_badabs");
    d.write(
        "babs/pbch_half.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 inlet~;\n#X obj 10 40 *~ 0.5;\n#X obj 10 70 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 7 0;\n",
    );
    d.write(
        "babs/p_one.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 pbch_half;\n#X obj 10 70 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write(
        "babs/p_two.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 pbch_half;\n#X obj 10 70 dac~;\n\
         #N canvas 0 0 450 300 two 0;\n#X obj 10 10 inlet~;\n#X obj 10 40 pbch_half;\n#X obj 10 70 outlet~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X restore 100 40 pd two;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 2 0;\n#X connect 0 0 3 0;\n#X connect 3 0 2 1;\n",
    );
    let warning = "babs/pbch_half.pd:7:1: warning: `#X connect 1 0 7 0`: destination object 7 does not exist (the \
                   patch has 3 object(s)); the connection is dropped, as vanilla Pd drops it (\"connection \
                   failed\") [-Wdropped-connection]\n#X connect 1 0 7 0;\n^\n";
    let (rc, err) = compile(&d, &["-fcompat=libpd"], "babs/p_one.pd");
    assert_eq!(rc, 0, "{}", err);
    assert_eq!(
        err,
        format!(
            "{warning}babs/pbch_half.pd:7:1: note: in the abstraction instance [pbch_half] at babs/p_one.pd:3:14\n"
        )
    );
    let (_, err) = compile(
        &d,
        &["-fcompat=libpd", "-fdiagnostics-format=json"],
        "babs/p_one.pd",
    );
    assert!(
        err.contains(
            "\"notes\":[\"in the abstraction instance [pbch_half] at babs/p_one.pd:3:14\"]"
        ),
        "{}",
        err
    );
    // The loader reads the file once per instance: each of its two warnings names both instances.
    let (rc, err) = compile(&d, &["-fcompat=libpd"], "babs/p_two.pd");
    assert_eq!(rc, 0, "{}", err);
    let both = format!(
        "{warning}babs/pbch_half.pd:7:1: note: in the abstraction instance [pbch_half] at babs/p_two.pd:3:14\n\
         babs/pbch_half.pd:7:1: note: in the abstraction instance [pbch_half] at babs/p_two.pd:7:14 in the \
         sub-patch [pd two]\n"
    );
    assert_eq!(err, format!("{both}{both}"));
}

/// An atom box refused in the pd modes (a listbox whose send name is no plain symbol, a receive feeding it) is placed at its record, in
/// a flat root canvas as in a sub-patch, and named by its record (its atoms are not a box text), in text and JSON.
#[test]
fn an_atom_box_is_placed_in_a_flat_root_and_in_a_sub_patch() {
    let d = Dir::new("place_atom");
    let root = "#N canvas 0 0 400 300 12;\n#X obj 20 20 r pin;\n#X listbox 20 60 10 0 0 0 - - \\$1 0;\n\
                #X obj 220 20 osc~ 440;\n#X obj 220 60 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";
    d.write("p_atroot.pd", root);
    d.write(
        "p_atsub.pd",
        "#N canvas 0 0 400 300 12;\n#X obj 220 20 osc~ 440;\n#X obj 220 60 dac~;\n#N canvas 0 0 450 300 inner 0;\n\
         #X obj 20 20 r pin;\n#X listbox 20 60 10 0 0 0 - - \\$1 0;\n#X connect 0 0 1 0;\n#X restore 30 80 pd inner;\n\
         #X connect 0 0 1 0;\n",
    );
    let why = "a `listbox` whose send name is its receive name or is not a plain symbol, with a connection to a port \
               vanilla Pd does not give it (an outlet beside a send name, an inlet beside a receive name), or that \
               nothing feeds while its output is used, is not lowered by pdlang";
    let error = format!("error: `listbox` (object 1): {why} [class-not-lowered]\n");
    let error = error + "#X listbox 20 60 10 0 0 0 - - \\$1 0;\n                 ^\n";
    for (file, line, sub, canvas) in [
        ("p_atroot.pd", 3, "", ""),
        (
            "p_atsub.pd",
            6,
            " in the sub-patch [pd inner]",
            "\"pd inner\"",
        ),
    ] {
        let (rc, err) = compile(&d, &["-fcompat=libpd", "--host-receive=pin"], file);
        assert_eq!(rc, EXIT_ERROR, "{}", err);
        // The `r pin` the refused run-time queue leaves inert is warned first (`-Wunsent-receive`).
        let at = err.find(&format!("{file}:{line}:18: error")).unwrap_or(0);
        assert!(err[..at].contains("[-Wunsent-receive]"), "{}", err);
        assert_eq!(
            err[at..],
            format!(
                "{file}:{line}:18: {error}\
                 {file}:{line}:18: note: object 1 is a `listbox` box at canvas position (20, 60){sub}\n"
            )
        );
        let (_, err) = compile(
            &d,
            &[
                "-fcompat=libpd",
                "--host-receive=pin",
                "-fdiagnostics-format=json",
            ],
            file,
        );
        let at = err
            .find(&format!("{{\"file\":\"{file}\",\"line\":{line},"))
            .unwrap_or(0);
        assert!(
            err[..at].starts_with('[') && err[..at].contains("\"code\":\"unsent-receive\""),
            "{}",
            err
        );
        assert_eq!(
            err[at..].trim_end(),
            format!(
                "{{\"file\":\"{file}\",\"line\":{line},\"column\":18,\"severity\":\"error\",\
                 \"code\":\"class-not-lowered\",\"message\":\"`listbox` (object 1): {why}\",\"notes\":[\"object \
                 1 is a `listbox` box at canvas position (20, 60){sub}\"],\"box\":{{\"object\":1,\
                 \"class\":\"listbox\",\"text\":\"10 0 0 0 - - $1 0\",\"x\":20,\"y\":60,\"canvas\":[{canvas}],\
                 \"instances\":[]}}}}]"
            )
        );
    }
}

/// An unknown class in a sub-patch, connected (an error) and unconnected (a dropped box's warning): the note names
/// its sub-patch path.
#[test]
fn an_unknown_class_in_a_sub_patch_names_its_sub_patch() {
    let d = Dir::new("place_unknown");
    d.write(
        "p_unk.pd",
        "#N canvas 0 0 450 300 10;\n#X obj 10 10 osc~ 440;\n#N canvas 0 0 450 300 sub 0;\n#X obj 10 10 inlet~;\n\
         #X obj 10 40 pqnosuch;\n#X obj 90 40 pqnosuch2;\n#X obj 10 70 outlet~;\n#X connect 0 0 1 0;\n\
         #X connect 1 0 3 0;\n#X restore 10 40 pd sub;\n#X obj 10 70 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    let (rc, err) = compile(&d, &["-fcompat=libpd"], "p_unk.pd");
    assert_eq!(rc, EXIT_ERROR, "{}", err);
    assert!(
        err.contains(
            "p_unk.pd:5:14: note: object 1 at canvas position (10, 40) in the sub-patch [pd sub]\n"
        ),
        "{}",
        err
    );
    assert!(
        err.contains(
            "p_unk.pd:6:14: note: object 2 at canvas position (90, 40) in the sub-patch [pd sub]\n"
        ),
        "{}",
        err
    );
}

/// The refused box is in `pdg_e`, an instance `[pdg_e foo]` in the sub-patch `[pd deep]` of `pdg_d`: the instance
/// chain names that sub-patch after the instance's position.
#[test]
fn an_instance_in_a_sub_patch_of_an_abstraction_names_the_sub_patch() {
    let d = Dir::new("place_nestsub");
    d.write("nsub/main.pd", &main_of("pdg_d"));
    d.write(
        "nsub/pdg_d.pd",
        "#N canvas 0 0 450 300 12;\n#X obj 20 20 inlet~;\n#N canvas 0 0 450 300 deep 0;\n#X obj 20 20 inlet~;\n\
         #X obj 20 60 pdg_e foo;\n#X obj 20 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
         #X restore 20 60 pd deep;\n#X obj 20 100 outlet~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    );
    d.write("nsub/pdg_e.pd", &body("lop~ \\$1"));
    refused_with(
        &d,
        "nsub/main.pd",
        "nsub/pdg_e.pd:3:14: error: lop~ (object 1) cutoff arg is not a number [bad-argument]\n\
         #X obj 20 60 lop~ \\$1;\n             ^\n\
         nsub/pdg_e.pd:3:14: note: 'foo' is not a number; this argument must be a number\n\
         nsub/pdg_e.pd:3:14: note: object 1 is [lop~ $1] at canvas position (20, 60)\n\
         nsub/pdg_e.pd:3:14: note: in the abstraction instances [pdg_d] at nsub/main.pd:3:14 / [pdg_e foo] at \
         nsub/pdg_d.pd:5:14 in the sub-patch [pd deep]\n",
        "[{\"file\":\"nsub/pdg_e.pd\",\"line\":3,\"column\":14,\"severity\":\"error\",\"code\":\"bad-argument\",\
         \"message\":\"lop~ (object 1) cutoff arg is not a number\",\"notes\":[\"'foo' is not a number; this \
         argument must be a number\",\"object 1 is [lop~ $1] at canvas position (20, 60)\",\"in the abstraction \
         instances [pdg_d] at nsub/main.pd:3:14 / [pdg_e foo] at nsub/pdg_d.pd:5:14 in the sub-patch \
         [pd deep]\"],\"box\":{\"object\":1,\"class\":\"lop~\",\"text\":\"lop~ $1\",\"x\":20,\"y\":60,\"canvas\":[],\
         \"instances\":[{\"file\":\"nsub/main.pd\",\"line\":3,\"column\":14,\"text\":\"pdg_d\",\"canvas\":[]},\
         {\"file\":\"nsub/pdg_d.pd\",\"line\":5,\"column\":14,\"text\":\"pdg_e foo\",\"canvas\":[\"pd deep\"]}]}}]",
    );
}
