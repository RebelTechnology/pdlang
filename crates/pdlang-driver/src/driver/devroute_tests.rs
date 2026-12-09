//! `pdlang dev route`: the line it prints for each route the control plan takes (`static`, `timed`, `queue`, `none`)
//! and for a refusal, and the embedding options `dev route` and `dev queue-diag` take as the render commands do (a
//! missing `--embed-file` is a usage error).

use std::path::PathBuf;

/// A fresh directory under `SCRATCH_DIR` (else the system temp dir), removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_devroute_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    /// Write `text` to `name` in the directory; its path.
    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// `dev route <pd> <extra...>`: the exit status and the line printed.
fn route(pd: &str, extra: &[&str]) -> (u8, Option<String>) {
    let mut a = vec!["pdlang", "dev", "route", pd];
    a.extend_from_slice(extra);
    crate::dev_route(&argv(&a), &[])
}

/// A loadbang message into an `osc~`: the static schedule.
const STATIC: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 440;\n#X obj 30 110 osc~;\n\
                      #X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                      #X connect 2 0 3 1;\n";

/// A loadbang `del` into a `print`, beside a lone `osc~`: the timed path.
const TIMED: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X obj 30 70 del 100;\n\
                     #X obj 30 110 print done;\n#X obj 200 30 osc~ 440;\n#X obj 200 110 dac~;\n#X connect 0 0 1 0;\n\
                     #X connect 1 0 2 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

/// An `[r pin]` into a `metro` counter driving an `osc~` frequency: the run-time queue (with `pin` exposed).
const QUEUE: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r pin;\n#X obj 30 70 metro 100;\n#X obj 30 110 f;\n\
                     #X obj 80 110 + 1;\n#X obj 30 150 * 100;\n#X obj 30 190 osc~;\n#X obj 30 230 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
                     #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n";

/// A loadbang into a `metro` counter driving an `osc~` frequency: the run-time queue, which takes the patch after the
/// static schedule refuses its `metro`.
const QUEUE_LB: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X obj 30 70 metro 100;\n\
                        #X obj 30 110 f;\n#X obj 80 110 + 1;\n#X obj 30 150 * 100;\n#X obj 30 190 osc~;\n\
                        #X obj 30 230 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                        #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                        #X connect 5 0 6 1;\n";

/// No control at all: no plan.
const NONE: &str =
    "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 70 dac~;\n#X connect 0 0 1 0;\n\
                    #X connect 0 0 1 1;\n";

/// A loadbang `[ft1 0.25(` into a lone `osc~ 440`: refused by every route.
const REFUSED: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 ft1 0.25;\n\
                       #X obj 30 110 osc~ 440;\n#X obj 30 150 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                       #X connect 2 0 3 0;\n#X connect 2 0 3 1;\n";

#[test]
fn dev_route_names_each_route_in_every_mode() {
    let d = Dir::new("routes");
    let cases = [
        ("static.pd", STATIC, "route: static"),
        ("timed.pd", TIMED, "route: timed"),
        // The exposed `[r pin]` goes to the queue first; the static schedule would keep it inert, with no plan.
        ("queue.pd", QUEUE, "route: queue\nstatic: none"),
        ("none.pd", NONE, "route: none"),
    ];
    for (name, text, want) in cases {
        let pd = d.write(name, text);
        for mode in ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"] {
            assert_eq!(
                route(&pd, &[mode, "--host-receive=pin"]),
                (0, Some(want.to_string())),
                "{} {}",
                name,
                mode
            );
        }
    }
}

#[test]
fn dev_route_names_the_static_refusal_the_queue_took_over() {
    let d = Dir::new("static");
    let pd = d.write("queue_lb.pd", QUEUE_LB);
    for mode in ["-fcompat=hvcc", "-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            route(&pd, &[mode]),
            (
                0,
                Some(
                    "route: queue\nstatic: refused: control: `metro` (node 1): a periodic / runtime-timed control \
                     object is outside the static loadbang schedule"
                        .to_string()
                )
            ),
            "{}",
            mode
        );
    }
}

#[test]
fn dev_route_without_the_receive_exposed_has_no_plan() {
    // The unexposed `[r pin]` never fires: it is removed, as the compile lowers it, and nothing else is control.
    let d = Dir::new("unexposed");
    let pd = d.write("queue.pd", QUEUE);
    assert_eq!(route(&pd, &[]), (0, Some("route: none".to_string())));
}

#[test]
fn dev_route_prints_the_plans_refusal_with_exit_15() {
    let d = Dir::new("refused");
    let pd = d.write("refused.pd", REFUSED);
    assert_eq!(
        route(&pd, &["-fcompat=hvcc"]),
        (
            15,
            Some(
                "route: refused: control: `msg` (node 1): symbol atom `ft1`: symbols other than `stop` are not \
                 supported by the static schedule"
                    .to_string()
            )
        )
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            route(&pd, &[mode]),
            (
                15,
                Some(
                    "route: refused: control: `route` (node 4): value computation is not modelled by the static \
                     loadbang schedule"
                        .to_string()
                )
            ),
            "{}",
            mode
        );
    }
}

#[test]
fn dev_route_usage_and_load_errors_print_no_route() {
    let d = Dir::new("usage");
    assert_eq!(
        crate::dev_route(&argv(&["pdlang", "dev", "route"]), &[]),
        (crate::EXIT_USAGE, None)
    );
    let missing = d.0.join("missing.pd").to_string_lossy().to_string();
    assert_eq!(route(&missing, &[]), (13, None));
    let pd = d.write("static.pd", STATIC);
    assert_eq!(route(&pd, &["-fcompat=frob"]), (crate::EXIT_USAGE, None));
}

#[test]
fn dev_route_and_queue_diag_take_the_embedding_options() {
    let d = Dir::new("embed");
    let pd = d.write("static.pd", STATIC);
    let file = d.write("a.wav", "");
    let missing = d.0.join("no_such.wav").to_string_lossy().to_string();
    let missing_flag = format!("--embed-file={}", missing);
    let file_flag = format!("--embed-file={}", file);
    for cmd in ["route", "queue-diag"] {
        // A missing file is the render commands' usage error.
        let a = argv(&["pdlang", "dev", cmd, &pd, &missing_flag]);
        assert_eq!(crate::run(&a), crate::EXIT_USAGE, "{}", cmd);
        // An existing file and the two flags are taken.
        for flag in [file_flag.as_str(), "-fembed-files", "-fno-embed-files"] {
            let a = argv(&["pdlang", "dev", cmd, &pd, flag]);
            assert_eq!(crate::run(&a), 0, "{} {}", cmd, flag);
        }
    }
    assert_eq!(
        route(&pd, &["-fembed-files"]),
        (0, Some("route: static".to_string()))
    );
}
