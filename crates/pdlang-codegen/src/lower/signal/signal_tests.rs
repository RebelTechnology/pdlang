//! Unit tests of src/lower/signal.rs.
//!
//! Expected values come from the documented rules, not from the current output: the doc comments of signal.rs,
//! hvcc's `libs/cyclone/*.pd` and `PdBinopObject.py` (the cyclone names and which abstraction ends in
//! `__bitsafe~f`), Pd 0.56-5's d_math.c (which double libm function each signal `mtof~` .. `rmstodb~` calls), hvcc's
//! `adc~` channel rule (pd2hv `PdAudioIoObject.to_hv`: Python `int()` of every arg, default `[1, 2]`) and the
//! memo-key families of `lower/memo.rs`. `TabSig` / `TabW` values are never constructed here:
//! the table readers' `Signal`s are resolved from parsed libpd-mode patches.
use super::*;
use crate::lower::*;
use pdlang_front::expr::{Ex, Lit, Loc};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use pdlang_front::pdparse::CompatMode;

fn pp(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    p.compat = mode;
    p
}

fn s(k: usize) -> Signal {
    Signal::Sig(node_key(NodeId::new(k)), 0.0)
}

fn bs(k: usize) -> Rc<Signal> {
    Rc::new(s(k))
}

fn sig_r(k: usize) -> BinRight {
    BinRight::Signal(bs(k))
}

fn num() -> Ex {
    Ex::Num {
        lit: Lit::Dbl(1.0),
        loc: Loc { atom: 0, off: 0 },
    }
}

fn sorted(mut v: Vec<usize>) -> Vec<usize> {
    v.sort_unstable();
    v
}

fn kid_keys(sig: &Signal) -> Vec<usize> {
    sorted(
        sig.kids()
            .iter()
            .map(|k| k.memo_key().expect_node().index())
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------------------------
// FilterKind
// ---------------------------------------------------------------------------------------------------------------

/// `is_composite`: "the lop~ / hip~ / bp~ composites with init-time coefficients"; every other kind
/// (the user filters `rpole~` / `rzero~` / `rzero_rev~`, the pd-mode kinds and the table slots) carries no k-rate
/// constants.
#[test]
fn filter_kind_composites_are_lop_hip_bp() {
    use FilterKind::*;
    let all = [
        Lop,
        Hip,
        Bp,
        RPoleSig,
        RZeroSig,
        RZeroRevSig,
        BiquadArgs,
        PdBiquad,
        CPole,
        CZero,
        CZeroRev,
        Samphold,
        Vcf,
        PdVcf,
        PdLop,
        PdHip,
        PdSlop,
        PdLopSig,
        PdRPole,
        PdCPole,
        PdCZero,
        PdCZeroRev,
        PdFexpr,
        PdTab,
        PdTabOsc,
        PdTabPlay,
    ];
    for k in all {
        assert_eq!(
            k.is_composite(),
            matches!(k, Lop | Hip | Bp),
            "{:?}.is_composite()",
            k
        );
    }
    // The slot word counts the doc comments give: last + the block count; lastre, lastim + the block count.
    assert_eq!(PD_FILT_WORDS, 2);
    assert_eq!(PD_CFILT_WORDS, 3);
}

// ---------------------------------------------------------------------------------------------------------------
// UnOp
// ---------------------------------------------------------------------------------------------------------------

/// Every `UnOp`, its documented intrinsic / libm symbol, and whether it is a cyclone libm call or a Pd acoustic op.
/// `Abs` / `Exp` / `Sqrt`: `llvm.fabs.f32` / `llvm.exp.f32` / `llvm.sqrt.f32` (`Signal::Unary`'s doc). `Log2`: a
/// `nobuiltin` call to `logf`. The cyclone ops: the libm float function (HvUtils.h:238-249). `Bitsafe`: the fabs it
/// compares. The Pd forms: the double function d_math.c calls (mtof `exp(0.0577622650 * f)`, dbtopow / dbtorms
/// `exp((LOGTEN * 0.1 / 0.05) * (f - 100))`, ftom / powtodb / rmstodb `log(..)`).
const UNOPS: [(UnOp, &str, bool, bool); 23] = [
    (UnOp::Abs, "llvm.fabs.f32", false, false),
    (UnOp::Exp, "llvm.exp.f32", false, false),
    (UnOp::Sqrt, "llvm.sqrt.f32", false, false),
    (UnOp::Log2, "logf", false, false),
    (UnOp::Sin, "sinf", true, false),
    (UnOp::Cos, "cosf", true, false),
    (UnOp::Tan, "tanf", true, false),
    (UnOp::Asin, "asinf", true, false),
    (UnOp::Acos, "acosf", true, false),
    (UnOp::Atan, "atanf", true, false),
    (UnOp::Sinh, "sinhf", true, false),
    (UnOp::Cosh, "coshf", true, false),
    (UnOp::Tanh, "tanhf", true, false),
    (UnOp::Asinh, "asinhf", true, false),
    (UnOp::Acosh, "acoshf", true, false),
    (UnOp::Atanh, "atanhf", true, false),
    (UnOp::Bitsafe, "llvm.fabs.f32", false, false),
    (UnOp::PdMtof, "exp", false, true),
    (UnOp::PdFtom, "log", false, true),
    (UnOp::PdDbtopow, "exp", false, true),
    (UnOp::PdDbtorms, "exp", false, true),
    (UnOp::PdPowtodb, "log", false, true),
    (UnOp::PdRmstodb, "log", false, true),
];

#[test]
fn unop_intrinsic_and_kind() {
    for (op, name, libm, acoustic) in UNOPS {
        assert_eq!(op.intrinsic(), name, "{:?}.intrinsic()", op);
        assert_eq!(op.is_libm(), libm, "{:?}.is_libm()", op);
        assert_eq!(op.is_pd_acoustic(), acoustic, "{:?}.is_pd_acoustic()", op);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The cyclone helpers
// ---------------------------------------------------------------------------------------------------------------

/// hvcc's `libs/cyclone/<name>~.pd` one-inlet transcendental abstractions, their heavy op, and whether the body
/// ends in `__bitsafe~f` (acos~ acosh~ asin~ atanh~ do; measured with grep on the hvcc checkout).
const CYC_UN: [(&str, UnOp, bool); 12] = [
    ("sinx~", UnOp::Sin, false),
    ("cosx~", UnOp::Cos, false),
    ("tanx~", UnOp::Tan, false),
    ("asin~", UnOp::Asin, true),
    ("acos~", UnOp::Acos, true),
    ("atan~", UnOp::Atan, false),
    ("sinh~", UnOp::Sinh, false),
    ("cosh~", UnOp::Cosh, false),
    ("tanh~", UnOp::Tanh, false),
    ("asinh~", UnOp::Asinh, false),
    ("acosh~", UnOp::Acosh, true),
    ("atanh~", UnOp::Atanh, true),
];

/// pd2hv `PdBinopObject`'s `__PD_HEAVY_DICT_CYCLONE` (both spellings of each comparison) and the `libs/cyclone`
/// bitwise abstractions (`bitand~` = `__bit_and~f`, `bitor~` = `__bit_or~f`, `bitxor~` = `__exc_or~f`).
const CYC_BIN: [(&str, CmpOp, bool); 15] = [
    (">~", CmpOp::Gt, false),
    ("greaterthan~", CmpOp::Gt, false),
    (">=~", CmpOp::Gte, false),
    ("greaterthaneq~", CmpOp::Gte, false),
    ("<~", CmpOp::Lt, false),
    ("lessthan~", CmpOp::Lt, false),
    ("<=~", CmpOp::Lte, false),
    ("lessthaneq~", CmpOp::Lte, false),
    ("==~", CmpOp::Eq, false),
    ("equals~", CmpOp::Eq, false),
    ("!=~", CmpOp::Neq, false),
    ("notequals~", CmpOp::Neq, false),
    ("bitand~", CmpOp::BitAnd, true),
    ("bitor~", CmpOp::BitOr, true),
    ("bitxor~", CmpOp::BitXor, true),
];

const CYC_TRIG2: [&str; 3] = ["atan2~", "poltocar~", "cartopol~"];

/// Names that are no cyclone signal class here: vanilla objects, control forms, a doubled prefix, another
/// library's prefix and the wrong case. (cyclone's `bitsafe~` is no `cyclone_unop` either: hvcc mode lowers it as the
/// `__bitsafe~f` op alone, `hv_bitsafe_tests.rs`.)
const NOT_CYC: [&str; 12] = [
    "osc~",
    "cos~",
    "max~",
    ">",
    "atan",
    "cyclone/",
    "cyclone/cyclone/sinx~",
    "cyclone/cyclone/<~",
    "else/sinx~",
    "Cyclone/sinx~",
    "SINX~",
    "",
];

#[test]
fn cyclone_unop_names() {
    for (name, op, safe) in CYC_UN {
        for spelt in [name.to_string(), format!("cyclone/{}", name)] {
            assert_eq!(cyclone_unop(&spelt), Some((op, safe)), "{}", spelt);
            assert!(is_cyclone_signal_class(&spelt), "{}", spelt);
            assert!(!is_cyclone_bitwise(&spelt), "{}", spelt);
            assert!(!is_cyclone_comparison(&spelt), "{}", spelt);
            assert!(!is_cyclone_trig2(&spelt), "{}", spelt);
            assert!(!is_cyclone_bitnot(&spelt), "{}", spelt);
            assert_eq!(cyclone_binop(&spelt), None, "{}", spelt);
        }
    }
    for name in NOT_CYC.iter().chain(CYC_TRIG2.iter()) {
        assert_eq!(cyclone_unop(name), None, "{}", name);
    }
    for (name, _, _) in CYC_BIN {
        assert_eq!(cyclone_unop(name), None, "{}", name);
    }
}

#[test]
fn cyclone_binop_names() {
    for (name, op, bitwise) in CYC_BIN {
        for spelt in [name.to_string(), format!("cyclone/{}", name)] {
            assert_eq!(cyclone_binop(&spelt), Some((op, bitwise)), "{}", spelt);
            assert!(is_cyclone_signal_class(&spelt), "{}", spelt);
            assert_eq!(is_cyclone_bitwise(&spelt), bitwise, "{}", spelt);
            assert_eq!(is_cyclone_comparison(&spelt), !bitwise, "{}", spelt);
            assert!(!is_cyclone_bitnot(&spelt), "{}", spelt);
            assert!(!is_cyclone_trig2(&spelt), "{}", spelt);
        }
    }
    for name in NOT_CYC
        .iter()
        .chain(CYC_TRIG2.iter())
        .chain(["bitnot~", "cyclone/bitnot~"].iter())
    {
        assert_eq!(cyclone_binop(name), None, "{}", name);
        assert!(!is_cyclone_comparison(name), "{}", name);
    }
}

/// `bitnot~` (`libs/cyclone/bitnot~.pd` = `__bit_not~f`) is a bitwise abstraction but no binop; `atan2~`
/// `poltocar~` `cartopol~` are the multi-inlet transcendental ones; each in both spellings.
#[test]
fn cyclone_bitnot_and_trig2_names() {
    for spelt in ["bitnot~", "cyclone/bitnot~"] {
        assert!(is_cyclone_bitnot(spelt), "{}", spelt);
        assert!(is_cyclone_bitwise(spelt), "{}", spelt);
        assert!(is_cyclone_signal_class(spelt), "{}", spelt);
        assert!(!is_cyclone_comparison(spelt), "{}", spelt);
        assert!(!is_cyclone_trig2(spelt), "{}", spelt);
    }
    for name in CYC_TRIG2 {
        for spelt in [name.to_string(), format!("cyclone/{}", name)] {
            assert!(is_cyclone_trig2(&spelt), "{}", spelt);
            assert!(is_cyclone_signal_class(&spelt), "{}", spelt);
            assert!(!is_cyclone_bitwise(&spelt), "{}", spelt);
            assert!(!is_cyclone_bitnot(&spelt), "{}", spelt);
        }
    }
    for name in NOT_CYC {
        assert!(!is_cyclone_bitnot(name), "{}", name);
        assert!(!is_cyclone_trig2(name), "{}", name);
        assert!(!is_cyclone_bitwise(name), "{}", name);
        assert!(!is_cyclone_signal_class(name), "{}", name);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// adc~
// ---------------------------------------------------------------------------------------------------------------

/// `adc_out_key`: one key per (node, outlet); `cfilt_out1_key`: one per node, never a node's own key nor an `adc~`
/// outlet's, `cos~` inner node's, fan-in add's, `hip~` or `clip~` inner node's.
#[test]
fn adc_and_cfilt_keys() {
    let mut seen = std::collections::HashSet::new();
    for node in 0..200 {
        for outlet in 0..64 {
            let k = adc_out_key(NodeId::new(node), OutletIdx::new(outlet));
            assert!(seen.insert(k), "adc key ({}, {}) repeats", node, outlet);
            assert_ne!(k, node_key(NodeId::new(node)));
        }
    }
    for node in 0..10_000 {
        let k = cfilt_out1_key(NodeId::new(node));
        assert!(seen.insert(k), "cfilt key {} meets another", node);
        assert_ne!(k, node_key(NodeId::new(node)));
        assert_ne!(k, cos_inner_key(NodeId::new(node), 0));
        assert_ne!(k, fanin_add_key(NodeId::new(node), InletIdx::new(0), 0));
        assert_ne!(k, hip_inner_key(NodeId::new(node), 1));
        assert_ne!(k, clip_inner_key(NodeId::new(node)));
    }
}

/// The `adc~` node of a one-object patch with `args` as its creation arguments.
fn adc_node(args: &str) -> pdparse::Node {
    let text = format!("#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~{};\n", args);
    let p = pp(&text, CompatMode::Hvcc);
    p.nodes
        .into_iter()
        .find(|n| n.name == "adc~")
        .expect("adc~")
}

/// hvcc's channel list: no argument = `[1, 2]`; else Python `int()` of every argument, so a leading `+` and leading
/// zeros are integers; a channel outside 1..=64 and a non-integer are hard errors, named by their text.
#[test]
fn adc_channel_lists() {
    assert_eq!(adc_channels(&adc_node("")), Ok(vec![1, 2]));
    assert_eq!(adc_channels(&adc_node(" 3")), Ok(vec![3]));
    assert_eq!(adc_channels(&adc_node(" 3 1 64")), Ok(vec![3, 1, 64]));
    assert_eq!(adc_channels(&adc_node(" +2 007")), Ok(vec![2, 7]));
    let range = |tok: &str| {
        Diag::from(format!("adc~ (node 0) channel {} is outside 1..64", tok))
            .code(Code::IoChannel)
            .at_node(NodeId::new(0), "adc~")
    };
    let not_int = |tok: &str| {
        Diag::from(format!(
            "adc~ (node 0) channel argument `{}` is not an integer (hvcc parses it with int())",
            tok
        ))
        .code(Code::IoChannel)
        .at_node(NodeId::new(0), "adc~")
    };
    assert_eq!(adc_channels(&adc_node(" 0")), Err(range("0")));
    assert_eq!(adc_channels(&adc_node(" 65")), Err(range("65")));
    assert_eq!(adc_channels(&adc_node(" 2 65")), Err(range("65")));
    // Larger than u64: the parse saturates, still outside the range.
    let big = "99999999999999999999999";
    assert_eq!(
        adc_channels(&adc_node(&format!(" {}", big))),
        Err(range(big))
    );
    for tok in ["1.5", "-1", "+", "x", "2a", "1e1"] {
        assert_eq!(
            adc_channels(&adc_node(&format!(" 1 {}", tok))),
            Err(not_int(tok)),
            "{}",
            tok
        );
    }
}

/// libpd / pdlang mode: Pd's channel numbers (src/d_dac.c `adc_new`: each arg's float truncated toward 0, a symbol
/// 0), a channel below 1 listed as 0 (an outlet Pd zeroes), above 64 and the multichannel `-m` refused.
#[test]
fn adc_channel_lists_pd_modes() {
    let pd = |args: &str| adc_channels_mode(&adc_node(args), true);
    assert_eq!(pd(""), Ok(vec![1, 2]));
    assert_eq!(pd(" 2.0 1.5 2.9 1e0"), Ok(vec![2, 1, 2, 1]));
    assert_eq!(pd(" -1 0 0.5 -0.5 left +2"), Ok(vec![0, 0, 0, 0, 0, 0]));
    assert_eq!(pd(" 64 1"), Ok(vec![64, 1]));
    assert_eq!(
        pd(" 65"),
        Err(Diag::from("adc~ (node 0) channel 65 is outside 1..64")
            .code(Code::IoChannel)
            .at_node(NodeId::new(0), "adc~"))
    );
    let e = pd(" -m 2").unwrap_err();
    assert!(
        e.text().contains("`-m`") && !e.text().contains("hvcc"),
        "{}",
        e
    );
}

/// `adc_num_inputs`: `max(input_channel_set)` over every `adc~` of the patch, connected or not; 0 without one; the
/// first bad channel list is the error.
#[test]
fn adc_num_inputs_is_the_largest_channel() {
    let patch = |objs: &str| {
        pp(
            &format!("#N canvas 0 0 1 1 10;\n{}", objs),
            CompatMode::Hvcc,
        )
    };
    assert_eq!(adc_num_inputs(&patch("#X obj 0 0 osc~ 1;\n")), Ok(0));
    assert_eq!(adc_num_inputs(&patch("#X obj 0 0 adc~;\n")), Ok(2));
    assert_eq!(adc_num_inputs(&patch("#X obj 0 0 adc~ 1;\n")), Ok(1));
    assert_eq!(
        adc_num_inputs(&patch("#X obj 0 0 adc~ 3 1;\n#X obj 0 0 adc~;\n")),
        Ok(3)
    );
    assert_eq!(
        adc_num_inputs(&patch(
            "#X obj 0 0 adc~;\n#X obj 0 0 adc~ 2 7 3;\n#X obj 0 0 adc~ 4;\n"
        )),
        Ok(7)
    );
    assert_eq!(
        adc_num_inputs(&patch("#X obj 0 0 adc~ 5;\n#X obj 0 0 adc~ 0;\n")),
        Err(Diag::from("adc~ (node 1) channel 0 is outside 1..64")
            .code(Code::IoChannel)
            .at_node(NodeId::new(1), "adc~"))
    );
}

// ---------------------------------------------------------------------------------------------------------------
// queue_diag / queue_refusal_census
// ---------------------------------------------------------------------------------------------------------------

/// `[loadbang] -> [del 100] -> [440( -> [osc~] -> [dac~]`: a run-time queue patch with one delay.
const QPATCH: &str =
    "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 del 100;\n#X msg 0 0 440;\n\
#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

/// `queue_diag` is the run-time queue's verdict after the front-end rewrites: on an accepted patch its seven
/// numbers are the queue plan's (target 0 the loadbang; one delay; capacity 8 x delays + 1, + 1 per flushed delay);
/// `queue_refusal_census` then has the one line `queue_census` writes for an accepted patch.
#[test]
fn queue_diag_reports_the_queue_plan() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pp(QPATCH, mode);
        let fe =
            super::super::build::front_end_passes(&p, &super::super::build::no_checks, &mut |_| {})
                .expect("rewrites");
        let q = pdlang_control::control::build_queue(&fe).expect("queue");
        assert!(!q.targets.is_empty(), "{:?}", mode);
        assert_eq!(q.delays.len(), 1, "{:?}", mode);
        assert!(
            q.capacity == 9 || q.capacity == 10,
            "{:?} {}",
            mode,
            q.capacity
        );
        let (flat, shared) = q.program_sizes();
        let want = format!(
            "targets {} delays {} envs {} capacity {} flat-stmts {} shared-stmts {} procs {}",
            q.targets.len(),
            q.delays.len(),
            q.envs.len(),
            q.capacity,
            flat,
            shared,
            q.n_procs()
        );
        assert_eq!(queue_diag(&p), Ok(want), "{:?}", mode);
        assert_eq!(
            queue_refusal_census(&p),
            vec!["queue: OK after the removals above".to_string()],
            "{:?}",
            mode
        );
    }
}

/// The class check runs with `adc~` and `env~` admitted: an `env~` / `adc~` patch is not refused by the class
/// check's text for them (which `check_lowered_classes_env(.., false, false)` gives), while a class the queue does
/// not lower (hvcc mode's `fexpr~`, which hvcc does not have) is `queue_diag`'s error and the census's first
/// refusal.
#[test]
fn queue_diag_class_check() {
    let envp = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~ 1;\n#X obj 0 0 env~;\n#X obj 0 0 dac~;\n\
#X obj 0 0 osc~ 1;\n#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 3 0 2 1;\n";
    let p = pp(envp, CompatMode::Hvcc);
    let fe =
        super::super::build::front_end_passes(&p, &super::super::build::no_checks, &mut |_| {})
            .expect("rewrites");
    let strict = pdlang_control::control::check_lowered_classes_env(&fe, false, false)
        .expect_err("strict refuses");
    let env_only = pdlang_control::control::check_lowered_classes_env(&fe, true, false)
        .expect_err("env~ refused");
    assert!(pdlang_control::control::check_lowered_classes_env(&fe, true, true).is_ok());
    let r = queue_diag(&p);
    assert_ne!(r.as_ref().err().map(Diag::text), Some(strict.text()));
    assert_ne!(r.as_ref().err().map(Diag::text), Some(env_only.text()));

    let fx =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 1;\n#X obj 0 0 fexpr~ $x1;\n#X obj 0 0 dac~;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n";
    let p = pp(fx, CompatMode::Hvcc);
    let fe =
        super::super::build::front_end_passes(&p, &super::super::build::no_checks, &mut |_| {})
            .expect("rewrites");
    let e = pdlang_control::control::check_lowered_classes_env(&fe, true, true)
        .expect_err("fexpr~ refused");
    assert_eq!(queue_diag(&p), Err(e.clone()));
    let census = queue_refusal_census(&p);
    assert_eq!(census.first(), Some(&format!("refusal: {}", e)));
    assert_eq!(census, pdlang_control::control::queue_census(&fe));
}

/// A refusal of the queue build itself (after the class check passes) is `queue_diag`'s error: a `metro` period
/// that is no `hv_uint32_t` at 192 kHz (`1e8` ms x 192). The rewrites' stderr warnings (pd2hv's for the non-number
/// argument of `-~ foo`) are dropped: the verdict is the queue plan's, and nothing is printed.
#[test]
fn queue_diag_build_refusal_and_dropped_warnings() {
    let met =
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1e+08;\n#X msg 0 0 440;\n\
#X obj 0 0 osc~;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n";
    let p = pp(met, CompatMode::Hvcc);
    let fe =
        super::super::build::front_end_passes(&p, &super::super::build::no_checks, &mut |_| {})
            .expect("rewrites");
    assert!(pdlang_control::control::check_lowered_classes_env(&fe, true, true).is_ok());
    let e = pdlang_control::control::build_queue(&fe).expect_err("period refused");
    assert_eq!(queue_diag(&p), Err(e.clone()));
    assert_eq!(
        queue_refusal_census(&p).first(),
        Some(&format!("refusal: {}", e))
    );

    let warn = "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 440;\n#X obj 0 0 osc~;\n\
#X obj 0 0 -~ foo;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 4 0;\n";
    let p = pp(warn, CompatMode::Hvcc);
    let mut warns = Vec::new();
    let fe = super::super::build::front_end_passes(&p, &super::super::build::no_checks, &mut |w| {
        warns.push(w.to_string())
    })
    .expect("rewrites");
    assert!(!warns.is_empty(), "the patch makes a rewrite warning");
    let q = pdlang_control::control::build_queue(&fe).expect("queue");
    let r = queue_diag(&p).expect("accepted");
    assert!(
        r.starts_with(&format!("targets {} delays 0 envs 0 ", q.targets.len())),
        "{}",
        r
    );
    assert_eq!(
        queue_refusal_census(&p),
        vec!["queue: OK after the removals above".to_string()]
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Signal: kids / find / memo_key
// ---------------------------------------------------------------------------------------------------------------

/// One value of every `Signal` variant this file can build without a `TabSig` (the table readers are resolved
/// from a patch below), each with its memo key and the nodes of its direct operands: `k * 1000 + j`.
fn every_variant() -> Vec<(Signal, MemoKey, Vec<usize>)> {
    let n = node_key;
    let fx = super::super::sigexpr::FexprBox {
        exprs: vec![num()],
        leaves: Vec::new(),
        inlets: 1,
        depth: 0,
        xr: Vec::new(),
        yr: Vec::new(),
        x1_zero: false,
    };
    let gate = GateSpec {
        canvas: 1,
        flag: s(44_001),
        exits: vec![(n(NodeId::new(44_100)), s(44_002))],
        inputs: vec![s(44_003), s(44_004)],
    };
    vec![
        (Signal::Osc(n(NodeId::new(1)), 0), n(NodeId::new(1)), vec![]),
        (
            Signal::Sig(n(NodeId::new(2)), 0.5),
            n(NodeId::new(2)),
            vec![],
        ),
        (
            Signal::Mul(n(NodeId::new(3)), bs(3001), sig_r(3002)),
            n(NodeId::new(3)),
            vec![3001, 3002],
        ),
        (
            Signal::Add(n(NodeId::new(4)), bs(4001), BinRight::Scalar(2.0)),
            n(NodeId::new(4)),
            vec![4001],
        ),
        (
            Signal::Sub(n(NodeId::new(5)), bs(5001), sig_r(5002)),
            n(NodeId::new(5)),
            vec![5001, 5002],
        ),
        (
            Signal::Div(n(NodeId::new(6)), bs(6001), BinRight::Scalar(0.0)),
            n(NodeId::new(6)),
            vec![6001],
        ),
        (
            Signal::Max(n(NodeId::new(7)), bs(7001), sig_r(7002)),
            n(NodeId::new(7)),
            vec![7001, 7002],
        ),
        (
            Signal::Min(n(NodeId::new(8)), bs(8001), BinRight::Scalar(1.0)),
            n(NodeId::new(8)),
            vec![8001],
        ),
        (
            Signal::Pow(n(NodeId::new(9)), bs(9001), sig_r(9002)),
            n(NodeId::new(9)),
            vec![9001, 9002],
        ),
        (
            Signal::PdPow(n(NodeId::new(47)), bs(47_001), sig_r(47_002)),
            n(NodeId::new(47)),
            vec![47_001, 47_002],
        ),
        (
            Signal::PdPow(n(NodeId::new(48)), bs(48_001), BinRight::Scalar(0.5)),
            n(NodeId::new(48)),
            vec![48_001],
        ),
        (
            Signal::LogBin(
                n(NodeId::new(45)),
                bs(45_001),
                sig_r(45_002),
                LogClass::Vector,
            ),
            n(NodeId::new(45)),
            vec![45_001, 45_002],
        ),
        (
            Signal::LogBin(
                n(NodeId::new(46)),
                bs(46_001),
                BinRight::Scalar(2.0),
                LogClass::Scalar,
            ),
            n(NodeId::new(46)),
            vec![46_001],
        ),
        (
            Signal::Cmp(n(NodeId::new(10)), CmpOp::Lt, bs(10_001), sig_r(10_002)),
            n(NodeId::new(10)),
            vec![10_001, 10_002],
        ),
        (
            Signal::Cmp(
                n(NodeId::new(11)),
                CmpOp::BitAnd,
                bs(11_001),
                BinRight::Scalar(3.0),
            ),
            n(NodeId::new(11)),
            vec![11_001],
        ),
        (
            Signal::BitNot(n(NodeId::new(12)), bs(12_001)),
            n(NodeId::new(12)),
            vec![12_001],
        ),
        (
            Signal::Atan2(n(NodeId::new(13)), bs(13_001), bs(13_002)),
            n(NodeId::new(13)),
            vec![13_001, 13_002],
        ),
        (
            Signal::Phasor(n(NodeId::new(14)), 0),
            n(NodeId::new(14)),
            vec![],
        ),
        (
            Signal::Floor(n(NodeId::new(15)), bs(15_001)),
            n(NodeId::new(15)),
            vec![15_001],
        ),
        (
            Signal::RPole(n(NodeId::new(16)), 0, bs(16_001)),
            n(NodeId::new(16)),
            vec![16_001],
        ),
        (
            Signal::RZero(n(NodeId::new(17)), 0, bs(17_001)),
            n(NodeId::new(17)),
            vec![17_001],
        ),
        (
            Signal::HipGain(n(NodeId::new(18)), 0, bs(18_001)),
            n(NodeId::new(18)),
            vec![18_001],
        ),
        (
            Signal::Noise(n(NodeId::new(19)), 0),
            n(NodeId::new(19)),
            vec![],
        ),
        (
            Signal::Biquad(n(NodeId::new(20)), 0, bs(20_001)),
            n(NodeId::new(20)),
            vec![20_001],
        ),
        (
            Signal::VarRead(n(NodeId::new(21)), 0),
            n(NodeId::new(21)),
            vec![],
        ),
        (
            Signal::Fma(n(NodeId::new(22)), bs(22_001), sig_r(22_002), sig_r(22_003)),
            n(NodeId::new(22)),
            vec![22_001, 22_002, 22_003],
        ),
        (
            Signal::Fma(
                n(NodeId::new(23)),
                bs(23_001),
                BinRight::Scalar(2.0),
                sig_r(23_003),
            ),
            n(NodeId::new(23)),
            vec![23_001, 23_003],
        ),
        (
            Signal::Fma(
                n(NodeId::new(24)),
                bs(24_001),
                sig_r(24_002),
                BinRight::Scalar(1.0),
            ),
            n(NodeId::new(24)),
            vec![24_001, 24_002],
        ),
        (
            Signal::Unary(n(NodeId::new(25)), UnOp::Abs, bs(25_001)),
            n(NodeId::new(25)),
            vec![25_001],
        ),
        (
            Signal::SqrtPos(n(NodeId::new(26)), bs(26_001)),
            n(NodeId::new(26)),
            vec![26_001],
        ),
        (
            Signal::RSqrtPd(n(NodeId::new(54)), bs(54_001)),
            n(NodeId::new(54)),
            vec![54_001],
        ),
        (
            Signal::RPoleSig(n(NodeId::new(27)), 0, bs(27_001), None),
            n(NodeId::new(27)),
            vec![27_001],
        ),
        (
            Signal::RPoleSig(n(NodeId::new(28)), 0, bs(28_001), Some(bs(28_002))),
            n(NodeId::new(28)),
            vec![28_001, 28_002],
        ),
        (
            Signal::RZeroSig(n(NodeId::new(29)), 0, bs(29_001), Some(bs(29_002)), false),
            n(NodeId::new(29)),
            vec![29_001, 29_002],
        ),
        (
            Signal::RZeroSig(n(NodeId::new(30)), 0, bs(30_001), None, true),
            n(NodeId::new(30)),
            vec![30_001],
        ),
        (
            Signal::CFilt(
                cfilt_out1_key(NodeId::new(31)),
                NodeId::new(31),
                0,
                FilterKind::CPole,
                OutletIdx::new(1),
                vec![Some(s(31_001)), None, Some(s(31_003)), None],
            ),
            cfilt_out1_key(NodeId::new(31)),
            vec![31_001, 31_003],
        ),
        (
            Signal::DelRead(n(NodeId::new(32)), 0),
            n(NodeId::new(32)),
            vec![],
        ),
        (
            Signal::VdRead(n(NodeId::new(33)), 0, bs(33_001)),
            n(NodeId::new(33)),
            vec![33_001],
        ),
        (Signal::Ctl(n(NodeId::new(34))), n(NodeId::new(34)), vec![]),
        (
            Signal::PhasorSig(n(NodeId::new(35)), 0, bs(35_001)),
            n(NodeId::new(35)),
            vec![35_001],
        ),
        (
            Signal::OscSig(n(NodeId::new(36)), 0, bs(36_001)),
            n(NodeId::new(36)),
            vec![36_001],
        ),
        (
            Signal::Samphold(n(NodeId::new(37)), 0, bs(37_001), bs(37_002)),
            n(NodeId::new(37)),
            vec![37_001, 37_002],
        ),
        (
            Signal::Adc(adc_out_key(NodeId::new(38), OutletIdx::new(1)), 1),
            adc_out_key(NodeId::new(38), OutletIdx::new(1)),
            vec![],
        ),
        (Signal::VcfCoef(3, 2), vcf_coef_key(3, 2), vec![]),
        (
            Signal::Expr(
                n(NodeId::new(40)),
                Box::new(num()),
                vec![s(40_001), s(40_002)],
                ExprSem::Pd,
            ),
            n(NodeId::new(40)),
            vec![40_001, 40_002],
        ),
        (
            Signal::Fexpr(
                n(NodeId::new(41)),
                NodeId::new(41),
                0,
                OutletIdx::new(0),
                Box::new(fx),
                vec![s(41_001)],
            ),
            n(NodeId::new(41)),
            vec![41_001],
        ),
        (
            Signal::Gate(n(NodeId::new(42)), Box::new(gate)),
            n(NodeId::new(42)),
            vec![44_001, 44_002, 44_003, 44_004],
        ),
        (
            Signal::PdClip(
                n(NodeId::new(50)),
                bs(50_001),
                sig_r(50_002),
                BinRight::Scalar(0.0),
                false,
            ),
            n(NodeId::new(50)),
            vec![50_001, 50_002],
        ),
        (
            Signal::PdClip(
                n(NodeId::new(51)),
                bs(51_001),
                BinRight::Scalar(0.5),
                sig_r(51_003),
                true,
            ),
            n(NodeId::new(51)),
            vec![51_001, 51_003],
        ),
        (
            Signal::PdMax(n(NodeId::new(52)), bs(52_001), sig_r(52_002), false, true),
            n(NodeId::new(52)),
            vec![52_001, 52_002],
        ),
        (
            Signal::PdMin(
                n(NodeId::new(53)),
                bs(53_001),
                BinRight::Scalar(-0.0),
                true,
                false,
            ),
            n(NodeId::new(53)),
            vec![53_001],
        ),
    ]
}

/// `memo_key` is each variant's memo key (`CFilt` / `Adc` / `Expr` / `Fexpr` / `Gate` their first field,
/// `VcfCoef` its `vcf_coef_key`), and `kids` is every operand: a scalar `BinRight` and an unconnected (`None`)
/// inlet are none, a leaf has none.
#[test]
fn signal_memo_key_and_kids() {
    for (sig, key, kids) in every_variant() {
        assert_eq!(sig.memo_key(), key, "memo_key of key {}", key);
        assert_eq!(kid_keys(&sig), sorted(kids), "kids of key {}", key);
    }
}

/// `find` is the depth-first search for a memo key: the node itself first, then every operand's sub-tree, `None`
/// when no node has the key.
#[test]
fn signal_find() {
    let n = node_key;
    let all = every_variant();
    let root = Signal::Expr(
        n(NodeId::new(900_000)),
        Box::new(num()),
        all.iter().map(|(sg, _, _)| sg.clone()).collect(),
        ExprSem::Hvcc,
    );
    assert!(matches!(
        root.find(n(NodeId::new(900_000))),
        Some(Signal::Expr(k, ..)) if *k == n(NodeId::new(900_000))
    ));
    for (sig, key, kids) in &all {
        let f = root.find(*key).unwrap_or_else(|| panic!("find {}", key));
        assert_eq!(f.memo_key(), *key);
        assert_eq!(
            std::mem::discriminant(f),
            std::mem::discriminant(sig),
            "find {}",
            key
        );
        assert_eq!(kid_keys(f), sorted(kids.clone()), "find {}", key);
        for k in kids {
            assert!(
                matches!(root.find(n(NodeId::new(*k))), Some(Signal::Sig(kk, _)) if *kk == n(NodeId::new(*k))),
                "find {}",
                k
            );
        }
    }
    for absent in [0, 39, 43, 3003, 44_100, 900_001] {
        assert!(
            root.find(n(NodeId::new(absent))).is_none(),
            "find {}",
            absent
        );
    }
    // A key of another family is never found under a node's key, and the reverse.
    assert!(root.find(cfilt_out1_key(NodeId::new(38))).is_none());
    assert!(root.find(n(NodeId::new(31))).is_none());
    // A deep chain: the leaf four levels down, and a scalar right operand holds nothing.
    let chain = Signal::Mul(
        n(NodeId::new(1)),
        Rc::new(Signal::Add(
            n(NodeId::new(2)),
            Rc::new(Signal::Floor(n(NodeId::new(3)), bs(4))),
            BinRight::Scalar(4.0),
        )),
        BinRight::Scalar(4.0),
    );
    assert!(
        matches!(chain.find(n(NodeId::new(4))), Some(Signal::Sig(k, _)) if *k == n(NodeId::new(4)))
    );
    assert!(
        matches!(chain.find(n(NodeId::new(3))), Some(Signal::Floor(k, _)) if *k == n(NodeId::new(3)))
    );
    assert!(chain.find(n(NodeId::new(5))).is_none());
    assert!(Signal::Sig(n(NodeId::new(7)), 0.0)
        .find(n(NodeId::new(7)))
        .is_some());
    assert!(Signal::Sig(n(NodeId::new(7)), 0.0)
        .find(n(NodeId::new(8)))
        .is_none());
}

/// The table readers, resolved from a libpd / pdlang-mode patch (never built by hand: w1 may add fields to
/// `TabSig`): `tabread~` (node 1) reads its index signal, `tabread4~` (node 2) its index and its onset (an
/// unconnected inlet 1 is a zero `sig~`, still an operand), `tabosc4~` (node 3) its frequency, `tabplay~` (node 4) is
/// a leaf. Each is found in the dac~ roots by its node index.
#[test]
fn table_readers_from_a_patch() {
    let text = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 tabread4~ t;\n\
#X obj 0 0 tabosc4~ t;\n#X obj 0 0 tabplay~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 table t 8;\n#X obj 0 0 r pin;\n\
#X connect 0 0 1 0;\n#X connect 0 0 2 0;\n#X connect 0 0 3 0;\n#X connect 1 0 5 0;\n#X connect 2 0 5 0;\n\
#X connect 3 0 5 1;\n#X connect 4 0 5 1;\n";
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let p = pp(text, mode);
        let p = super::super::build::front_end_passes(
            &p,
            &super::super::build::graph_checks,
            &mut |_| {},
        )
        .expect("rewrites");
        let mut srp = SendRecvPlan::build(&p).expect("send / receive plan");
        srp.ctl = ControlPlan::build(&p).expect("control plan");
        let (mut o, mut l, mut n) = (Vec::new(), Vec::new(), Vec::new());
        let roots: Vec<Signal> = (0..2)
            .map(|i| {
                resolve_signal(
                    &p,
                    NodeId::new(5),
                    InletIdx::new(i),
                    &mut o,
                    &mut l,
                    &mut n,
                    &srp,
                )
                .expect("resolves")
            })
            .collect();
        let find = |k: usize| {
            roots
                .iter()
                .find_map(|r| r.find(node_key(NodeId::new(k))))
                .expect("found")
        };
        let r1 = find(1);
        assert!(matches!(r1, Signal::TabRead(_, _, _, None)), "{:?}", mode);
        assert_eq!(r1.memo_key(), node_key(NodeId::new(1)));
        assert_eq!(kid_keys(r1), vec![0]);
        let r2 = find(2);
        assert!(
            matches!(r2, Signal::TabRead(_, _, _, Some(_))),
            "{:?}",
            mode
        );
        assert_eq!(r2.memo_key(), node_key(NodeId::new(2)));
        assert_eq!(r2.kids().len(), 2);
        assert!(r2
            .kids()
            .iter()
            .any(|k| k.memo_key() == node_key(NodeId::new(0))));
        let r3 = find(3);
        assert!(matches!(r3, Signal::TabOsc(..)), "{:?}", mode);
        assert_eq!(r3.memo_key(), node_key(NodeId::new(3)));
        assert_eq!(kid_keys(r3), vec![0]);
        let r4 = find(4);
        assert!(matches!(r4, Signal::TabPlay(..)), "{:?}", mode);
        assert_eq!(r4.memo_key(), node_key(NodeId::new(4)));
        assert!(r4.kids().is_empty());
    }
}

/// The predicates in `pdlang_control::cyclone_classes` (plain name tables, used by control)
/// agree with this file's `cyclone_binop` / `cyclone_unop` (which carry the enums) on every name either side
/// lists, in both spellings, and on names neither knows.
#[test]
fn predicates_agree_with_lowers_tables() {
    use pdlang_control::cyclone_classes::{BITWISE_BINOPS, COMPARISONS, UNOPS};
    let mut names: Vec<String> = Vec::new();
    let known = COMPARISONS
        .iter()
        .chain(BITWISE_BINOPS)
        .chain(UNOPS)
        .copied()
        .chain(CYC_UN.iter().map(|t| t.0))
        .chain(CYC_BIN.iter().map(|t| t.0))
        .chain(CYC_TRIG2)
        .chain(NOT_CYC)
        .chain(["bitnot~", "+~", "bitnot", "sinx", ""]);
    for n in known {
        names.push(n.to_string());
        names.push(format!("cyclone/{}", n));
    }
    for n in &names {
        let bin = cyclone_binop(n);
        let un = cyclone_unop(n);
        assert_eq!(
            is_cyclone_comparison(n),
            matches!(bin, Some((_, false))),
            "{}",
            n
        );
        assert_eq!(
            is_cyclone_bitwise(n),
            matches!(bin, Some((_, true))) || is_cyclone_bitnot(n),
            "{}",
            n
        );
        assert_eq!(
            is_cyclone_signal_class(n),
            bin.is_some() || un.is_some() || is_cyclone_bitnot(n) || is_cyclone_trig2(n),
            "{}",
            n
        );
    }
    // Every name the `pdlang_control::cyclone_classes` tables list is one `lower` lowers, and the reverse.
    for n in COMPARISONS.iter().chain(BITWISE_BINOPS) {
        assert!(cyclone_binop(n).is_some(), "{}", n);
    }
    for n in UNOPS {
        assert!(cyclone_unop(n).is_some(), "{}", n);
    }
    assert_eq!(COMPARISONS.len() + BITWISE_BINOPS.len(), CYC_BIN.len());
    assert_eq!(UNOPS.len(), CYC_UN.len());
}

// ---------------------------------------------------------------------------------------------------------------
// An --ext-path external named like a cyclone kernel
// ---------------------------------------------------------------------------------------------------------------

/// A unit descriptor (one signal inlet, one signal outlet) for the class `cosh~`, as `tests/tools/ext_descgen.py` writes
/// ELSE's `tanh~`. The registry of loaded descriptors is the process's: no other test of this crate builds a bare
/// `cosh~` in a pd mode.
const COSH_DESC: &str = "class              cosh~\n\
setup              cosh_tilde_setup\n\
library            else ea4610c  Source/Audio/cosh~.c  sha256 0  licence WTFPL\n\
pd                 0.56-5 f009fd8d  extrt 1\n\
creation           (none)\n\
inlets             s\n\
outlets            s\n\
methods            signal dsp(!)\n\
size               48\n\
heap_ctor          const 0\n\
heap_msg           0\n\
clocks             0\n\
alloc_in_perform   no\n\
emits_from_perform no\n\
variadic           none\n";

/// `sig~ 0.25 -> <obj> -> dac~`, lowered in `mode` after an `--ext-path` load of `names` from a directory holding
/// [`COSH_DESC`] (the load the compile makes: the patch's names in a pd mode, none in hvcc mode).
fn ext_path_ir(obj: &str, mode: CompatMode, names: &[&str]) -> String {
    let d = std::env::temp_dir().join(format!("pdlang_cosh_ext_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    std::fs::write(d.join("cosh~.desc"), COSH_DESC).expect("write");
    pdlang_control::control::ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], names)
        .expect("the descriptor loads");
    let text = format!(
        "#N canvas 0 0 300 200 10;\n#X obj 23 21 sig~ 0.25;\n#X obj 23 51 {};\n#X obj 23 81 dac~;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n",
        obj
    );
    let ctx = inkwell::context::Context::create();
    let ir = crate::lower::build_ctx_module_from_graph_opts(
        &ctx,
        "t",
        &pp(&text, mode),
        None,
        crate::lower::DEFAULT_MAX_SR,
    )
    .unwrap_or_else(|e| panic!("{} in {:?}: {}", obj, mode, e))
    .print_to_string()
    .to_string();
    ir
}

/// Pd loads an external for a class it does not have built in: in libpd / pdlang mode a bare `cosh~` whose
/// descriptor is on `--ext-path` is that external (the externals runtime's `perform` and `dsp`, no `coshf`), while
/// `cyclone/cosh~` and hvcc mode keep cyclone's kernel (one `coshf` call, no runtime entry).
#[test]
fn an_ext_path_descriptor_of_a_cyclone_kernel_name_is_the_external_in_the_pd_modes() {
    // hvcc mode loads no descriptor (`compile::with_ext_path`): first, so the process registry is still empty
    let hv = ext_path_ir("cosh~", CompatMode::Hvcc, &[]);
    assert!(
        hv.contains("call float @coshf(") && !hv.contains("pdlang_ext_"),
        "{}",
        hv
    );
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ext_path_ir("cosh~", mode, &["sig~", "cosh~", "dac~"]);
        assert!(
            ir.contains("@pdlang_ext_perform(") && ir.contains("@pdlang_ext_dsp("),
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(!ir.contains("@coshf("), "{:?}\n{}", mode, ir);
        let kept = ext_path_ir("cyclone/cosh~", mode, &["sig~", "cyclone/cosh~", "dac~"]);
        assert!(
            kept.contains("@coshf(") && !kept.contains("@pdlang_ext_perform("),
            "{:?}\n{}",
            mode,
            kept
        );
    }
    let hv = ext_path_ir("cosh~", CompatMode::Hvcc, &[]);
    assert!(
        hv.contains("call float @coshf(") && !hv.contains("pdlang_ext_"),
        "{}",
        hv
    );
}
