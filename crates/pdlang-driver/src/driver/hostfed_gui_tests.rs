//! The public driver on the value GUIs fed by the host: a `tgl` / `bng` / `floatatom` whose receive name has no in-patch
//! sender compiles in every mode with no diagnostic, and a `symbolatom` / `listbox` receive nothing sends to is the
//! `host-symbol-receive` warning, which `-Werror=host-symbol-receive` makes an error and `-Wno-host-symbol-receive`
//! silences.

use super::super::{run_io, EXIT_ERROR};
use std::path::PathBuf;

const MODES3: [&str; 3] = ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"];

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
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn drive(a: &[&str]) -> (u8, String) {
    let args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&args, &mut o, &mut e);
    (rc, String::from_utf8_lossy(&e).to_string())
}

#[test]
fn a_value_gui_fed_by_the_host_compiles_in_every_mode() {
    let d = Dir::new("hostfed_gui");
    let tail =
        "#X obj 50 70 osc~;\n#X obj 50 110 *~ 0.1;\n#X obj 50 150 dac~;\n#X connect 0 0 1 0;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";
    for (name, gui) in [
        ("f.pd", "#X floatatom 50 30 5 0 0 0 - freq - 0;"),
        (
            "t.pd",
            "#X obj 50 30 tgl 15 0 empty freq empty 17 7 0 10 #fcfcfc #000000 #000000 0 1;",
        ),
        (
            "b.pd",
            "#X obj 50 30 bng 15 250 50 0 empty freq empty 17 7 0 10 #fcfcfc #000000 #000000;",
        ),
    ] {
        let pd = d.write(
            name,
            &format!("#N canvas 0 50 450 300 12;\n{}\n{}", gui, tail),
        );
        for mode in MODES3 {
            let (rc, err) = drive(&[mode, "-c", &pd, "-o", &d.p("o.o")]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", mode, name);
        }
    }
}

#[test]
fn an_unfed_symbol_box_receive_is_a_named_warning() {
    let d = Dir::new("hostsym_gui");
    let pd = d.write(
        "s.pd",
        "#N canvas 0 50 450 300 12;\n#X symbolatom 50 30 10 0 0 0 - name - 0;\n#X obj 50 60 print got;\n\
         #X obj 150 70 osc~ 440;\n#X obj 150 110 *~ 0.1;\n#X obj 150 150 dac~;\n#X connect 0 0 1 0;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n",
    );
    let o = d.p("s.o");
    for mode in MODES3 {
        let (rc, err) = drive(&[mode, "-c", &pd, "-o", &o]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        // An atom box is a `#X symbolatom` record, not an object: the warning names it by its ordinal. A long
        // path splits the text over `note:` lines.
        assert!(
            err.contains("warning: `symbolatom` (object 0): the receive name `name`")
                && err.contains("[-Whost-symbol-receive]"),
            "{}: {}",
            mode,
            err
        );
        std::fs::remove_file(&o).unwrap();
        let (rc, err) = drive(&[mode, "-c", &pd, "-o", &o, "-Werror=host-symbol-receive"]);
        assert_eq!(rc, EXIT_ERROR, "{}: {}", mode, err);
        assert!(
            err.contains("error: `symbolatom` (object 0)")
                && err.contains("[-Werror,-Whost-symbol-receive]"),
            "{}: {}",
            mode,
            err
        );
        assert!(!std::path::Path::new(&o).exists(), "{}", mode);
        let (rc, err) = drive(&[mode, "-c", &pd, "-o", &o, "-Wno-host-symbol-receive"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
    }
}
