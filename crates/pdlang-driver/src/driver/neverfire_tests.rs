//! The public driver on the chains that never send on a headless device and the display chains: in libpd / pdlang
//! mode a chain holding a box pdlang does not lower is dropped with its `never-fires` / `display-chain` warning, which
//! `-Werror=<name>` makes an error and `-Wno-<name>` silences; hvcc mode refuses the patch as it always did.

use super::super::{run_io, EXIT_ERROR};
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

/// A tone beside the chain: `osc~ 440` -> `*~ 0.1` -> both `dac~` channels (nodes 0-2).
const TONE: &str = "#N canvas 0 50 450 300 12;\n#X obj 150 20 osc~ 440;\n#X obj 150 60 *~ 0.1;\n\
                    #X obj 150 100 dac~;\n";
const TONE_EDGES: &str = "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

#[test]
fn never_fires_and_display_chain_take_the_w_options() {
    let d = Dir::new("neverfire");
    let hsl = d.write(
        "h.pd",
        &format!(
            "{}#X obj 20 20 hsl 128 15 0 127 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1;\n\
             #X obj 20 60 int;\n#X listbox 20 100 20 0 0 0 - - - 0;\n{}#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
            TONE, TONE_EDGES
        ),
    );
    let env = d.write(
        "e.pd",
        &format!(
            "{}#X obj 20 20 env~;\n#X floatatom 20 60 5 0 0 0 - - - 0;\n{}#X connect 1 0 3 0;\n#X connect 3 0 4 0;\n",
            TONE, TONE_EDGES
        ),
    );
    let o = d.p("x.o");
    for (pd, name, text) in [
        (&hsl, "never-fires", "the chain of 3 boxes is dropped"),
        (&env, "display-chain", "the box is dropped"),
    ] {
        for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o]);
            assert_eq!(rc, 0, "{} {}: {}", mode, name, err);
            assert!(
                err.contains(&format!("[-W{}]", name))
                    && err.replace("\n", " ").contains("warning: `"),
                "{} {}: {}",
                mode,
                name,
                err
            );
            // A long path splits the text over `note:` lines: the box count is in one of them.
            let words: String = err
                .lines()
                .filter_map(|l| {
                    l.split_once("note: ")
                        .or_else(|| l.split_once("warning: "))
                        .map(|(_, t)| t)
                })
                .collect::<Vec<_>>()
                .join(" ");
            assert!(words.contains(text), "{} {}: {}", mode, name, err);
            std::fs::remove_file(&o).unwrap();
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o, &format!("-Werror={}", name)]);
            assert_eq!(rc, EXIT_ERROR, "{} {}: {}", mode, name, err);
            assert!(
                err.contains(&format!("[-Werror,-W{}]", name)),
                "{} {}: {}",
                mode,
                name,
                err
            );
            assert!(!std::path::Path::new(&o).exists(), "{}", mode);
            let (rc, err) = drive(&[mode, "-c", pd, "-o", &o, &format!("-Wno-{}", name)]);
            assert_eq!((rc, err.as_str()), (0, ""), "{} {}", mode, name);
            std::fs::remove_file(&o).unwrap();
        }
        // hvcc mode: refused as before, no such warning.
        let (rc, err) = drive(&["-fcompat=hvcc", "-c", pd, "-o", &o]);
        assert_eq!(rc, EXIT_ERROR, "hvcc {}: {}", name, err);
        assert!(
            !err.contains(&format!("-W{}", name)),
            "hvcc {}: {}",
            name,
            err
        );
    }
}
