//! A delay line's feedback through a `send~` / `receive~` pair in the pd modes, and the `sig~ 0` in front of a
//! control-fed `lop~` (docs/DESIGN-delay.md section 12). Pd's sort has no connection from a `send~` to its `receive~`;
//! when it runs the `send~` first the `receive~` reads this block, which in pdlang's per-sample body is the `send~`'s
//! input of the same sample: a reader in that input chain is then evaluated inside its own writer's input, before the
//! write. The renders against libpd: the p349 rows of `tests/cases/vanobj.mk`.

use crate::lower::*;
use inkwell::context::Context;
use pdlang_front::diag::Diag;
use pdlang_front::pdparse::CompatMode;

const PD_MODES: [CompatMode; 2] = [CompatMode::Libpd, CompatMode::Pdlang];

fn loaded(text: &str, mode: CompatMode) -> Patch {
    let (mut p, _) = pdlang_front::pdtree::load_patch_file_mode("t.pd", text, mode).expect("loads");
    p.compat = mode;
    p
}

fn build(p: &Patch) -> Result<(), Diag> {
    let ctx = Context::create();
    build_ctx_module_from_graph_seeded(&ctx, "t", p, None).map(|m| m.verify().expect("verifies"))
}

/// A line `aL` fed by a phasor~ and by its reader `reader` through `send~ FB` / `receive~ FB`, the reader to dac~.
/// `rfirst`: the reader's source created after the `send~` / `receive~` (Pd runs the reader, then the `send~`, then the
/// `receive~` and the writer); else created first (the `receive~` and the writer first).
fn loop_patch(reader: &str, rfirst: bool) -> String {
    let vd = reader.starts_with("vd~");
    let mut boxes: Vec<String> = Vec::new();
    let src = if vd {
        "sig~ 0".to_string()
    } else {
        reader.to_string()
    };
    if !rfirst {
        boxes.push(src.clone());
    }
    if vd {
        boxes.push(reader.to_string());
    }
    boxes.push("send~ FB".into());
    boxes.push("receive~ FB".into());
    if rfirst {
        boxes.push(src);
    }
    boxes.extend(["phasor~ 50", "delwrite~ aL 100", "dac~"].map(String::from));
    let at = |name: &str| boxes.iter().position(|b| b.starts_with(name)).expect("box");
    let r = if vd { at("vd~") } else { at("delread~") };
    let mut s = String::from("#N canvas 0 0 900 700 10;\n");
    for (i, b) in boxes.iter().enumerate() {
        s.push_str(&format!("#X obj 20 {} {};\n", 20 + 30 * i, b));
    }
    let mut wire =
        |a: usize, b: usize, i: usize| s.push_str(&format!("#X connect {} 0 {} {};\n", a, b, i));
    if vd {
        wire(at("sig~"), r, 0);
    }
    wire(r, at("send~"), 0);
    wire(at("receive~"), at("delwrite~"), 0);
    wire(at("phasor~"), at("delwrite~"), 0);
    wire(r, at("dac~"), 0);
    wire(r, at("dac~"), 1);
    s
}

#[test]
fn a_vd_in_its_send_loop_is_read_before_the_write() {
    for mode in PD_MODES {
        for rfirst in [true, false] {
            let p = loaded(&loop_patch("vd~ aL", rfirst), mode);
            let plan = SendRecvPlan::build(&p).expect("plans");
            let pd = plan.delay.vds[0].pd.expect("a pd-mode vd~");
            // Pd: reader first iff `rfirst`; pdlang reads before the write only through the this-block receive
            assert_eq!(pd.writer_first, !rfirst, "{:?} rfirst={}", mode, rfirst);
            assert_eq!(pd.written, !rfirst, "{:?} rfirst={}", mode, rfirst);
            let recv = p
                .nodes
                .iter()
                .find(|n| n.name == "receive~")
                .expect("receive~")
                .index;
            let send = p
                .nodes
                .iter()
                .find(|n| n.name == "send~")
                .expect("send~")
                .index;
            let kind = plan.reads.get(&recv.untyped()).expect("a read");
            if rfirst {
                assert!(
                    matches!(kind, ReadKind::Alias(s) if *s == send.untyped()),
                    "{:?}",
                    kind
                );
            } else {
                assert!(
                    matches!(kind, ReadKind::Block(s) if *s == send.untyped()),
                    "{:?}",
                    kind
                );
            }
            build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        }
    }
}

#[test]
fn a_delread_in_its_send_loop_is_loaded_before_the_writes() {
    // the reader-first loop evaluated the delread~ inside the writer's input, where it has no value (a compiler panic)
    for mode in PD_MODES {
        for rfirst in [true, false] {
            let p = loaded(&loop_patch("delread~ aL 0", rfirst), mode);
            let plan = SendRecvPlan::build(&p).expect("plans");
            assert_eq!(plan.delay.readers[0].read_first, rfirst, "{:?}", mode);
            build(&p).unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        }
    }
}

#[test]
fn hvcc_mode_keeps_its_vd_order() {
    let p = loaded(&loop_patch("vd~ aL", true), CompatMode::Hvcc);
    let plan = SendRecvPlan::build(&p).expect("plans");
    assert_eq!(plan.delay.vds[0].pd, None);
}

/// `r len -> lop~ 0.6 -> vd~ aL` and `phasor~ -> delwrite~ aL`, the lop~ chain created before the line or after it.
fn lop_patch(lop_first: bool) -> String {
    let lop = "#X obj 20 20 r len;\n#X obj 20 50 lop~ 0.6;\n#X obj 20 80 vd~ aL;\n";
    let line = "#X obj 200 20 phasor~ 50;\n#X obj 200 50 delwrite~ aL 100;\n";
    let (body, r, w) = if lop_first {
        (format!("{}{}", lop, line), 0, 3)
    } else {
        (format!("{}{}", line, lop), 2, 0)
    };
    format!(
        "#N canvas 0 0 900 700 10;\n{}#X obj 20 200 dac~;\n#X connect {} 0 {} 0;\n#X connect {} 0 {} 0;\n\
         #X connect {} 0 {} 0;\n#X connect {} 0 5 0;\n",
        body,
        r,
        r + 1,
        r + 1,
        r + 2,
        w,
        w + 1,
        r + 2
    )
}

#[test]
fn the_sig_in_front_of_a_control_fed_lop_is_no_pd_object() {
    for mode in PD_MODES {
        for lop_first in [true, false] {
            let p =
                pdlang_control::control::expand_lop_controls(&loaded(&lop_patch(lop_first), mode));
            let sig = p
                .nodes
                .iter()
                .find(|n| n.name == "sig~")
                .expect("the inserted sig~")
                .index;
            assert_eq!(p.tabosc_scalar_sigs, vec![sig], "{:?}", mode);
            let w = p
                .nodes
                .iter()
                .find(|n| n.name == "delwrite~")
                .expect("delwrite~")
                .index;
            let r = p.nodes.iter().find(|n| n.name == "vd~").expect("vd~").index;
            // Pd: the lop~ is a source at its own place, so the line created after it is sorted first
            assert_eq!(
                pd_writer_first(&p, w.untyped(), r.untyped()),
                Ok(lop_first),
                "{:?} lop_first={}",
                mode,
                lop_first
            );
        }
    }
}
