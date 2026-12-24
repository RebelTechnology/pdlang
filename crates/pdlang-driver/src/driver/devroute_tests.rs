//! `pdlang dev route`: the line it prints for each route the control plan takes (`static`, `timed`, `queue`, `none`)
//! and for a refusal, and the embedding and `--ext-path` options `dev route` and `dev queue-diag` take as the render
//! commands do (a missing `--embed-file` or `--ext-path` directory is a usage error).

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
    // The pd modes report the first build's refusal of the hidden `route`; the build modelling the lifted classes
    // gets past it and refuses the `ft1` message, as hvcc mode does.
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            route(&pd, &[mode]),
            (
                15,
                Some(
                    "route: refused: control: `route` (node 4): value computation is not modelled by the static \
                     loadbang schedule\nlift: refused: control: `msg` (node 1): symbol atom `ft1`: symbols other \
                     than `stop` are not supported by the static schedule"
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

/// `crates/pdlang-control/testdata/extpath/descriptors`, the dir holding `byogain~.desc`.
fn byo_descriptors() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/pdlang-control/testdata/extpath/descriptors")
        .to_string_lossy()
        .to_string()
}

/// `dev queue-diag <pd> <extra...>`'s verdict, or the exit status of a usage or load error.
fn queue_diag(pd: &str, extra: &[&str]) -> Result<Result<String, String>, u8> {
    let mut a = vec!["pdlang", "dev", "queue-diag", pd];
    a.extend_from_slice(extra);
    let o = crate::diag_opts(&argv(&a), "queue-diag", " [--all]")?;
    let patch = crate::diag_patch(&o, &[])?;
    Ok(crate::queue_verdict(
        &patch,
        o.exposed,
        o.text_line_cap,
        o.pool_cap,
        o.host_atoms,
        o.host_opts,
    ))
}

/// A loadbang message into an `osc~` through the test external `byogain~`: the static schedule.
const BYO_STATIC: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X msg 30 70 3;\n#X obj 30 110 osc~;\n\
                          #X obj 30 150 byogain~;\n#X obj 30 190 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                          #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

/// [`QUEUE`]'s `metro` counter into an `osc~` through `byogain~`: the run-time queue (with `pin` exposed).
const BYO_QUEUE: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 r pin;\n#X obj 30 70 metro 100;\n#X obj 30 110 f;\n\
                          #X obj 80 110 + 1;\n#X obj 30 150 * 100;\n#X obj 30 190 osc~;\n#X obj 30 230 byogain~;\n\
                          #X obj 30 270 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
                          #X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 6 0;\n\
                          #X connect 6 0 7 0;\n#X connect 6 0 7 1;\n";

/// A control external of ELSE's `chance`'s shape whose second outlet is `c:anything` (a shape the queue refuses), under
/// a name no other test loads: the loaded registry is the process's.
const BANG_DESC: &str = "class              pfxdrbang\nsetup              pfxdrbang_setup\n\
    library            else ea4610c  Source/Control/chance.c  sha256 \
    cd1ec885bb328f0bfa13f73ba0e4d7668b3b587d4c2aa31dce9b878b8b1574fb  licence WTFPL\n\
    pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             c c:float\n\
    outlets            c:bang c:anything\nmethods            list seed(g)\nsize               112\n\
    heap_ctor          const 32\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
    emits_from_perform no\nvariadic           none\nsends              list=0:1,1:1 seed=none\n";

/// A `metro` banging `pfxdrbang`, each outlet into a `print`, beside an `osc~`.
const BANG_PATCH: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 loadbang;\n#X obj 30 70 metro 10;\n\
                          #X obj 30 110 pfxdrbang 30 70;\n#X obj 30 150 print c0;\n#X obj 130 150 print c1;\n\
                          #X obj 230 30 osc~ 440;\n#X obj 230 110 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
                          #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 5 0 6 0;\n#X connect 5 0 6 1;\n";

#[test]
fn dev_route_and_queue_diag_take_ext_path() {
    let d = Dir::new("extpath");
    let dir = byo_descriptors();
    let joined = format!("--ext-path={}", dir);
    let st = d.write("byo_static.pd", BYO_STATIC);
    let q = d.write("byo_queue.pd", BYO_QUEUE);
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        for form in [vec![joined.as_str()], vec!["--ext-path", dir.as_str()]] {
            // The route the compile builds these on (extpath_tests: the compile accepts `byogain~` from this dir).
            let mut a = vec![mode, "--host-receive=pin"];
            a.extend(form.iter().copied());
            assert_eq!(
                route(&st, &a),
                (0, Some("route: static".to_string())),
                "{} {:?}",
                mode,
                form
            );
            assert_eq!(
                route(&q, &a),
                (0, Some("route: queue\nstatic: none".to_string())),
                "{} {:?}",
                mode,
                form
            );
            let v = queue_diag(&q, &a).expect("the patch loads");
            assert!(v.is_ok(), "{} {:?} {:?}", mode, form, v);
        }
    }
    // A connected `c:anything` outlet of a loaded external: the compile's own refusal, where without the descriptor the class is
    // unknown to the queue (asked first: a loaded descriptor stays registered in the process).
    let ext = d.0.join("ext");
    std::fs::create_dir_all(&ext).unwrap();
    std::fs::write(ext.join("pfxdrbang.desc"), BANG_DESC).unwrap();
    let ext = ext.to_string_lossy().to_string();
    let bang = d.write("bang.pd", BANG_PATCH);
    let cause = "control: `pfxdrbang` (node 2): a connection from an outlet of a C external that sends neither a \
                 float, a bang nor a list of floats is not lowered in libpd / pdlang mode";
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let without = queue_diag(&bang, &[mode]).expect("the patch loads");
        assert!(
            without
                .as_ref()
                .is_err_and(|e| e.contains("class `pfxdrbang` is not lowered by pdlang")),
            "{} {:?}",
            mode,
            without
        );
    }
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let joined = format!("--ext-path={}", ext);
        for form in [vec![joined.as_str()], vec!["--ext-path", ext.as_str()]] {
            let mut a = vec![mode];
            a.extend(form.iter().copied());
            assert_eq!(
                route(&bang, &a),
                (15, Some(format!("route: refused: {}", cause))),
                "{} {:?}",
                mode,
                form
            );
            assert_eq!(
                queue_diag(&bang, &a),
                Ok(Err(cause.to_string())),
                "{} {:?}",
                mode,
                form
            );
        }
    }
    // A dir that does not exist, and the flag with no value, are usage errors of both commands.
    let missing = d.0.join("no_such_dir").to_string_lossy().to_string();
    let missing_flag = format!("--ext-path={}", missing);
    for cmd in ["route", "queue-diag"] {
        for bad in [
            vec![missing_flag.as_str()],
            vec!["--ext-path", missing.as_str()],
            vec!["--ext-path"],
        ] {
            let mut a = argv(&["pdlang", "dev", cmd, &st]);
            a.extend(argv(&bad));
            assert_eq!(crate::run(&a), crate::EXIT_USAGE, "{} {:?}", cmd, bad);
        }
    }
}

/// A loadbang `[list append 3 5]` -> `[list length]` into a `*~`'s right inlet: the first build refuses the `list`,
/// the build modelling the lifted classes builds it in the pd modes; hvcc mode refuses it with the same text twice.
const LIFTED: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 220;\n#X obj 30 150 *~;\n#X obj 30 190 dac~;\n\
                      #X obj 150 30 loadbang;\n#X obj 150 70 list append 3 5;\n#X obj 150 110 list length;\n\
                      #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n#X connect 3 0 4 0;\n\
                      #X connect 4 0 5 0;\n#X connect 5 0 1 1;\n";

/// The suite's `tests/patches/simsym/pss_g_floats.pd`: a loadbang `[list 0.5 7(` into an `unpack f f` feeding two
/// `sig~`, beside an idle `[r pin]`. In hvcc mode the first build refuses the `unpack`, the lift build gets past it
/// and refuses the `r`; the pd modes' lift build builds it.
const LIFT_REFUSED: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X msg 150 150 list 0.5 7;\n\
                            #X obj 20 240 unpack f f;\n#X obj 20 300 sig~;\n#X obj 120 270 / 40;\n\
                            #X obj 120 300 sig~;\n#X obj 20 360 dac~;\n#X obj 300 20 r pin;\n#X connect 0 0 1 0;\n\
                            #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 2 1 4 0;\n#X connect 4 0 5 0;\n\
                            #X connect 3 0 6 0;\n#X connect 5 0 6 1;\n";

#[test]
fn dev_route_names_the_lift_builds_verdict_after_the_first_builds_refusal() {
    let d = Dir::new("lift");
    let lifted = d.write("lifted.pd", LIFTED);
    let refused = d.write("lift_refused.pd", LIFT_REFUSED);
    let list = "route: refused: control: `list` (node 4): value computation is not modelled by the static loadbang \
                schedule";
    assert_eq!(
        route(&lifted, &["-fcompat=hvcc"]),
        (15, Some(list.to_string()))
    );
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        assert_eq!(
            route(&lifted, &[mode]),
            (0, Some("route: static\nlift: static".to_string())),
            "{}",
            mode
        );
        assert_eq!(
            route(&refused, &[mode]),
            (0, Some("route: static\nlift: static".to_string())),
            "{}",
            mode
        );
    }
    assert_eq!(
        route(&refused, &["-fcompat=hvcc"]),
        (
            15,
            Some(
                "route: refused: control: `unpack` (node 2): value computation is not modelled by the static \
                 loadbang schedule\nlift: refused: control: `r` (node 7): runtime / host input is outside the \
                 static loadbang schedule"
                    .to_string()
            )
        )
    );
}

/// `loadbang` -> `metro 50 2 samp` -> a counter -> a `floatatom`, beside a tone: a display chain whose sample-unit
/// clock the pd modes drop with one `display-chain` warning. The receive check's load and the verdict both run the
/// front-end passes, yet `dev route` and `dev queue-diag` print the warning once, as the public build does.
#[test]
fn dev_route_and_queue_diag_print_each_warning_once() {
    let d = Dir::new("once");
    let pd = d.write(
        "loop.pd",
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 50 dac~;\n#X obj 20 80 loadbang;\n\
         #X obj 20 110 metro 50 2 samp;\n#X obj 20 140 f;\n#X obj 20 170 + 1;\n#X floatatom 20 200 5 0 0 0 - - - 0;\n\
         #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n\
         #X connect 4 0 6 0;\n",
    );
    let once = |lines: &[String], what: &str| {
        let chain: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains("`metro` (node 3)") && l.contains("display boxes"))
            .collect();
        assert_eq!(chain.len(), 1, "{what}: {lines:?}");
        assert!(
            chain[0].starts_with("pdlang: warning: control: "),
            "{what}: {lines:?}"
        );
    };
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (out, lines) = pdlang_control::control::warn::printed(|| route(&pd, &[mode]));
        assert_eq!(out, (0, Some("route: static".to_string())), "{mode}");
        once(&lines, &format!("route {mode}"));
        let a = argv(&["pdlang", "dev", "queue-diag", &pd, mode]);
        let ((code, out), lines) =
            pdlang_control::control::warn::printed(|| crate::dev_queue_diag(&a, &[]));
        assert_eq!(code, 0, "{mode}: {out:?}");
        assert!(
            out.len() == 1 && out[0].starts_with("queue: OK "),
            "{mode}: {out:?}"
        );
        once(&lines, &format!("queue-diag {mode}"));
    }
}
