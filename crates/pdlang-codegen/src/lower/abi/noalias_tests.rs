//! The ctx ABI's aliasing contract on the process function (`mark_process_aliasing`, docs/STATE-ABI.md
//! "Aliasing"): `noalias` on `ctx` and the block / audio alias scopes let LLVM keep state in registers across
//! the samples of one call, in every mode; in and out stay one scope, so an in-place host still works.
use super::super::*;
use super::test_proc::PlanarProcIn;
use inkwell::targets::{
    CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const MODES: [CompatMode; 3] = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];

/// `[adc~] -> [lop~ 500] -> [dac~ L R]`: the filter's state is in the ctx (block 0).
const PLOP: &str =
    "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 lop~ 500;\n#X obj 20 80 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 1 0 2 1;\n";

/// `[adc~] -> [delwrite~ dd 100]`, `[delread~ dd 10] -> [lop~ 500] -> [dac~]`: the delay line's buffer is a
/// host-placed block, its write and read indices and the filter's state are in the ctx.
const PDEL: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 delwrite~ dd 100;\n\
                    #X obj 20 80 delread~ dd 10;\n#X obj 20 110 lop~ 500;\n#X obj 20 140 dac~;\n\
                    #X connect 0 0 1 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 3 0 4 1;\n";

pub(super) fn ctx_module<'c>(
    c: &'c Context,
    text: &str,
    mode: CompatMode,
    max_sr: u32,
) -> Module<'c> {
    // The file parser: a table's `#X array` sits in its graph's subcanvas.
    let mut patch = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
    patch.compat = mode;
    build_ctx_module_from_graph_opts(c, "pdlang_graph", &patch, None, max_sr).expect("builds")
}

/// `text`'s ctx module in `mode`, through the -O2 mid-end for thumbv7em `-mcpu=cortex-m7` (the OWL build), as text.
pub(super) fn m7_o2(text: &str, mode: CompatMode) -> String {
    crate::init_all_targets();
    let c = Context::create();
    let m = ctx_module(&c, text, mode, DEFAULT_MAX_SR_ARM);
    let (cpu, features) = crate::arm_cpu_features(Some("cortex-m7")).expect("cortex-m7");
    let t = TargetMachine::normalize_triple(&TargetTriple::create(crate::ARM_TRIPLE));
    let tm = Target::from_triple(&t)
        .unwrap()
        .create_target_machine(
            &t,
            cpu,
            features,
            OptimizationLevel::Default,
            RelocMode::Static,
            CodeModel::Default,
        )
        .unwrap();
    m.set_triple(&t);
    m.set_data_layout(&tm.get_target_data().get_data_layout());
    crate::midend::run(&m, &tm, 2).expect("O2");
    m.print_to_string().to_string()
}

/// The `!alias.scope` list id (`!N`) of the scope named `<fname>.<what>`, read from the module text: the scope
/// node `!S = !{!"<fname>.<what>", !D}`, then the one-element list `!N = !{!S}`.
fn scope_list(ir: &str, fname: &str, what: &str) -> String {
    let def = |pred: &dyn Fn(&str) -> bool| -> String {
        ir.lines()
            .find(|l| l.starts_with('!') && pred(l))
            .and_then(|l| l.split(" = ").next())
            .unwrap_or_else(|| panic!("no metadata for {}.{}\n{}", fname, what, ir))
            .to_string()
    };
    let s = def(&|l| l.contains(&format!("!{{!\"{}.{}\", ", fname, what)));
    def(&|l| l.ends_with(&format!(" = !{{{}}}", s)))
}

/// The load and store lines of the sample loop's body block `i.body` of `fname` (the -O2 loop, unrolled or not).
fn loop_accesses(ir: &str, fname: &str) -> Vec<String> {
    let f = ir
        .split("\ndefine ")
        .find(|d| d.contains(&format!("@{}(", fname)))
        .unwrap_or_else(|| panic!("no {}\n{}", fname, ir));
    let body: Vec<&str> = f
        .lines()
        .skip_while(|l| !l.starts_with("i.body:"))
        .skip(1)
        .take_while(|l| !l.is_empty() && !l.ends_with(':') && !l.contains(":  "))
        .collect();
    assert!(!body.is_empty(), "{}: no i.body block\n{}", fname, f);
    body.into_iter()
        .filter(|l| l.contains(" = load ") || l.trim_start().starts_with("store "))
        .map(str::to_string)
        .collect()
}

/// Both entry points: `ctx` is `noalias`, the channel pointer arrays are not.
#[test]
fn process_ctx_param_is_noalias_in_every_mode() {
    let osc = "#N canvas 0 0 1 1 10;\n#X obj 0 0 osc~ 440;\n#X obj 0 0 dac~;\n#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";
    for mode in MODES {
        for (text, name) in [(PLOP, "pdlang_process_in"), (osc, "pdlang_process")] {
            let c = Context::create();
            let m = ctx_module(&c, text, mode, DEFAULT_MAX_SR);
            let ir = m.print_to_string().to_string();
            let def = ir
                .lines()
                .find(|l| l.starts_with(&format!("define void @{}(", name)))
                .unwrap_or_else(|| panic!("{:?} {}\n{}", mode, name, ir));
            assert!(def.contains("(ptr noalias %ctx, "), "{:?}: {}", mode, def);
            assert_eq!(def.matches("noalias").count(), 1, "{:?}: {}", mode, def);
        }
    }
}

/// `[adc~] -> [lop~ 500] -> [dac~]` on thumbv7em -O2: inside the sample loop every load and store is an audio
/// channel access (the input sample, the two output samples): the filter's state is loaded before the loop
/// and stored after it, in all three modes.
#[test]
fn lop_state_stays_out_of_the_sample_loop() {
    for mode in MODES {
        let ir = m7_o2(PLOP, mode);
        let audio = scope_list(&ir, "pdlang_process_in", "audio");
        let acc = loop_accesses(&ir, "pdlang_process_in");
        let tag = format!("!alias.scope {},", audio);
        assert!(
            acc.iter().all(|l| l.contains(&tag)),
            "{:?}: a non-audio access in the sample loop:\n{}",
            mode,
            acc.join("\n")
        );
        let (ld, st) = (
            acc.iter().filter(|l| l.contains(" = load ")).count(),
            acc.iter().filter(|l| !l.contains(" = load ")).count(),
        );
        // One input load and two output stores per sample, whatever the unroll factor.
        assert!(
            ld > 0 && st == 2 * ld,
            "{:?}: {} loads, {} stores\n{}",
            mode,
            ld,
            st,
            acc.join("\n")
        );
    }
}

/// The delay line beside the filter: inside the sample loop only the audio accesses and the delay buffer's
/// (block 1: the write and the read of the line) remain; the write and read indices and the filter's state
/// (block 0, the ctx) are kept in registers, in all three modes.
#[test]
fn block_resident_delay_keeps_only_its_buffer_access_in_the_loop() {
    for mode in MODES {
        let ir = m7_o2(PDEL, mode);
        let audio = format!(
            "!alias.scope {},",
            scope_list(&ir, "pdlang_process_in", "audio")
        );
        let buf = format!(
            "!alias.scope {},",
            scope_list(&ir, "pdlang_process_in", "block1")
        );
        let acc = loop_accesses(&ir, "pdlang_process_in");
        let other: Vec<&String> = acc
            .iter()
            .filter(|l| !l.contains(&audio) && !l.contains(&buf))
            .collect();
        assert!(
            other.is_empty(),
            "{:?}: state in the sample loop:\n{}",
            mode,
            acc.join("\n")
        );
        let bufs = acc.iter().filter(|l| l.contains(&buf)).count();
        let ins = acc
            .iter()
            .filter(|l| l.contains(&audio) && l.contains(" = load "))
            .count();
        // Per sample: the line's write and its read.
        assert!(ins > 0 && bufs == 2 * ins, "{:?}\n{}", mode, acc.join("\n"));
    }
}

/// The unoptimised module: an `adc~` load and a `dac~` store carry the same (audio) scope, so an in-place host's
/// `in[c] == out[k]` is never assumed apart; the ctx and block accesses carry their block's scope with the audio
/// scope in their `!noalias` list.
#[test]
fn inputs_and_outputs_share_the_audio_scope() {
    for mode in MODES {
        let c = Context::create();
        let ir = ctx_module(&c, PDEL, mode, DEFAULT_MAX_SR)
            .print_to_string()
            .to_string();
        let audio = scope_list(&ir, "pdlang_process_in", "audio");
        let with = |pat: &str| -> Vec<&str> { ir.lines().filter(|l| l.contains(pat)).collect() };
        let adc = with("%adc0.v = load ");
        assert_eq!(adc.len(), 1, "{:?}\n{}", mode, ir);
        assert!(
            adc[0].contains(&format!("!alias.scope {},", audio)),
            "{:?}: {}",
            mode,
            adc[0]
        );
        let dac: Vec<&str> = with("store float %dac_");
        assert!(!dac.is_empty(), "{:?}\n{}", mode, ir);
        for l in dac {
            assert!(
                l.contains(&format!("!alias.scope {},", audio)),
                "{:?}: {}",
                mode,
                l
            );
        }
        let b0 = scope_list(&ir, "pdlang_process_in", "block0");
        let st = with(&format!("!alias.scope {},", b0));
        assert!(!st.is_empty(), "{:?}: no ctx access tagged\n{}", mode, ir);
    }
}

/// The -O2 module on the host, run in place (`in[0] == out[0]`, `in[1] == out[1]`) with the channels swapped
/// through a filter each: equal to the run with separate buffers, sample for sample.
#[test]
fn optimised_in_place_run_matches_separate_buffers() {
    let t = "#N canvas 0 0 1 1 10;\n#X obj 0 0 adc~;\n#X obj 0 0 lop~ 3000;\n#X obj 0 0 lop~ 200;\n#X obj 0 0 dac~;\n\
             #X connect 0 1 1 0;\n#X connect 0 0 2 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 1;\n";
    Target::initialize_native(&InitializationConfig::default()).expect("native");
    crate::init_all_targets();
    let triple = TargetMachine::get_default_triple();
    let tm = Target::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::JITDefault,
        )
        .unwrap();
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let n = 37usize;
    let input = |ch: usize| -> Vec<f32> {
        (0..3 * n)
            .map(|i| ((i * (7 + ch * 5)) % 23) as f32 / 23.0 - 0.5)
            .collect()
    };
    let mut runs: Vec<Vec<f32>> = Vec::new();
    for in_place in [false, true] {
        let c = Context::create();
        let m = ctx_module(&c, t, CompatMode::Pdlang, DEFAULT_MAX_SR);
        m.set_triple(&triple);
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        crate::midend::run(&m, &tm, 2).expect("O2");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let pr = PlanarProcIn::get(&ee).unwrap();
        let mut st = vec![0u128; 64];
        unsafe { init.call(st.as_mut_ptr() as *mut u8, 48000.0) };
        let (mut l, mut r) = (input(0), input(1));
        let (mut ol, mut or) = (vec![0f32; 3 * n], vec![0f32; 3 * n]);
        for b in 0..3 {
            let s = b * n;
            let (lp, rp) = (l[s..].as_mut_ptr(), r[s..].as_mut_ptr());
            let ins = [lp as *const f32, rp as *const f32];
            let outs = if in_place {
                [lp, rp]
            } else {
                [ol[s..].as_mut_ptr(), or[s..].as_mut_ptr()]
            };
            // SAFETY: an initialised ctx of this module; every channel pointer holds `n` floats.
            unsafe { pr.call_chans(st.as_mut_ptr() as *mut u8, &ins, &outs, n as i32) };
        }
        runs.push(if in_place {
            [l, r].concat()
        } else {
            [ol, or].concat()
        });
    }
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
    assert_eq!(bits(&runs[1]), bits(&runs[0]));
    assert!(runs[0].iter().any(|x| *x != 0.0));
}

/// `[adc~] -> [tabwrite~ pst]` started by `[r pin] -> [t b]`, `[sig~ 3] -> [tabread~ pst] -> [dac~]`: the writer's
/// slot (phase, staged writes, points) is in the ctx beside the queue's sample clock.
const PTABW: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 adc~;\n#X obj 20 50 dac~;\n\
    #X obj 20 80 table pst 200;\n#X obj 20 110 r pin;\n#X obj 20 140 t b;\n#X obj 20 170 tabwrite~ pst;\n\
    #X obj 20 200 sig~ 3;\n#X obj 20 230 tabread~ pst;\n#X connect 0 0 5 0;\n#X connect 3 0 4 0;\n\
    #X connect 4 0 5 0;\n#X connect 6 0 7 0;\n#X connect 7 0 1 0;\n#X connect 7 0 1 1;\n";

/// The pd modes: a `tabwrite~`'s staged writes have their own scope (the sample's stores and the commit's loads),
/// so on thumbv7em -O2 the recording copy of the sample loop keeps no block-0 access: the clock and the writer's
/// phase stay in registers across a run; what remains is audio, the table read and the two staged stores. hvcc
/// mode's writer stages nothing and its module has no such scope.
#[test]
fn tabwrite_staged_writes_have_their_own_scope() {
    let f = "pdlang_process_in";
    for mode in MODES {
        let c = Context::create();
        let o0 = ctx_module(&c, PTABW, mode, DEFAULT_MAX_SR)
            .print_to_string()
            .to_string();
        let ir = m7_o2(PTABW, mode);
        if mode == CompatMode::Hvcc {
            for t in [&o0, &ir] {
                assert!(!t.contains(".staged\""), "hvcc: a staged scope\n{}", t);
            }
            continue;
        }
        let staged = format!("!alias.scope {},", scope_list(&o0, f, "staged"));
        let with = |pat: &str| -> Vec<&str> { o0.lines().filter(|l| l.contains(pat)).collect() };
        for pat in [
            "ptr %tabw0_sip,",
            "ptr %tabw0_svp,",
            "%tabw0_csi = load ",
            "%tabw0_csv = load ",
        ] {
            let ls = with(pat);
            assert!(!ls.is_empty(), "{:?}: no `{}`\n{}", mode, pat, o0);
            assert!(
                ls.iter().all(|l| l.contains(&staged)),
                "{:?}: `{}` not staged:\n{}",
                mode,
                pat,
                ls.join("\n")
            );
        }
        // The phase's own load and store stay in block 0.
        let b0 = format!("!alias.scope {},", scope_list(&o0, f, "block0"));
        let ph = with("%tabw0_ph0 = load ");
        assert!(
            !ph.is_empty() && ph.iter().all(|l| l.contains(&b0)),
            "{:?}: {:?}",
            mode,
            ph
        );

        let b0 = format!("!alias.scope {},", scope_list(&ir, f, "block0"));
        let staged = format!("!alias.scope {},", scope_list(&ir, f, "staged"));
        let acc = loop_accesses(&ir, f);
        assert!(
            acc.iter().all(|l| !l.contains(&b0)),
            "{:?}: a block-0 access in the recording loop:\n{}",
            mode,
            acc.join("\n")
        );
        let st = acc.iter().filter(|l| l.contains(&staged)).count();
        assert!(
            st > 0
                && acc
                    .iter()
                    .all(|l| !l.contains("%ctl_now") && !l.contains("%tabw0_ph")),
            "{:?}: {} staged accesses\n{}",
            mode,
            st,
            acc.join("\n")
        );
    }
}
