//! ELSE's `format` in libpd / pdlang mode (elseformat.rs): the scan of its format as `format_new` reads it, each
//! slot's strings, the output's backslash halving, constant and run-time inputs on the queue's reference machine,
//! two slots (only slot 0 outputs, a list fills both), and each refusal; hvcc mode keeps the class refused. The
//! renders against vanilla Pd running ELSE's C are pdlang-else's `pel_q_` rows.
use super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// A metro (10 ms) counter through `op` into slot 0 of `else/format fmt` into `print m`, audible through `sig~`.
fn counter(op: &str, fmt: &str, mode: CompatMode) -> Patch {
    let body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 print m;\n#X obj 0 0 {};\n#X obj 0 0 else/format {};\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
         #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 2 0 7 0;\n#X connect 7 0 8 0;\n#X connect 8 0 6 0;\n",
        op, fmt
    );
    pt(&body, mode)
}

/// Loadbang message boxes `msgs` (each `inlet: text`) into `else/format fmt` into `print m`, in order.
fn once(msgs: &[(usize, &str)], fmt: &str, mode: CompatMode) -> Patch {
    let mut body = format!(
        "#X obj 0 0 loadbang;\n#X obj 0 0 else/format {};\n#X obj 0 0 print m;\n#X obj 0 0 r pin;\n\
         #X obj 0 0 sig~;\n#X obj 0 0 dac~;\n#X obj 0 0 t{};\n",
        fmt,
        " b".repeat(msgs.len())
    );
    for (_, m) in msgs {
        body += &format!("#X msg 0 0 {};\n", m);
    }
    body += "#X connect 0 0 6 0;\n#X connect 1 0 2 0;\n#X connect 4 0 5 0;\n";
    for (i, (inlet, _)) in msgs.iter().enumerate() {
        // the trigger's rightmost outlet fires first
        body += &format!("#X connect 6 {} {} 0;\n", msgs.len() - 1 - i, 7 + i);
        body += &format!("#X connect {} 0 1 {};\n", 7 + i, inlet);
    }
    pt(&body, mode)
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
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

#[test]
fn the_format_is_read_as_format_new_reads_it() {
    let f = parse_format("rcv-%s").expect("reads");
    assert_eq!(f.nslots(), 1);
    assert_eq!(f.output(&["x"]), "rcv-x");
    // `%%` is one `%`; a backslash inside a pattern is dropped (the space flag)
    let f = parse_format("%d%%").expect("reads");
    assert_eq!((f.nslots(), f.output(&["5"])), (1, "5%".to_string()));
    let f = parse_format("a %d").expect("reads");
    // `atom_string` writes the space `\ `, which the halving drops
    assert_eq!(f.output(&["5"]), "a 5");
    let f = parse_format("% d").expect("reads");
    assert_eq!(f.float(0, 5.0), Ok(" 5".to_string()));
    let f = parse_format("%s%d").expect("reads");
    assert_eq!(f.nslots(), 2);
    assert_eq!(f.output(&["a", "7"]), "a7");
    // no slot
    assert_eq!(parse_format("abc").expect("reads").nslots(), 0);
    assert_eq!(parse_format("").expect("reads").nslots(), 0);
}

#[test]
fn every_slot_type_formats_as_elses_c_does() {
    let f = parse_format("%.2f|%+.2f|%.4g|%x|%5s|%-3d|%hhd|%lu").expect("reads");
    assert_eq!(f.float(0, 3.14159), Ok("3.14".to_string()));
    assert_eq!(f.float(1, 2.5), Ok("+2.50".to_string()));
    assert_eq!(f.float(2, 1234.5678), Ok("1235".to_string()));
    assert_eq!(f.float(3, 255.9), Ok("ff".to_string()));
    assert_eq!(f.symbol(4, "ab"), Ok("   ab".to_string()));
    // a float into `%s` is its `%g` text first
    assert_eq!(f.float(4, 0.5), Ok("  0.5".to_string()));
    assert_eq!(f.float(5, -7.9), Ok("-7 ".to_string()));
    assert_eq!(f.float(6, 100.0), Ok("100".to_string()));
    assert_eq!(f.float(7, 4e9), Ok("4000000000".to_string()));
    // a cast past the C type is undefined; a symbol into a number slot posts
    assert_eq!(f.float(6, 128.0), Err(PD_FORMAT_RANGE_REFUSAL));
    assert_eq!(f.float(3, -1.0), Err(PD_FORMAT_RANGE_REFUSAL));
    assert_eq!(f.symbol(0, "a"), Err(PD_FORMAT_SYMNUM_REFUSAL));
    // a `%s` slot's symbol past 256 bytes is cut, its pattern not applied
    let long = "y".repeat(300);
    assert_eq!(f.symbol(4, &long), Ok("y".repeat(256)));
    // creation: the empty symbol into `%s`, 0 into a number slot
    assert_eq!(f.initial(4), Ok("     ".to_string()));
    assert_eq!(f.initial(3), Ok("0".to_string()));
}

#[test]
fn every_run_of_backslashes_is_halved() {
    assert_eq!(halve("a\\b"), "ab");
    assert_eq!(halve("a\\\\b"), "a\\b");
    assert_eq!(halve("a\\\\\\b"), "a\\b");
    assert_eq!(halve("\\\\\\\\"), "\\\\");
    // a symbol's backslash in the format: `atom_string` doubles it, the halving undoes it
    let f = parse_format("x\\y%d").expect("reads");
    assert_eq!(f.output(&["1"]), "x\\y1");
    // a slot's string is halved too
    let f = parse_format("%s").expect("reads");
    assert_eq!(f.output(&["p\\q"]), "pq");
}

#[test]
fn every_format_elses_scan_posts_about_or_reads_apart_is_refused() {
    for (fmt, want) in [
        ("%p", PD_FORMAT_SKIP_REFUSAL),
        ("%ls", PD_FORMAT_SKIP_REFUSAL),
        ("%$1d", PD_FORMAT_SKIP_REFUSAL),
        ("%*d", PD_FORMAT_SKIP_REFUSAL),
        ("%300d", PD_FORMAT_SKIP_REFUSAL),
        ("%.2-f", PD_FORMAT_SKIP_REFUSAL),
        ("ab%", PD_FORMAT_SKIP_REFUSAL),
        ("%5ld", PD_FORMAT_SCAN_REFUSAL),
        ("%5-d", PD_FORMAT_SCAN_REFUSAL),
        ("%c", PD_FORMAT_TYPE_REFUSAL),
        ("%a", PD_FORMAT_TYPE_REFUSAL),
        ("%Lf", PD_FORMAT_TYPE_REFUSAL),
        ("%Ld", PD_FORMAT_SPEC_REFUSAL),
        ("%.0d", PD_FORMAT_EMPTY_REFUSAL),
    ] {
        assert_eq!(parse_format(fmt).err(), Some(want), "{}", fmt);
    }
}

#[test]
fn constant_inputs_are_constant_messages() {
    for m in PD_MODES {
        for (msgs, fmt, want) in [
            (vec![(0, "symbol knob")], "rcv-%s", vec!["rcv-knob".to_string()]),
            (vec![(0, "7")], "%03d", vec!["007".to_string()]),
            (vec![(0, "3.25")], "%s-x", vec!["3.25-x".to_string()]),
            (vec![(0, "2.345")], "%.2f", vec!["2.35".to_string()]),
            // a bang does nothing; an anything's selector goes to slot 0
            (vec![(0, "bang"), (0, "foo")], "%s!", vec!["foo!".to_string()]),
            // only slot 0 outputs; a list fills the slots right to left
            (vec![(1, "5"), (0, "symbol a")], "%s%d", vec!["a5".to_string()]),
            (vec![(0, "list b 9")], "%s%d", vec!["b9".to_string()]),
            (vec![(0, "c 3")], "%s%d", vec!["c3".to_string()]),
            // slot 1 at creation: 0
            (vec![(0, "symbol d")], "%s%d", vec!["d0".to_string()]),
        ] {
            let q = queue(&once(&msgs, fmt, m));
            let pr = prints(&q, 480);
            let want: Vec<String> = want.iter().map(|s| format!("m: symbol {}", s)).collect();
            assert_eq!(pr, want, "{:?} {:?} -> {}", m, msgs, fmt);
        }
    }
}

#[test]
fn a_bounded_counter_is_a_lookup_over_its_range() {
    for m in PD_MODES {
        let q = queue(&counter("mod 4", "n-%d", m));
        let pr = prints(&q, 48000 * 6 / 100);
        let want: Vec<String> = [0, 1, 2, 3, 0, 1]
            .iter()
            .map(|i| format!("m: symbol n-{}", i))
            .collect();
        assert_eq!(pr[..6], want[..], "{:?}", m);
    }
}

#[test]
fn hvcc_mode_keeps_the_class_refused() {
    let p = counter("mod 4", "%d", CompatMode::Hvcc);
    let e = refusal(&p);
    assert!(e.contains("else/format"), "{}", e);
}
