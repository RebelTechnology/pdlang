//! A pd-mode nameless `send` on the run-time queue whose name a timer's chain sets, the timer driven by a receive
//! that an in-patch `send` also feeds (symvals.rs `pd_send_switch`, `probe_send_names`): the probe generations
//! expand the switch only over the names its domain holds so far, so the send is not expanded into the receive that
//! drives it unless its cell can hold that receive's name (then the loop is real, and refused by name). The renders
//! against libpd are the `pnsq_*` rows of the compliance test suite (tests/cases/namelessq.mk).
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

/// `body` as `mode` loads it from a file (the load reads a message box's literal `$`, `\\\$0-q`, as Pd does).
fn pt(body: &str, mode: CompatMode) -> Patch {
    let base = std::env::var_os("SCRATCH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!(
        "pdlang_namelessq_{:?}_{:?}_{}",
        mode,
        std::thread::current().id(),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    let text = format!("{}{}", H, body);
    let path = d.join("main.pd");
    std::fs::write(&path, &text).expect("write");
    let (mut p, _) =
        crate::pdtree::load_patch_file_mode(&path.to_string_lossy(), &text, mode).expect("loads");
    let _ = std::fs::remove_dir_all(&d);
    p.compat = mode;
    p
}

fn queue(p: &Patch) -> QueuePlan {
    ControlPlan::build(&desugar_gui(p))
        .expect("lowers")
        .expect("engaged")
        .queue
        .expect("a run-time queue plan")
}

/// The plan's prints as `label: atoms` on its reference machine (48 kHz, `samples`), without times.
fn prints(q: &QueuePlan, samples: u64) -> Vec<String> {
    q.run(48000.0, samples)
        .into_iter()
        .map(|(_, label, atoms)| {
            let v: Vec<String> = atoms
                .iter()
                .map(|a| match a {
                    TVal::F(f) => format!("{}", f),
                    TVal::S(s) => s.clone(),
                    TVal::Bang => "bang".to_string(),
                })
                .collect();
            format!("{}: {}", label, v.join(" "))
        })
        .collect()
}

fn refusal(p: &Patch) -> String {
    match ControlPlan::build(&desugar_gui(p)) {
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// `[r pin] -> [metro 100] -> [symbol NAME( -> [t b s]` into a nameless `[s]` (node 4), `[r foo] -> [print bus]`,
/// `[loadbang] -> [1( -> [s pin]` and `osc~ -> dac~`.
fn timer_send(name: &str, mode: CompatMode) -> Patch {
    let body = format!(
        "#X obj 0 0 r pin;\n#X obj 0 0 metro 100;\n#X msg 0 0 symbol {};\n#X obj 0 0 t b s;\n#X obj 0 0 s;\n\
         #X obj 0 0 r foo;\n#X obj 0 0 print bus;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
         #X msg 0 0 1;\n#X obj 0 0 s pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
         #X connect 3 0 4 0;\n#X connect 3 1 4 1;\n#X connect 5 0 6 0;\n#X connect 7 0 8 0;\n#X connect 9 0 10 0;\n\
         #X connect 10 0 11 0;\n",
        name
    );
    pt(&body, mode)
}

#[test]
fn a_timer_driven_send_to_a_constant_name_builds_although_its_driver_has_an_in_patch_send() {
    for m in PD_MODES {
        let q = queue(&timer_send("foo", m));
        // ticks at 0, 100, ..., 1000 ms
        assert_eq!(prints(&q, 48_001), vec!["bus: bang"; 11], "{:?}", m);
    }
}

#[test]
fn a_dollar_zero_name_and_a_sel_on_it_build_too() {
    for m in PD_MODES {
        // `[r pin] -> [metro 100] -> [t b b]`: the right outlet makes the plain symbol `$0-q` (file text `\\\$0-q`)
        // and sends to it through the nameless `s`, the left tests it against a `sel`.
        let body = "#X obj 0 0 r pin;\n#X obj 0 0 metro 100;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol \\\\\\$0-q;\n\
                    #X obj 0 0 sel \\\\\\$0-q;\n#X obj 0 0 print selhit;\n#X obj 0 0 print selmiss;\n\
                    #X msg 0 0 symbol \\\\\\$0-q;\n#X obj 0 0 t b s;\n#X obj 0 0 s;\n#X obj 0 0 r \\\\\\$0-q;\n\
                    #X obj 0 0 print bus;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n\
                    #X msg 0 0 1;\n#X obj 0 0 s pin;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                    #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 4 1 6 0;\n\
                    #X connect 2 1 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 9 0;\n#X connect 8 1 9 1;\n\
                    #X connect 10 0 11 0;\n#X connect 12 0 13 0;\n#X connect 14 0 15 0;\n#X connect 15 0 16 0;\n";
        let got = prints(&queue(&pt(body, m)), 4_800 + 1);
        assert_eq!(
            got,
            ["bus: bang", "selhit: bang", "bus: bang", "selhit: bang"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_chain_of_nameless_sends_gets_each_names_domain_in_a_later_probe_round() {
    for m in PD_MODES {
        // metro -> `[t b b]`: the right outlet sends through s1 to `a`, whose receive stores `b` into s2's name; the
        // left bangs s2, whose `[r b]` prints. s2's name `b` is stored only in s1's case for `a`, which the probe
        // expands once s1's domain holds it, and s2's case for `b` a round later.
        let body = "#X obj 0 0 r pin;\n#X obj 0 0 metro 100;\n#X obj 0 0 t b b;\n#X msg 0 0 symbol a;\n\
                    #X obj 0 0 t b s;\n#X obj 0 0 s;\n#X obj 0 0 r a;\n#X msg 0 0 symbol b;\n#X obj 0 0 s;\n\
                    #X obj 0 0 r b;\n#X obj 0 0 print got;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n\
                    #X obj 0 0 loadbang;\n#X msg 0 0 1;\n#X obj 0 0 s pin;\n#X connect 0 0 1 0;\n\
                    #X connect 1 0 2 0;\n#X connect 2 1 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n\
                    #X connect 4 1 5 1;\n#X connect 6 0 7 0;\n#X connect 7 0 8 1;\n#X connect 2 0 8 0;\n\
                    #X connect 9 0 10 0;\n#X connect 11 0 12 0;\n#X connect 13 0 14 0;\n#X connect 14 0 15 0;\n";
        assert_eq!(
            prints(&queue(&pt(body, m)), 4_800 + 1),
            ["got: bang", "got: bang"],
            "{:?}",
            m
        );
    }
}

#[test]
fn a_send_whose_cell_holds_the_name_of_its_own_driver_stays_refused_by_name() {
    for m in PD_MODES {
        let e = refusal(&timer_send("pin", m));
        assert!(e.contains("(a synchronous message loop)"), "{:?}: {}", m, e);
        assert!(
            e.ends_with(&format!(
                "; the nameless `s` (node 4) {}: `pin`",
                PD_SEND_LOOP_NOTE
            )),
            "{:?}: {}",
            m,
            e
        );
    }
}
