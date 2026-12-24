//! `-print-pipeline-passes` and `-Xclang -disable-llvm-passes` (docs/CLI.md): the pipeline text of each
//! level, the flags' parse and errors, and the contract they make together: the printed pipeline run on the
//! written module, by the code generator pdlang uses, gives `-S`'s assembly byte for byte, on suite rows of
//! every mode and every target. `tests/tools/irpipe.sh` makes the same check with LLVM's `opt` and `llc`.

use super::opts::{parse, Parsed};
use super::*;
use inkwell::memory_buffer::MemoryBuffer;
use inkwell::passes::PassBuilderOptions;

const HOST: &str = "x86_64-pc-linux-gnu";

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Run the driver on `a`: (status, stdout, stderr).
fn drive(a: &[&str]) -> (u8, String, String) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&argv(a), &mut o, &mut e);
    (
        rc,
        String::from_utf8_lossy(&o).to_string(),
        String::from_utf8_lossy(&e).to_string(),
    )
}

/// A compliance-suite patch, `tests/patches/<rel>`.
fn suite(rel: &str) -> String {
    format!(
        "{}/tests/patches/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        rel
    )
}

#[test]
fn print_pipeline_passes_prints_each_levels_pipeline() {
    use pdlang_codegen::midend::pipeline;
    for (flag, level) in [("-O1", 1), ("-O2", 2), ("-O3", 3), ("-Os", b's')] {
        let want = format!("{}\n", pipeline(level).expect("a pipeline"));
        for extra in [
            &[][..],
            &["--target=wasm32"][..],
            &["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m7"][..],
        ] {
            let mut a = vec![flag, "-print-pipeline-passes"];
            a.extend_from_slice(extra);
            assert_eq!(drive(&a), (0, want.clone(), String::new()), "{:?}", a);
        }
        // clang's spelling, through LLVM's option parser.
        assert_eq!(
            drive(&[flag, "-mllvm", "-print-pipeline-passes"]),
            (0, want, String::new())
        );
    }
    // No `-O`: the default level, -O2.
    assert_eq!(
        drive(&["-print-pipeline-passes"]).1,
        format!("{}\n", pipeline(2).unwrap())
    );
    // -O0 runs no pipeline: an empty line.
    assert_eq!(
        drive(&["-O0", "-print-pipeline-passes"]),
        (0, "\n".to_string(), String::new())
    );
}

#[test]
fn print_pipeline_passes_compiles_nothing() {
    let _cwd = super::tests::CWD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("pdlang_irpipe_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("x.o");
    // A patch that would not even load is not read, and no output is written.
    let missing = dir.join("missing.pd");
    let (rc, so, se) = drive(&[
        "-print-pipeline-passes",
        missing.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!((rc, se.as_str()), (0, ""), "{}", so);
    assert!(!out.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn print_pipeline_passes_still_checks_the_target() {
    let (rc, so, se) = drive(&["-print-pipeline-passes", "-mcpu=cortex-m4"]);
    assert_eq!((rc, so.as_str()), (EXIT_ERROR, ""));
    assert!(se.contains("error:"), "{}", se);
    let (rc, _, se) = drive(&["-print-pipeline-passes", "--target=riscv32"]);
    assert_eq!(rc, EXIT_ERROR);
    assert!(se.contains("unknown target triple 'riscv32'"), "{}", se);
}

#[test]
fn the_passed_flags_take_only_the_values_pdlang_implements() {
    let p = |a: &[&str]| parse(&argv(a), HOST);
    assert_eq!(
        p(&["-O3", "-mllvm", "-print-pipeline-passes"]),
        Ok(Parsed::PrintPipeline(3))
    );
    for v in ["-disable-llvm-passes", "-disable-llvm-optzns"] {
        match p(&["-S", "-emit-llvm", "-Xclang", v, "x.pd"]) {
            Ok(Parsed::Compile(o)) => assert!(o.disable_llvm_passes),
            other => panic!("{:?}", other),
        }
    }
    match p(&["-S", "-emit-llvm", "x.pd"]) {
        Ok(Parsed::Compile(o)) => assert!(!o.disable_llvm_passes),
        other => panic!("{:?}", other),
    }
    // Any other `-mllvm` value is LLVM's, checked against it when the compile runs (`mllvm_tests`).
    match p(&["-mllvm", "-unroll-count=2", "x.pd", "-mllvm", "-no-such"]) {
        Ok(Parsed::Compile(o)) => assert_eq!(o.llvm_args, ["-unroll-count=2", "-no-such"]),
        other => panic!("{:?}", other),
    }
    let e = p(&["-Xclang", "-ast-dump", "x.pd"]).unwrap_err();
    assert_eq!(e.message, "unknown argument: '-Xclang -ast-dump'");
    assert_eq!(
        e.notes,
        vec!["pdlang's '-Xclang' takes -disable-llvm-passes and -disable-llvm-optzns"]
    );
    let e = p(&["x.pd", "-mllvm"]).unwrap_err();
    assert_eq!(
        e.message,
        "argument to '-mllvm' is missing (expected 1 value)"
    );
    // Only an `-emit-llvm` output can be written unoptimised.
    let e = p(&["-S", "-Xclang", "-disable-llvm-passes", "x.pd"]).unwrap_err();
    assert_eq!(
        e.message,
        "'-Xclang -disable-llvm-passes' needs '-emit-llvm'"
    );
}

/// The local `%` names in `s` (`%"quoted"` or `%[-a-zA-Z$._0-9]+`), each as (start, end) byte offsets.
fn local_names(s: &str) -> Vec<(usize, usize)> {
    let b = s.as_bytes();
    let plain = |c: u8| c.is_ascii_alphanumeric() || b"-$._".contains(&c);
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if j < b.len() && b[j] == b'"' {
            j += 1;
            while j < b.len() && b[j] != b'"' {
                j += 1;
            }
            j = (j + 1).min(b.len());
        } else {
            while j < b.len() && plain(b[j]) {
                j += 1;
            }
        }
        if j > i + 1 {
            out.push((i, j));
        }
        i = j;
    }
    out
}

/// `ir` below its `; ModuleID = ...` line (a parsed module's ID is the buffer's name), with each
/// function's local value names renamed `%v1`, `%v2`, ... in order of first appearance in its body
/// (a block label `name:` is the local `%name`), as `tests/tools/irdiff_mode.sh`'s `ll_names` does: a
/// function's arguments and the module's named types keep their names. LLVM names a pass's new
/// values from a counter of the module's past names (`%out.l23` in one run, `%out.l7` after a
/// parse), so two texts equal under this renaming are the same IR.
fn renumbered(ir: &str) -> String {
    use std::collections::{HashMap, HashSet};
    let (mut types, mut keep) = (HashSet::new(), HashSet::new());
    let mut map: HashMap<String, String> = HashMap::new();
    let mut in_body = false;
    let mut out = String::new();
    let ren = |tok: &str,
               map: &mut HashMap<String, String>,
               types: &HashSet<String>,
               keep: &HashSet<String>| {
        if types.contains(tok) || keep.contains(tok) {
            return tok.to_string();
        }
        let n = map.len() + 1;
        map.entry(tok.to_string())
            .or_insert_with(|| format!("%v{}", n))
            .clone()
    };
    for line in ir.lines().skip(1) {
        if !in_body {
            if line.starts_with('%') && line.contains(" = type ") {
                let (s, e) = local_names(line)[0];
                types.insert(line[s..e].to_string());
            } else if line.starts_with("define ") {
                in_body = true;
                map.clear();
                keep = local_names(line)
                    .iter()
                    .map(|&(s, e)| line[s..e].to_string())
                    .collect();
            }
            out.push_str(line);
        } else if line.starts_with('}') {
            in_body = false;
            out.push_str(line);
        } else {
            let mut rest = line;
            if let Some(colon) = line.find(':') {
                let label = &line[..colon];
                if !label.is_empty() && local_names(&format!("%{}", label)) == [(0, colon + 1)] {
                    let r = ren(&format!("%{}", label), &mut map, &types, &keep);
                    out.push_str(&r[1..]);
                    out.push(':');
                    // The `; preds = ...` comment is padded to a column the label's length sets.
                    rest = line[colon + 1..].trim_start();
                    if !rest.is_empty() {
                        out.push(' ');
                    }
                }
            }
            let mut at = 0;
            for (s, e) in local_names(rest) {
                out.push_str(&rest[at..s]);
                out.push_str(&ren(&rest[s..e], &mut map, &types, &keep));
                at = e;
            }
            out.push_str(&rest[at..]);
        }
        out.push('\n');
    }
    out
}

/// What [`reproduce`] makes, each beside the driver's own output.
struct Reproduced {
    /// The module after the printed pipeline, printed, and `-S -emit-llvm`'s text.
    ir: (String, String),
    /// That module assembled, and `-S`'s assembly.
    asm: (String, String),
}

/// The module `-Xclang -disable-llvm-passes` writes for `flags` on `patch`, parsed back, the
/// `-print-pipeline-passes` text run on it with the TargetMachine `-S` uses, then printed and
/// assembled by that TargetMachine, beside `-S -emit-llvm`'s text and `-S`'s assembly.
fn reproduce(patch: &str, flags: &[&str]) -> Reproduced {
    let path = suite(patch);
    let with = |extra: &[&str]| {
        let mut a: Vec<&str> = flags.to_vec();
        a.extend_from_slice(extra);
        a.extend_from_slice(&[path.as_str(), "-o", "-"]);
        let (rc, so, se) = drive(&a);
        assert_eq!(rc, 0, "{:?}: {}", a, se);
        so
    };
    let pre = with(&["-S", "-emit-llvm", "-Xclang", "-disable-llvm-passes"]);
    let asm = with(&["-S"]);
    let ll = with(&["-S", "-emit-llvm"]);
    let mut pa: Vec<&str> = flags.to_vec();
    pa.push("-print-pipeline-passes");
    let (rc, passes, _) = drive(&pa);
    assert_eq!(rc, 0);
    let o = match parse(&argv(&[flags, &["x.pd"]].concat()), HOST) {
        Ok(Parsed::Compile(o)) => o,
        other => panic!("{:?}", other),
    };
    let cx = Context::create();
    let buf = MemoryBuffer::create_from_memory_range_copy(pre.as_bytes(), "pre.ll");
    let m = cx
        .create_module_from_ir(buf)
        .expect("the written module parses");
    let tm = target_machine(&m, o.target, o.cpu.as_deref()).expect("a target machine");
    m.run_passes(passes.trim_end(), &tm, PassBuilderOptions::create())
        .expect("the printed pipeline runs");
    let ir = m.print_to_string().to_string();
    let got = tm
        .write_to_memory_buffer(&m, FileType::Assembly)
        .expect("assembly");
    Reproduced {
        ir: (ir, ll),
        asm: (String::from_utf8_lossy(got.as_slice()).to_string(), asm),
    }
}

/// One case of [`the_printed_pipeline_on_the_written_module_reproduces_the_ir_and_assembly`].
fn check(patch: &str, flags: &[&str]) {
    let r = reproduce(patch, flags);
    assert!(
        renumbered(&r.ir.0) == renumbered(&r.ir.1),
        "{} {:?}: the printed pipeline on the written module differs from -S -emit-llvm",
        patch,
        flags
    );
    assert!(
        r.asm.0 == r.asm.1,
        "{} {:?}: the printed pipeline on the written module differs from -S",
        patch,
        flags
    );
}

/// `-S -emit-llvm` is the pipeline's output, before code generation, and `-S` is that module
/// assembled.
#[test]
fn the_printed_pipeline_on_the_written_module_reproduces_the_ir_and_assembly() {
    let arm = "--target=thumbv7em-none-eabihf";
    let osc = "hvsignal/hvsignal-test-osc.pd";
    let queue = "lssend/lssd_c_queue.pd";
    let region = "blockunit/p280a_pass256.pd";
    // One hvcc row, a pd-mode queue row and a block~ region row, each mode, native.
    check(osc, &["-fcompat=hvcc"]);
    check("hvsignal/hvsignal-test-lop.pd", &["-fcompat=hvcc"]);
    check(queue, &[]);
    check(queue, &["-fcompat=libpd"]);
    check(region, &[]);
    check(region, &["-fcompat=libpd"]);
    // Every level.
    for l in ["-O1", "-O3", "-Os"] {
        check(queue, &[l]);
        check(region, &[l]);
    }
    check(queue, &["-march=haswell"]);
    // thumbv7em, with each sample-loop unroll limit (2 and 8 run trial pipelines before the
    // written module), -Os and the M7; wasm32.
    check(osc, &["-fcompat=hvcc", arm]);
    check(queue, &[arm]);
    check(region, &[arm]);
    for u in [
        "-fsample-unroll=1",
        "-fsample-unroll=2",
        "-fsample-unroll=8",
    ] {
        check(osc, &["-fcompat=hvcc", arm, u]);
    }
    check(queue, &[arm, "-Os"]);
    check(osc, &["-fcompat=hvcc", arm, "-mcpu=cortex-m7"]);
    check(queue, &["--target=wasm32"]);
    check(osc, &["-fcompat=hvcc", "--target=wasm32"]);
}

#[test]
fn the_written_module_is_the_pipelines_input() {
    let queue = suite("lssend/lssd_c_queue.pd");
    let ir = |a: &[&str]| {
        let mut v = a.to_vec();
        v.extend_from_slice(&["-S", "-emit-llvm", "-Xclang", "-disable-llvm-passes"]);
        v.extend_from_slice(&[queue.as_str(), "-o", "-"]);
        let (rc, so, se) = drive(&v);
        assert_eq!(rc, 0, "{}", se);
        so
    };
    // Nothing optimised: the lowering's allocas are still there. libpd mode's tick runs are split
    // (`<block>.part`) at the levels with a pipeline but `-Os`, which marks the functions `optsize`.
    let o2 = ir(&["-O2", "-fcompat=libpd"]);
    assert!(o2.contains(" = alloca "), "{}", o2);
    assert!(o2.contains(".part"), "split_tick_runs ran: {}", o2);
    assert!(!o2.contains("optsize"));
    assert!(!ir(&["-O0", "-fcompat=libpd"]).contains(".part"));
    let os = ir(&["-Os", "-fcompat=libpd"]);
    assert!(!os.contains(".part") && os.contains("optsize"), "{}", os);
    // On thumbv7em the unroll limit's loop metadata is in the module.
    let arm = |u: &str| ir(&["--target=thumbv7em-none-eabihf", u]);
    assert!(arm("-fsample-unroll=1").contains("llvm.loop.unroll.runtime.disable"));
    assert!(!arm("-fsample-unroll=4").contains("llvm.loop.unroll"));
    // A device target's functions are nounwind at every level, the host's are not marked.
    assert!(ir(&["-O0", "--target=wasm32"]).contains("nounwind"));
    // `-c -emit-llvm` writes it as bitcode.
    let _cwd = super::tests::CWD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("pdlang_irpipe_bc_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bc = dir.join("x.bc");
    let (rc, _, se) = drive(&[
        "-c",
        "-emit-llvm",
        "-Xclang",
        "-disable-llvm-passes",
        "-fcompat=libpd",
        &queue,
        "-o",
        bc.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0, "{}", se);
    let cx = Context::create();
    let m = Module::parse_bitcode_from_path(&bc, &cx).expect("bitcode");
    assert!(m.print_to_string().to_string().contains(".part"));
    std::fs::remove_dir_all(&dir).unwrap();
}
