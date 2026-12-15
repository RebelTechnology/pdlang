//! `makefilename` over finite input sets (symvals/makefilename.rs): the format scan, every conversion's strings
//! against the image's glibc (crates/pdlang-control/testdata/mkfn/glibc_rows.tsv, made by `glibc_rows.c` beside it),
//! the lookup over an analysed range on the queue's reference machine, and each refusal. The renders against
//! libpd are the p197 rows of the compliance test suite (tests/cases/vanobj.mk).
use super::super::super::*;
use super::*;
use crate::pdparse::CompatMode;

const H: &str = "#N canvas 0 0 400 300 10;\n";
const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];
const ROWS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/testdata/mkfn/glibc_rows.tsv"
));

fn pt(body: &str, mode: CompatMode) -> Patch {
    let mut p = crate::pdtree::parse_patch_file("t.pd", &format!("{}{}", H, body)).expect("parses");
    p.compat = mode;
    p
}

/// A metro (10 ms) counter through the objects `ops` in a chain into `makefilename fmt` into `print m`, audible
/// through `sig~`.
fn chain(ops: &[&str], fmt: &str, mode: CompatMode) -> Patch {
    let mut body = String::from(
        "#X obj 0 0 loadbang;\n#X obj 0 0 metro 10;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 sig~;\n\
         #X obj 0 0 dac~;\n#X obj 0 0 print m;\n",
    );
    for op in ops {
        body += &format!("#X obj 0 0 {};\n", op);
    }
    body += &format!("#X obj 0 0 makefilename {};\n", fmt);
    body += "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 2 1;\n\
             #X connect 2 0 4 0;\n#X connect 4 0 5 0;\n#X connect 2 0 7 0;\n";
    for i in 0..ops.len() {
        body += &format!("#X connect {} 0 {} 0;\n", 7 + i, 8 + i);
    }
    body += &format!("#X connect {} 0 6 0;\n", 7 + ops.len());
    pt(&body, mode)
}

/// [`chain`] through one object.
fn counter(op: &str, fmt: &str, mode: CompatMode) -> Patch {
    chain(&[op], fmt, mode)
}

/// A loadbang message box `msg` into `makefilename fmt` into `print m`.
fn once(msg: &str, fmt: &str, mode: CompatMode) -> Patch {
    let body = format!(
        "#X obj 0 0 loadbang;\n#X msg 0 0 {};\n#X obj 0 0 makefilename {};\n#X obj 0 0 print m;\n\
         #X obj 0 0 r pin;\n#X obj 0 0 sig~;\n#X obj 0 0 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 5 0 6 0;\n",
        msg, fmt
    );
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
        Err(e) => e.into_text(),
        Ok(_) => panic!("expected a refusal"),
    }
}

/// `\xHH` escapes of the table back to bytes.
fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') {
            o.push(u8::from_str_radix(&s[i + 2..i + 4], 16).expect("hex"));
            i += 4;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    o
}

#[test]
fn every_glibc_row_is_formatted_as_glibc_does_or_refused_past_the_range() {
    let (mut same, mut refused) = (0, 0);
    for line in ROWS.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 4, "row {:?}", line);
        let (fmt, kind, input, want) = (f[0], f[1], f[2], f[3]);
        let parsed = parse_format(fmt);
        if want == "!" {
            assert_eq!(parsed, Err(PD_MKFN_TWO_REFUSAL), "{:?}", line);
            continue;
        }
        let mf = parsed.unwrap_or_else(|e| panic!("{:?}: {}", line, e));
        // Pd's float is `(t_float) strtod(...)`: a double rounded to float.
        let got = match kind {
            "f" => mkfn_float(&mf, input.parse::<f64>().expect("a number") as f32),
            "s" => mkfn_symbol(&mf, input),
            _ => mkfn_bang(&mf),
        };
        match got {
            Ok(s) => {
                assert_eq!(s.as_bytes(), unescape(want).as_slice(), "{:?}", line);
                same += 1;
            }
            Err(w) => {
                assert_eq!(w, PD_MKFN_RANGE_REFUSAL, "{:?}", line);
                refused += 1;
            }
        }
    }
    // The refused rows are the inputs past the int / unsigned range and the `%c` bytes past ASCII.
    assert_eq!((same, refused), (3290, 292));
}

#[test]
fn the_scan_gives_pds_accept_type_per_conversion_letter() {
    for (fmt, a) in [
        ("%s", Accept::Str),
        ("%f", Accept::Float),
        ("%F", Accept::Float),
        ("%g", Accept::Float),
        ("%G", Accept::Float),
        ("%e", Accept::Float),
        ("%E", Accept::Float),
        ("%d", Accept::Int),
        ("%i", Accept::Int),
        ("%c", Accept::Int),
        ("%o", Accept::UInt),
        ("%u", Accept::UInt),
        ("%x", Accept::UInt),
        ("%X", Accept::UInt),
        ("abc", Accept::None),
        ("100%%", Accept::None),
        ("%%d", Accept::None),
        ("%5", Accept::None),
    ] {
        assert_eq!(parse_format(fmt).expect(fmt).accept, a, "{}", fmt);
    }
    // NONE prints the format as it is, `%%` included; with a conversion `%%` is one `%`.
    let f = parse_format("100%%").expect("none");
    assert_eq!(mkfn_float(&f, 3.0), Ok("100%%".to_string()));
    let f = parse_format("%%%d%%").expect("one conversion");
    assert_eq!((f.pre.as_str(), f.post.as_str()), ("%", "%"));
    assert_eq!(mkfn_float(&f, 3.0), Ok("%3%".to_string()));
    assert_eq!(parse_format("%a"), Err(PD_MKFN_HEX_REFUSAL));
    assert_eq!(parse_format("%A"), Err(PD_MKFN_HEX_REFUSAL));
    assert_eq!(parse_format("%p"), Err(PD_MKFN_PTR_REFUSAL));
}

#[test]
fn flags_width_precision_and_lengths_are_read_as_glibc_reads_them() {
    let f = parse_format("x%-+ #08.3lldy").expect("one conversion");
    let sp = f.spec.clone().expect("a conversion");
    assert!(sp.minus && sp.plus && sp.space && sp.hash && sp.zero);
    assert_eq!(
        (sp.width, sp.prec, sp.len, sp.conv),
        (8, Some(3), Len::Ll, b'd')
    );
    assert!(f.long, "an `l` sets Pd's x_long");
    assert_eq!((f.pre.as_str(), f.post.as_str()), ("x", "y"));
    assert_eq!(
        parse_format("%.d")
            .expect("empty precision")
            .spec
            .expect("spec")
            .prec,
        Some(0)
    );
    assert_eq!(
        parse_format("%hhx").expect("hh").spec.expect("spec").len,
        Len::Hh
    );
    // A conversion Pd's scan accepts but glibc reads apart from it, a length on `%s` / `%c` / a float, a `%`
    // after the conversion that is not `%%`.
    for bad in [
        "%5-d", "%Ld", "%ls", "%lc", "%hf", "%Lf", "%d%", "%d%5", "%y d", "%.2.3d",
    ] {
        assert_eq!(parse_format(bad), Err(PD_MKFN_SPEC_REFUSAL), "{}", bad);
    }
    assert_eq!(
        parse_format("%lf").expect("`l` on a float").accept,
        Accept::Float
    );
    for two in ["%d%d", "%s-%x", "%f%%%g"] {
        assert_eq!(parse_format(two), Err(PD_MKFN_TWO_REFUSAL), "{}", two);
    }
}

#[test]
fn a_bounded_counter_is_a_lookup_over_its_range() {
    for m in PD_MODES {
        let q = queue(&counter("mod 60", "%.2d", m));
        let pr = prints(&q, 48000 * 62 / 100);
        assert_eq!(pr[0], "m: symbol 00", "{:?}", m);
        assert_eq!(pr[9], "m: symbol 09", "{:?}", m);
        assert_eq!(pr[59], "m: symbol 59", "{:?}", m);
        assert_eq!(pr[60], "m: symbol 00", "{:?}", m);
        // One table of the 60 strings' ids, the strings each once in the symbol table.
        assert!(q.tables.iter().any(|t| t.len() == 60), "{:?}", m);
        for s in ["00", "07", "59"] {
            assert_eq!(
                q.syms.iter().filter(|x| *x == s).count(),
                1,
                "{:?} {}",
                m,
                s
            );
        }
    }
}

#[test]
fn the_lookup_truncates_toward_zero_over_both_signs_and_clamps_unsigned_to_zero() {
    for m in PD_MODES {
        // The counter's `mod 8` times 0.75 less 3: -3, -2.25, -1.5, -0.75, 0, 0.75, 1.5, 2.25.
        let q = queue(&chain(&["mod 8", "* 0.75", "- 3"], "%d", m));
        let pr = prints(&q, 48000 * 8 / 100);
        let want = ["-3", "-2", "-1", "0", "0", "0", "1", "2"];
        let got: Vec<&str> = pr
            .iter()
            .map(|s| s.trim_start_matches("m: symbol "))
            .collect();
        assert_eq!(got[..8], want, "{:?}", m);
        let q = queue(&chain(&["mod 8", "* 0.75", "- 3"], "%u", m));
        let pr = prints(&q, 48000 * 8 / 100);
        let got: Vec<&str> = pr
            .iter()
            .map(|s| s.trim_start_matches("m: symbol "))
            .collect();
        assert_eq!(
            got[..8],
            ["0", "0", "0", "0", "0", "0", "1", "2"],
            "{:?}",
            m
        );
    }
}

#[test]
fn constant_inputs_are_constant_messages_and_an_empty_string_sends_nothing() {
    for m in PD_MODES {
        for (msg, fmt, want) in [
            ("7", "%03d", Some("007")),
            ("3.25", "%.1f", Some("3.2")),
            ("3.25", "%s-x", Some("3.25-x")),
            ("symbol foo", "%s-x", Some("foo-x")),
            ("symbol foo", "%d", Some("0")),
            ("bang", "%s-x", Some("%s-x")),
            ("bang", "%x", Some("0")),
            ("5", "abc", Some("abc")),
            // A list is its first atom's message (`obj_list`).
            ("12 34", "%d", Some("12")),
            ("list foo 3", "%s!", Some("foo!")),
            ("list", "%d", Some("0")),
            ("0", "%.0d", None),
            ("symbol", "%s", None),
        ] {
            let q = queue(&once(msg, fmt, m));
            let pr = prints(&q, 480);
            let want: Vec<String> = want.iter().map(|s| format!("m: symbol {}", s)).collect();
            assert_eq!(pr, want, "{:?} [{}( -> {}", m, msg, fmt);
        }
    }
}

#[test]
fn every_input_and_format_that_is_not_built_is_refused_by_name() {
    for m in PD_MODES {
        let cases: [(Patch, &str); 11] = [
            (counter("t f", "%d", m), PD_MKFN_OPEN_REFUSAL),
            (counter("mod 5000", "%d", m), PD_MKFN_CAP_REFUSAL),
            (counter("mod 6", "%d-%d", m), PD_MKFN_TWO_REFUSAL),
            (counter("mod 6", "%.2f", m), PD_MKFN_FLOAT_RT_REFUSAL),
            (counter("mod 6", "%s", m), PD_MKFN_STR_RT_REFUSAL),
            (counter("mod 6", "%p", m), PD_MKFN_PTR_REFUSAL),
            // 499 `;` and a digit: 999 bytes once quoted, past the 998 Pd's print writes whole.
            (
                counter("mod 6", &format!("{}%d", "\\;".repeat(499)), m),
                PD_MKFN_ESCAPE_REFUSAL,
            ),
            (once("set 5", "%s", m), PD_MKFN_SET_ARG_REFUSAL),
            (once("foo 1", "%d", m), PD_MKFN_MSG_REFUSAL),
            (once("foo", "%d", m), PD_MKFN_MSG_REFUSAL),
            (once("1e10", "%d", m), PD_MKFN_RANGE_REFUSAL),
        ];
        for (p, why) in cases {
            let e = refusal(&p);
            assert!(
                e.contains("`makefilename`") && e.contains(why),
                "{:?}: {}",
                m,
                e
            );
        }
        let e = refusal(&once("1", "5", m));
        assert!(e.contains(PD_MKFN_ARG_REFUSAL), "{:?}: {}", m, e);
    }
}

#[test]
fn hvcc_mode_keeps_the_class_refused() {
    let p = counter("mod 60", "%.2d", CompatMode::Hvcc);
    let e = check_lowered_classes(&p).expect_err("hvcc mode refuses the class");
    assert!(
        e.text().contains("makefilename") && e.text().contains(B50_NOT_LOWERED),
        "{}",
        e
    );
    let e = refusal(&p);
    assert!(e.contains("`makefilename`"), "{}", e);
    for m in PD_MODES {
        check_lowered_classes(&counter("mod 60", "%.2d", m)).expect("the pd modes lower it");
    }
}

/// A run-time string `atom_string` quotes is lowered: its id holds the string, the print writes it quoted (glibc's
/// `%3d` pads with spaces; a `;` `,` `\` and a `$` before a digit from the format, an escaped space beside another
/// escape too). 997 bytes once quoted are not cut.
#[test]
fn a_string_print_quotes_is_lowered_and_printed_as_atom_string_writes_it() {
    for m in PD_MODES {
        for (fmt, id, want) in [
            ("%3d", "  2", "\\ \\ 2"),
            ("a\\;%d", "a;2", "a\\;2"),
            ("a\\\\\\;%d", "a;2", "a\\;2"),
            ("a\\,%d", "a,2", "a\\,2"),
            ("a\\\\\\,%d", "a,2", "a\\,2"),
            ("a\\\\%d", "a2", "a2"),
            ("\\\\\\$0-rm-%d", "$0-rm-2", "\\$0-rm-2"),
            ("x\\ y\\;%d", "x y;2", "x\\ y\\;2"),
            ("x\\ %d\\,y", "x 2,y", "x\\ 2\\,y"),
        ] {
            let q = queue(&counter("mod 6", fmt, m));
            assert!(
                q.syms.iter().any(|s| s == id),
                "{:?} {}: {:?}",
                m,
                fmt,
                q.syms
            );
            let pr = prints(&q, 48000 * 3 / 100);
            assert_eq!(pr[2], format!("m: symbol {}", want), "{:?} {}", m, fmt);
        }
        let q = queue(&counter("mod 6", &format!("{}%d", "\\;".repeat(498)), m));
        let pr = prints(&q, 480);
        assert_eq!(
            pr[0],
            format!("m: symbol {}0", "\\;".repeat(498)),
            "{:?}",
            m
        );
    }
}
