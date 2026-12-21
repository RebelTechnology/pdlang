//! Every node a diagnostic names is a box of the user's files, in the default text and in JSON: never a lowering node
//! number (`node 2097155`) or an hvcc library expansion's class (`@hv __tabwrite`). Each shape compiles a patch whose
//! refusal or warning names such a node: a send the lowering makes from a sub-patch message box's `;` part (the message
//! box), a node of hvcc's `tabwrite` expansion in an hvcc-mode `until` loop (the `tabwrite` box), and a warning listing
//! receives of other sub-patches than the box it is placed at (each box with its sub-patch).

use super::super::{run_io, tests::without_summary, tests::CWD};
use pdlang_front::diag::Diag;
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

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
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

/// Compile `file` of `d` with `flags`, from inside `d`: the exit code and standard error.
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
    (rc, without_summary(&String::from_utf8_lossy(&e)))
}

/// The internal names in `err`: each `node <digits>` and each `@hv __`.
fn internal_names(err: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in err.match_indices("node ") {
        let digits: String = err[i + 5..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let word = i > 0
            && err[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        if !digits.is_empty() && !word {
            out.push(format!("node {}", digits));
        }
    }
    out.extend(err.match_indices("@hv __").map(|(_, s)| s.to_string()));
    out
}

/// `file` compiled with `flags`, in text and in JSON, exits `rc` and names no internal node; its default text holds
/// each of `want`.
fn names_boxes(d: &Dir, flags: &[&str], file: &str, rc: u8, want: &[&str]) {
    for json in [false, true] {
        let mut f = flags.to_vec();
        if json {
            f.push("-fdiagnostics-format=json");
        }
        let (got, err) = compile(d, &f, file);
        assert_eq!(got, rc, "{:?}: {}", f, err);
        assert!(
            internal_names(&err).is_empty(),
            "{:?} names internal nodes {:?}:\n{}",
            f,
            internal_names(&err),
            err
        );
        for w in want.iter().filter(|_| !json) {
            assert!(err.contains(w), "{:?}: no {:?} in:\n{}", f, w, err);
        }
    }
}

/// A table that a `phasor~ -> tabread4~` reads, its `sinesum` and `normalize` sent by two message boxes' `;` parts
/// in `[pd init]` at load; the `sinesum`'s size is no power of two (Pd rounds it with a post), so the load-time fold
/// leaves it and the build is refused at that box.
const SUB_SEMI: &str = "#N canvas 0 50 450 300 12;\n#X obj 200 20 phasor~ 100;\n#X obj 200 60 tabread4~ tab1;\n\
#X obj 200 100 dac~;\n#N canvas 0 50 450 250 (subpatch) 0;\n#X array tab1 67 float 3;\n\
#X coords 0 1 67 -1 200 140 1;\n#X restore 30 200 graph;\n#N canvas 0 50 450 300 init 0;\n#X obj 30 20 loadbang;\n\
#X msg 30 50 \\; tab1 sinesum 63 1 0.5;\n#X msg 30 90 \\; tab1 normalize 1;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n\
#X restore 30 120 pd init;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// `[r pin] -> [t b b]`: `[8( -> [until]` counts `[f]` x `[+ 1]` into `[t b f] -> [random 2] -> [tabwrite tab2]`
/// (index from the `f`), the counter reset by `[0(`; a `tabread4~` reads the table. hvcc mode reads the table the
/// `tabwrite` writes from the queue's cells; an unconnected `[tab2(` message box names the table, so the reader is
/// refused, naming that box.
const UNTIL_LOOP: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 20 r pin;\n#X obj 30 50 t b b;\n#X msg 30 80 8;\n\
#X obj 30 110 until;\n#X obj 30 140 f;\n#X obj 70 140 + 1;\n#X obj 30 170 t b f;\n#X obj 30 200 random 2;\n\
#X obj 30 230 tabwrite tab2;\n#X msg 120 80 0;\n#X obj 200 20 phasor~ 100;\n#X obj 200 60 tabread4~ tab2;\n\
#X obj 200 100 dac~;\n#X obj 300 20 table tab2 8;\n#X msg 300 60 tab2;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 1 9 0;\n\
#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 5 0 4 1;\n\
#X connect 6 0 7 0;\n#X connect 6 1 8 1;\n#X connect 7 0 8 0;\n#X connect 9 0 4 1;\n#X connect 10 0 11 0;\n\
#X connect 11 0 12 0;\n#X connect 11 0 12 1;\n";

/// Eleven receives with an in-patch sender (`[r pin]` into eleven sends), eight in the root canvas, `rv9` in
/// `[pd a]`, `rv10` and `rv11` in `[pd b]`: with `--host-receive-all` the three past the host-receiver limit are
/// listed in one warning, placed at `rv9`'s box.
const RECEIVES: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 20 r pin;\n#X obj 30 60 s rv1;\n#X obj 70 60 s rv2;\n\
#X obj 110 60 s rv3;\n#X obj 150 60 s rv4;\n#X obj 190 60 s rv5;\n#X obj 230 60 s rv6;\n#X obj 270 60 s rv7;\n\
#X obj 310 60 s rv8;\n#X obj 350 60 s rv9;\n#X obj 390 60 s rv10;\n#X obj 430 60 s rv11;\n#X obj 30 100 r rv1;\n\
#X obj 70 100 r rv2;\n#X obj 110 100 r rv3;\n#X obj 150 100 r rv4;\n#X obj 190 100 r rv5;\n#X obj 230 100 r rv6;\n\
#X obj 270 100 r rv7;\n#X obj 310 100 r rv8;\n#X obj 30 140 print got;\n#N canvas 0 50 450 300 a 0;\n\
#X obj 30 20 r rv9;\n#X obj 30 60 print a;\n#X connect 0 0 1 0;\n#X restore 30 180 pd a;\n\
#N canvas 0 50 450 300 b 0;\n#X obj 30 20 r rv10;\n#X obj 90 20 r rv11;\n#X obj 30 60 print b;\n\
#X connect 0 0 2 0;\n#X connect 1 0 2 0;\n#X restore 30 220 pd b;\n#X obj 200 200 osc~ 440;\n#X obj 200 240 dac~;\n\
#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 0 0 4 0;\n#X connect 0 0 5 0;\n\
#X connect 0 0 6 0;\n#X connect 0 0 7 0;\n#X connect 0 0 8 0;\n#X connect 0 0 9 0;\n#X connect 0 0 10 0;\n\
#X connect 0 0 11 0;\n#X connect 12 0 20 0;\n#X connect 13 0 20 0;\n#X connect 14 0 20 0;\n#X connect 15 0 20 0;\n\
#X connect 16 0 20 0;\n#X connect 17 0 20 0;\n#X connect 18 0 20 0;\n#X connect 19 0 20 0;\n#X connect 23 0 24 0;\n";

#[test]
fn a_send_made_from_a_message_box_part_is_the_message_box() {
    let d = Dir::new("dnodes_semi");
    d.write("pdn_semi.pd", SUB_SEMI);
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        names_boxes(
            &d,
            &[mode],
            "pdn_semi.pd",
            super::super::EXIT_ERROR,
            &[
                "pdn_semi.pd:11:14: error: `msg` (object 1): a `sinesum` message sent to table `tab1`",
                "object 1 is [; tab1 sinesum 63 1 0.5] at canvas position (30, 50) in the sub-patch [pd init]",
            ],
        );
    }
}

#[test]
fn an_hvcc_library_node_is_its_instance_box() {
    let d = Dir::new("dnodes_until");
    d.write("pdn_until.pd", UNTIL_LOOP);
    names_boxes(
        &d,
        &["-fcompat=hvcc", "--host-receive-all"],
        "pdn_until.pd",
        super::super::EXIT_ERROR,
        &[
            "pdn_until.pd:13:15: error: `tabread4~` (object 11): ",
            "a message box names it (object 14)",
        ],
    );
}

#[test]
fn a_listed_box_of_another_canvas_says_its_sub_patch() {
    let d = Dir::new("dnodes_recv");
    d.write("pdn_recv.pd", RECEIVES);
    for mode in ["-fcompat=libpd", "-fcompat=pdlang", "-fcompat=hvcc"] {
        names_boxes(
            &d,
            &[mode, "--host-receive-all"],
            "pdn_recv.pd",
            0,
            &[
                "`r` (object 0) `rv9`, `r` (object 0 in the sub-patch [pd b]) `rv10`, \
               `r` (object 1 in the sub-patch [pd b]) `rv11`: receives with an in-patch sender",
            ],
        );
    }
}

#[test]
fn the_internal_name_scan_finds_node_numbers_and_library_classes() {
    assert_eq!(
        internal_names("`s` (node 2097155): x `@hv __floor` y subnode 3, object 4"),
        vec!["node 2097155".to_string(), "@hv __".to_string()]
    );
}

/// Two message boxes' `;` parts to table `t` at load, a `sinesum` (object 1) and a list (object 2); a `tabread4~`
/// reads it. The `sinesum` is refused at the send made of object 1's part.
const PART_METHOD: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 \\; t sinesum 8 1 0.5;\n\
#X msg 200 50 \\; t 0 1 2;\n#X obj 20 100 phasor~ 220;\n#X obj 20 130 *~ 5;\n#X obj 20 160 +~ 1;\n\
#X obj 20 190 tabread4~ t;\n#X obj 20 230 dac~;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array t 8 float 3;\n\
#A 0 0 0.7 1 0.7 0 -0.7 -1 -0.7;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 300 100 graph;\n#X connect 0 0 1 0;\n\
#X connect 0 0 2 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n\
#X connect 6 0 7 1;\n";

/// A `tabwrite` and an `array get` of one table, which a message box's `;` part (object 7) resizes at load: the
/// `array get` is refused, naming the send made of that part as a second writer.
const PART_WRITER: &str = "#N canvas 0 0 900 700 10;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
#X array prsc-tbl 8 float 1;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 20 20 graph;\n#X obj 20 50 loadbang;\n\
#X obj 20 80 t b b b b;\n#X msg 20 110 33 2;\n#X msg 20 140 77 6;\n#X obj 20 170 tabwrite prsc-tbl;\n\
#X msg 20 200 4;\n#X msg 20 230 \\; prsc-tbl resize \\$1;\n#X obj 20 260 array get prsc-tbl;\n\
#X obj 20 290 print pts;\n#X obj 20 320 osc~ 440;\n#X obj 20 350 dac~;\n#X connect 1 0 2 0;\n#X connect 2 3 3 0;\n\
#X connect 3 0 5 0;\n#X connect 2 2 4 0;\n#X connect 4 0 5 0;\n#X connect 2 1 6 0;\n#X connect 6 0 7 0;\n\
#X connect 2 0 8 0;\n#X connect 8 0 9 0;\n#X connect 10 0 11 0;\n#X connect 10 0 11 1;\n";

/// The send a refusal is about and the send it names as a writer, each made of a message box's `;` part, are that
/// message box, read from the refusal's fields: of the two boxes with a part to `t`, the one the send was made of.
#[test]
fn a_send_made_of_a_part_is_its_message_box_by_the_refusal_fields() {
    let d = Dir::new("dnodes_parts");
    d.write("pdn_method.pd", PART_METHOD);
    d.write("pdn_writer.pd", PART_WRITER);
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        names_boxes(
            &d,
            &[mode],
            "pdn_method.pd",
            super::super::EXIT_ERROR,
            &["pdn_method.pd:3:14: error: `msg` (object 1): a `sinesum` message sent to table `t`"],
        );
        names_boxes(
            &d,
            &[mode],
            "pdn_writer.pd",
            super::super::EXIT_ERROR,
            &["`array get` over table `prsc-tbl`: `msg` (object 7) may write it (a second writer"],
        );
    }
}

/// A text's leading `s` and a later `` `s` `` with no box are the message box the refusal lists them with
/// (`send_parts`), only a placed message box; with none listed the text is kept.
#[test]
fn a_send_part_is_the_message_box_its_field_lists() {
    let path = "pdn_fields.pd";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        PART_METHOD,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, PART_METHOD);
    let w = super::Where {
        file: path,
        tree: &tree,
        flat: true,
        places: &info.places,
    };
    let at = |text: &str, d: Diag| super::user_nodes_head(text, Some(&d), &w);
    let lead = "control: `s` (node 9): a `sinesum` message sent to table `t` is not lowered";
    let on = |m: usize| {
        Diag::from(lead)
            .at_node(NodeId::new(9), "s")
            .send_part_of(NodeId::new(9), NodeId::new(m))
    };
    assert_eq!(
        at(lead, on(1)),
        (
            "control: `msg` (node 1): a `sinesum` message sent to table `t` is not lowered"
                .to_string(),
            Some((1, "msg".to_string()))
        )
    );
    // The listed box, not the box a part of which the text's names fit.
    assert_eq!(at(lead, on(2)).1, Some((2, "msg".to_string())));
    // None listed, or a box that is no message box (the `phasor~`): kept.
    assert_eq!(
        at(lead, Diag::from(lead).at_node(NodeId::new(9), "s")),
        (lead.to_string(), None)
    );
    assert_eq!(at(lead, on(3)), (lead.to_string(), None));
    let later = "control: `tabread4~` (node 6): over table `t`: `s` (node 9) may write it";
    let listed = Diag::from(later)
        .at_node(NodeId::new(6), "tabread4~")
        .send_part_of(NodeId::new(9), NodeId::new(1));
    assert_eq!(
        at(later, listed).0,
        "control: `tabread4~` (node 6): over table `t`: `msg` (node 1) may write it"
    );
    assert_eq!(
        at(
            later,
            Diag::from(later).at_node(NodeId::new(6), "tabread4~")
        )
        .0,
        later
    );
}

/// An `osc~` in the root canvas and a `[pack f f]` in `[pd a]`.
const SUB_PACK: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 20 osc~ 440;\n#X obj 30 60 dac~;\n\
#N canvas 0 50 450 300 a 0;\n#X obj 30 20 pack f f;\n#X obj 30 60 print p;\n#X connect 0 0 1 0;\n\
#X restore 30 120 pd a;\n#X connect 0 0 1 0;\n";

/// A warning's box is read from its fields: a node of a library expansion is the user's box the expansion replaced
/// (`inside`), placed at that box in its sub-patch with its `(inside ...)` note dropped; a warning of a box's own
/// class set is placed at its box by its node, a warning with no class set at no box (no class read from its words).
#[test]
fn a_warnings_box_is_read_from_its_fields() {
    use pdlang_control::control::warn::{Warning, DROPPED_BOX};
    let path = "pdn_wsub.pd";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        SUB_PACK,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, SUB_PACK);
    let w = super::Where {
        file: path,
        tree: &tree,
        flat: false,
        places: &info.places,
    };
    let of = |class: &str| {
        *info
            .places
            .iter()
            .find(|(_, p)| p.class == class)
            .expect("a placed box")
            .0
    };
    let (pack, osc) = (of("pack"), of("osc~"));
    let made = pack + 40;
    assert!(!info.places.contains_key(&made));
    let expansion = Warning::of(
        DROPPED_BOX,
        Diag::from(format!("control: `@hv __pack` (node {}): a word", made))
            .at_node(NodeId::from_untyped(made), "@hv __pack")
            .inside_of(NodeId::from_untyped(pack), "pack"),
    );
    let d = super::from_warning(&expansion, &w, false);
    assert_eq!(d.message, "`pack` (object 0): a word");
    assert_eq!((d.file.as_str(), d.pos), (path, Some((5, 14))));
    assert!(
        d.notes.iter().any(|n| n.message.contains("[pd a]")),
        "{:?}",
        d.notes
    );
    // The box's own class set: the box its node is, with no word of the text read; with no class set, no box,
    // whatever class the text names the node with. An expansion's node, which no field makes the user's box, is
    // a box the compiler adds.
    let text = format!("control: `osc~` (node {}): a word", osc);
    let set =
        Warning::new(DROPPED_BOX, Some(NodeId::from_untyped(osc)), text.as_str()).about("osc~");
    let placed = super::from_warning(&set, &w, false);
    assert_eq!(
        (placed.message.as_str(), placed.pos),
        ("`osc~` (object 0): a word", Some((2, 14)))
    );
    let words = format!("control: a word of `osc~` (node {})", osc);
    let by_class =
        Warning::new(DROPPED_BOX, Some(NodeId::from_untyped(osc)), words.as_str()).about("osc~");
    assert_eq!(super::from_warning(&by_class, &w, false).pos, Some((2, 14)));
    let plain = super::from_warning(
        &Warning::new(DROPPED_BOX, Some(NodeId::from_untyped(osc)), text.as_str()),
        &w,
        false,
    );
    assert_eq!(
        (plain.message.as_str(), plain.pos),
        ("`osc~` (object 0): a word", None)
    );
    let unset = super::from_warning(
        &Warning::new(
            DROPPED_BOX,
            Some(NodeId::from_untyped(made)),
            expansion.text.as_str(),
        ),
        &w,
        false,
    );
    assert_eq!(
        (unset.message.as_str(), unset.pos),
        (
            "a box the compiler adds: a word (inside `pack`, object 0 in the sub-patch [pd a])",
            None
        )
    );
}

/// A load warning is placed by its place field: at that line and column of its file, its message the text after
/// the head, its record's sub-patch noted. A text that only starts like a head (`<file>:<line>:<col>: `), with no
/// place set, is not placed by it: the whole text is its message, at no line.
#[test]
fn a_load_warning_is_placed_by_its_field_never_by_its_texts_head() {
    use pdlang_control::control::warn::{Warning, DROPPED_CONNECTION};
    let path = "pdn_wload.pd";
    let (_, info) = pdlang_front::pdtree::load_patch_file_mode(
        path,
        SUB_PACK,
        pdlang_front::pdparse::CompatMode::Libpd,
    )
    .unwrap();
    let tree = pdlang_front::pdtree::PdFile::parse(path, SUB_PACK);
    let w = super::Where {
        file: path,
        tree: &tree,
        flat: false,
        places: &info.places,
    };
    // the `#X connect` of `[pd a]`, line 7
    let placed = Warning::in_file(DROPPED_CONNECTION, path, 7, 1, "a word: more");
    let d = super::from_warning(&placed, &w, false);
    assert_eq!(
        (d.file.as_str(), d.pos, d.message.as_str()),
        (path, Some((7, 1)), "a word: more")
    );
    assert_eq!(d.source_line.as_deref(), Some("#X connect 0 0 1 0;"));
    assert!(
        d.notes.iter().any(|n| n.message.contains("[pd a]")),
        "{:?}",
        d.notes
    );
    let shaped = Warning::new(DROPPED_CONNECTION, None, placed.text.as_str());
    let d = super::from_warning(&shaped, &w, false);
    assert_eq!(
        (d.file.as_str(), d.pos, d.message.as_str()),
        (path, None, "pdn_wload.pd:7:1: a word: more")
    );
    assert!(d.notes.is_empty(), "{:?}", d.notes);
}
