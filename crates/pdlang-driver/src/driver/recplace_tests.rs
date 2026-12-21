//! The public driver on a diagnostic at a record hvcc does not read (`#X listbox`): in hvcc mode the lowering keeps
//! such a record as a node, and the diagnostic names it by its own class and number and is placed at the record
//! (`file:line:col`, the box note, the JSON `box`) as the pd modes place it; a box after it keeps its own name and
//! place. The pd modes' `dropped-box` / `display-chain` warnings at an atom box are placed at its record too.

use super::super::run_io;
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
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().to_string()
    }

    fn p(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }

    /// `pdlang <a> -c <name> -o o.o`: its exit code and its standard error with this directory's path dropped.
    fn drive(&self, a: &[&str], name: &str) -> (u8, String) {
        let mut args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
        args.extend(["-c".into(), self.p(name), "-o".into(), self.p("o.o")]);
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let rc = run_io(&args, &mut o, &mut e);
        let dir = format!("{}/", self.0.to_string_lossy());
        (rc, String::from_utf8_lossy(&e).replace(&dir, ""))
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `listbox` fed by `[r pin]` (object 1), then `[osc~ 440] -> [dac~]`.
const HLB: &str = "#N canvas 0 0 400 300 12;\n#X obj 20 20 r pin;\n#X listbox 20 60 10 0 0 0 - - \\$1 0;\n\
                   #X obj 220 20 osc~ 440;\n#X obj 220 60 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n";

/// A floatatom fed by `[r pin]` into a symbolatom, an unconnected listbox (object 3), `[osc~ 440] -> [dac~]`.
const HATOM: &str = "#N canvas 0 0 450 300 12;\n#X obj 20 20 r pin;\n#X floatatom 20 60 5 0 0 0 - - - 0;\n\
                     #X symbolatom 20 100 10 0 0 0 - - - 0;\n#X listbox 20 140 10 0 0 0 - - - 0;\n\
                     #X obj 200 20 osc~ 440;\n#X obj 200 60 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                     #X connect 4 0 5 0;\n";

/// [`HLB`] with a box hvcc mode refuses (object 3, `X`) after the listbox, fed by the `osc~`.
fn after(x: &str) -> String {
    format!(
        "#N canvas 0 0 400 300 12;\n#X obj 20 20 r pin;\n#X listbox 20 60 10 0 0 0 - - \\$1 0;\n\
         #X obj 220 20 osc~ 440;\n#X obj 220 60 {};\n#X obj 220 100 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 4 0;\n#X connect 2 0 3 0;\n",
        x
    )
}

/// The lines of `err` from the one starting with `head` through the next `count - 1`.
fn block(err: &str, head: &str, count: usize) -> Vec<String> {
    let lines: Vec<&str> = err.lines().collect();
    let i = lines
        .iter()
        .position(|l| l.starts_with(head))
        .unwrap_or_else(|| panic!("no line starting {:?} in:\n{}", head, err));
    lines[i..(i + count).min(lines.len())]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

const LB_BOX: &str = r#""box":{"object":1,"class":"listbox","text":"10 0 0 0 - - $1 0","x":20,"y":60,"canvas":[],"instances":[]}"#;

#[test]
fn an_unread_listbox_refusal_is_named_and_placed_at_the_record_in_hvcc_mode() {
    let d = Dir::new("recplace_hlb");
    d.write("hlb.pd", HLB);
    let hvcc_text =
        "`listbox` (object 1): the `#X listbox` record is not lowered by pdlang; hvcc rejects \
                     it too (\"Don't know how to parse line\") [class-not-lowered]";
    let libpd_text = "`listbox` (object 1): a `listbox` whose send name is its receive name or is not a plain \
                      symbol, with a connection to a port vanilla Pd does not give it (an outlet beside a send \
                      name, an inlet beside a receive name), or that nothing feeds while its output is used, is \
                      not lowered by pdlang [class-not-lowered]";
    for (mode, text) in [("-fcompat=hvcc", hvcc_text), ("-fcompat=libpd", libpd_text)] {
        let (rc, err) = d.drive(&[mode, "--host-receive-all"], "hlb.pd");
        assert_eq!(rc, 1, "{} {}", mode, err);
        assert_eq!(
            block(&err, "hlb.pd:3:18: error:", 4),
            [
                format!("hlb.pd:3:18: error: {}", text),
                "#X listbox 20 60 10 0 0 0 - - \\$1 0;".to_string(),
                "                 ^".to_string(),
                "hlb.pd:3:18: note: object 1 is a `listbox` box at canvas position (20, 60)"
                    .to_string(),
            ],
            "{}",
            mode
        );
        assert!(!err.contains("osc~"), "{} {}", mode, err);
        let (_, json) = d.drive(
            &[mode, "--host-receive-all", "-fdiagnostics-format=json"],
            "hlb.pd",
        );
        assert!(
            json.contains(
                r#"{"file":"hlb.pd","line":3,"column":18,"severity":"error","code":"class-not-lowered""#
            ),
            "{} {}",
            mode,
            json
        );
        assert!(
            json.contains(&format!(
                r#""notes":["object 1 is a `listbox` box at canvas position (20, 60)"],{}"#,
                LB_BOX
            )),
            "{} {}",
            mode,
            json
        );
    }
}

#[test]
fn a_dropped_atom_box_warning_is_placed_at_its_record_in_every_mode() {
    let d = Dir::new("recplace_hatom");
    d.write("hatom.pd", HATOM);
    let lb = "hatom.pd:5:19: warning: `listbox` (object 3): an unconnected, unnamed `#X listbox` record has no \
              effect without input: dropped [-Wdropped-box]";
    let lb_box = r#""notes":["object 3 is a `listbox` box at canvas position (20, 140)"],"box":{"object":3,"class":"listbox","text":"10 0 0 0 - - - 0","x":20,"y":140,"canvas":[],"instances":[]}"#;
    for mode in ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, err) = d.drive(&[mode], "hatom.pd");
        assert_eq!(rc, 0, "{} {}", mode, err);
        assert_eq!(
            block(&err, "hatom.pd:5:19: warning:", 4),
            [
                lb,
                "#X listbox 20 140 10 0 0 0 - - - 0;",
                "                  ^",
                "hatom.pd:5:19: note: object 3 is a `listbox` box at canvas position (20, 140)",
            ],
            "{}",
            mode
        );
        assert!(!err.contains("osc~"), "{} {}", mode, err);
        let (_, json) = d.drive(&[mode, "-fdiagnostics-format=json"], "hatom.pd");
        assert!(
            json.contains(
                r#"{"file":"hatom.pd","line":5,"column":19,"severity":"warning","code":"dropped-box""#
            ),
            "{} {}",
            mode,
            json
        );
        assert!(json.contains(lb_box), "{} {}", mode, json);
    }
    // The pd modes' `display-chain` warning at the symbolatom, at its record.
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (_, err) = d.drive(&[mode], "hatom.pd");
        assert_eq!(
            block(&err, "hatom.pd:4:22: warning:", 4),
            [
                "hatom.pd:4:22: warning: `symbolatom` (object 2): pdlang does not lower this box and its \
                 output reaches only display boxes (nothing audible, sent, written or printed): the chain of \
                 2 boxes is dropped [-Wdisplay-chain]",
                "#X symbolatom 20 100 10 0 0 0 - - - 0;",
                "                     ^",
                "hatom.pd:4:22: note: object 2 is a `symbolatom` box at canvas position (20, 100)",
            ],
            "{}",
            mode
        );
        let (_, json) = d.drive(&[mode, "-fdiagnostics-format=json"], "hatom.pd");
        assert!(
            json.contains(r#""box":{"object":2,"class":"symbolatom","text":"10 0 0 0 - - - 0","x":20,"y":100,"canvas":[],"instances":[]}"#),
            "{} {}",
            mode,
            json
        );
    }
}

#[test]
fn a_box_after_an_unread_record_is_named_and_placed_as_itself_in_hvcc_mode() {
    let d = Dir::new("recplace_after");
    d.write("s.pd", &after("sigmund~"));
    d.write("e.pd", &after("expr \\$f1 +"));
    let hv = ["-fcompat=hvcc", "--host-receive-all", "-ferror-limit=0"];
    let lb = [
        "s.pd:3:18: error: `listbox` (object 1): the `#X listbox` record is not lowered by pdlang; hvcc \
         rejects it too (\"Don't know how to parse line\") [class-not-lowered]",
        "#X listbox 20 60 10 0 0 0 - - \\$1 0;",
        "                 ^",
        "s.pd:3:18: note: object 1 is a `listbox` box at canvas position (20, 60)",
    ];
    // Both refusals listed, each at its own record.
    let (rc, err) = d.drive(&hv, "s.pd");
    assert_eq!(rc, 1, "{}", err);
    assert_eq!(block(&err, "s.pd:3:18: error:", 4), lb);
    assert_eq!(
        block(&err, "s.pd:5:15: error:", 4),
        [
            "s.pd:5:15: error: `sigmund~` (object 3): class `sigmund~` is not lowered by pdlang; hvcc rejects \
             it too (ERROR_UNKNOWN_OBJECT: Don't know how to parse object \"sigmund~\") [hvcc-unknown-class]",
            "#X obj 220 60 sigmund~;",
            "              ^",
            "s.pd:5:15: note: object 3 is [sigmund~] at canvas position (220, 60)",
        ]
    );
    let (_, json) = d.drive(&[&hv[..], &["-fdiagnostics-format=json"]].concat(), "s.pd");
    assert!(
        json.contains(r#""box":{"object":3,"class":"sigmund~","text":"sigmund~","x":220,"y":60,"canvas":[],"instances":[]}"#),
        "{}",
        json
    );
    // A refusal of the box itself, listed before the record's: not named by the box the next node number has
    // in hvcc's own numbering (`dac~`).
    let (rc, err) = d.drive(&hv, "e.pd");
    assert_eq!(rc, 1, "{}", err);
    assert_eq!(
        block(&err, "e.pd:5:26: error:", 4),
        [
            "e.pd:5:26: error: `expr` (object 3): expr: expected an operand, found the end of the box [refused]",
            "#X obj 220 60 expr \\$f1 +;",
            "                         ^",
            "e.pd:5:26: note: object 3 is [expr $f1 +] at canvas position (220, 60)",
        ]
    );
    assert!(!err.contains("dac~"), "{}", err);
    assert!(
        err.contains("e.pd:3:18: error: `listbox` (object 1):"),
        "{}",
        err
    );
}

#[test]
fn an_unread_scalar_is_placed_at_its_selector_in_hvcc_mode() {
    let d = Dir::new("recplace_scalar");
    d.write(
        "c.pd",
        "#N canvas 0 0 400 300 12;\n#X obj 20 20 r pin;\n#X scalar t 5 \\;;\n#X obj 220 20 osc~ 440;\n\
         #X obj 220 60 sigmund~;\n#X obj 220 100 dac~;\n#X connect 2 0 4 0;\n#X connect 2 0 3 0;\n",
    );
    let hv = ["-fcompat=hvcc", "--host-receive-all", "-ferror-limit=0"];
    let (rc, err) = d.drive(&hv, "c.pd");
    assert_eq!(rc, 1, "{}", err);
    assert_eq!(
        block(&err, "c.pd:3:4: error:", 4),
        [
            "c.pd:3:4: error: `scalar` (object 1): the `#X scalar` record is not lowered by pdlang; hvcc \
             rejects it too (\"Don't know how to parse line\") [class-not-lowered]",
            "#X scalar t 5 \\;;",
            "   ^",
            "c.pd:3:4: note: object 1 is an `#X scalar` record",
        ]
    );
    assert!(
        err.contains("c.pd:5:15: error: `sigmund~` (object 3):"),
        "{}",
        err
    );
    assert!(!err.contains("osc~"), "{}", err);
}
