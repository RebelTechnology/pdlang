//! `fmt_g4_fn` against glibc's `snprintf("%.4g", (double)v)`, byte for byte: the specials, the ties, every power-of-ten
//! boundary, two million spread bit patterns, all 2^32 patterns (`#[ignore]`), and the shipped IR / objects of the
//! function (integer only, no libcall, no undefined symbol on thumbv7em, wasm32 and x86-64).
use super::*;
use inkwell::context::Context;
use inkwell::execution_engine::JitFunction;
use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};
use inkwell::OptimizationLevel;
use std::os::raw::{c_char, c_int};
use std::time::Instant;

extern "C" {
    fn snprintf(buf: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
}

type FmtFn = unsafe extern "C" fn(*mut u8, f32) -> i32;

/// glibc's `%.4g` of `v`.
fn glibc(v: f32) -> String {
    let mut buf = [0u8; 40];
    let n = unsafe {
        snprintf(
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            c"%.4g".as_ptr(),
            v as f64,
        )
    };
    String::from_utf8(buf[..n as usize].to_vec()).unwrap()
}

/// The module under test: the formatter plus an external `fmt_g4_export` that calls it (an internal function with no
/// caller is dropped by the optimiser).
fn build<'c>(ctx: &'c Context) -> Module<'c> {
    let m = ctx.create_module("fmtg");
    let f = fmt_g4_fn(&m);
    let w = m.add_function("fmt_g4_export", f.get_type(), None);
    let b = ctx.create_builder();
    b.position_at_end(ctx.append_basic_block(w, "entry"));
    let r = b
        .build_call(
            f,
            &[
                w.get_nth_param(0).unwrap().into(),
                w.get_nth_param(1).unwrap().into(),
            ],
            "",
        )
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap();
    b.build_return(Some(&r)).unwrap();
    m
}

fn host_tm() -> TargetMachine {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let triple = TargetMachine::get_default_triple();
    Target::from_triple(&triple)
        .unwrap()
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            OptimizationLevel::Aggressive,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .unwrap()
}

/// Runs `body` with the JIT of the formatter, the mid-end having run at `level` for the host first.
fn with_jit<R>(level: u8, body: impl FnOnce(&JitFunction<'_, FmtFn>) -> R) -> R {
    let ctx = Context::create();
    let m = build(&ctx);
    m.verify().expect("verifies");
    if level > 0 {
        let tm = host_tm();
        m.set_triple(&tm.get_triple());
        m.set_data_layout(&tm.get_target_data().get_data_layout());
        crate::midend::run(&m, &tm, level).expect("mid-end");
        m.verify().expect("verifies after the mid-end");
    }
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit");
    let f = unsafe { ee.get_function::<FmtFn>("fmt_g4_export") }.unwrap();
    body(&f)
}

/// The formatter's text for `v`; the buffer is 12 bytes (a longer write would trample the guard bytes).
fn ours(f: &JitFunction<'_, FmtFn>, v: f32) -> String {
    let mut buf = [0xAAu8; 16];
    let n = unsafe { f.call(buf.as_mut_ptr(), v) };
    assert!((0..=10).contains(&n), "{:#x}: count {n}", v.to_bits());
    assert!(
        buf[12..].iter().all(|&b| b == 0xAA),
        "{:#x}: wrote past 12 bytes",
        v.to_bits()
    );
    String::from_utf8_lossy(&buf[..n as usize]).into_owned()
}

/// The patterns of `it` whose text differs from glibc's: the count and the first few.
fn mismatches(f: &JitFunction<'_, FmtFn>, it: impl Iterator<Item = u32>) -> (u64, Vec<String>) {
    let (mut n, mut first) = (0u64, Vec::new());
    for bits in it {
        let v = f32::from_bits(bits);
        let (a, b) = (ours(f, v), glibc(v));
        if a != b {
            n += 1;
            if first.len() < 12 {
                first.push(format!("{bits:#010x} ({v:e}): ours {a:?} glibc {b:?}"));
            }
        }
    }
    (n, first)
}

fn assert_none(what: &str, r: (u64, Vec<String>)) {
    assert_eq!(
        r.0,
        0,
        "{what}: {} mismatches, first:\n{}",
        r.0,
        r.1.join("\n")
    );
}

/// The literal answers of the task's list (each also equal to glibc's).
#[test]
fn fmt_g4_specials_and_literals() {
    let cases: &[(f32, &str)] = &[
        (0.0, "0"),
        (-0.0, "-0"),
        (f32::INFINITY, "inf"),
        (f32::NEG_INFINITY, "-inf"),
        (f32::from_bits(0x7fc0_0000), "nan"),
        (f32::from_bits(0xffc0_0000), "-nan"),
        (f32::from_bits(0x7f80_0001), "nan"),
        (12345.0, "1.234e+04"),
        (12355.0, "1.236e+04"),
        (100.0, "100"),
        (0.5, "0.5"),
        (10000.0, "1e+04"),
        (1.5e-5, "1.5e-05"),
        (f32::from_bits(1), "1.401e-45"),
        (9999.5, "1e+04"),
        // 0.00099995 itself is below the f32 nearest to it; the next f32 up is above the tie.
        (f32::from_bits(0.00099995f32.to_bits() + 1), "0.001"),
        (1.0625, "1.062"),
        (1.0, "1"),
        (-1.234e38, "-1.234e+38"),
        (f32::MAX, "3.403e+38"),
        (f32::MIN_POSITIVE, "1.175e-38"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (1234.5, "1234"),
        (1235.5, "1236"),
        (999.95, "1000"),
    ];
    for level in [0u8, 2] {
        with_jit(level, |f| {
            for &(v, want) in cases {
                assert_eq!(ours(f, v), want, "level {level}: {:#x}", v.to_bits());
                assert_eq!(glibc(v), want, "glibc, {:#x}", v.to_bits());
            }
        });
    }
}

/// `bits` and its `r` neighbours on each side.
fn around(bits: u32, r: u32, out: &mut Vec<u32>) {
    for d in 0..=r {
        out.push(bits.wrapping_add(d));
        out.push(bits.wrapping_sub(d));
    }
}

/// Ties to even, the power-of-ten boundaries and their carries, the subnormal edge.
#[test]
fn fmt_g4_ties_boundaries_and_carries() {
    let mut pats: Vec<u32> = Vec::new();
    // Every 5-digit integer ending in 5 (an exact tie), and every multiple of 1/64 up to 1024 (short binary
    // decimals, many of them ties).
    for n in (10_005u32..100_000).step_by(10) {
        pats.push((n as f32).to_bits());
    }
    for j in 0u32..65_536 {
        pats.push((j as f32 / 64.0).to_bits());
    }
    // Decimal ties (n + 0.5) * 10^e rounded to f32, with neighbours, both signs.
    for e in -8i32..=8 {
        for n in 1000u32..10_000 {
            let v = (n as f64 + 0.5) * 10f64.powi(e);
            around((v as f32).to_bits(), 1, &mut pats);
        }
    }
    // 10^k, 9.9995 * 10^k (the carry) and 9.995 * 10^k, with neighbours.
    for k in -46i32..=38 {
        for m in [1.0f64, 9.9995, 9.995, 9.5, 0.99995] {
            let v = m * 10f64.powi(k);
            if (1e-46..3.5e38).contains(&v) {
                around((v as f32).to_bits(), 4, &mut pats);
            }
        }
    }
    // The subnormal edge and the extremes.
    for b in [
        0u32,
        1,
        2,
        0x7f_ffff,
        0x80_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0x7f80_0001,
        0x7fff_ffff,
    ] {
        around(b, 40, &mut pats);
    }
    let pats: Vec<u32> = pats
        .into_iter()
        .flat_map(|b| [b & 0x7fff_ffff, b | 0x8000_0000])
        .collect();
    with_jit(2, |f| {
        assert_none("ties and boundaries", mismatches(f, pats.into_iter()))
    });
}

/// A fixed-seed xorshift32.
fn xorshift(s: &mut u32) -> u32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s
}

/// 8000 random mantissas under every one of the 256 exponent fields (2,048,000 patterns), random signs.
#[test]
fn fmt_g4_two_million_spread_patterns() {
    let mut s = 0x2545_f491u32;
    let mut pats = Vec::with_capacity(256 * 8000);
    for e in 0u32..256 {
        for _ in 0..8000 {
            let r = xorshift(&mut s);
            pats.push((r & 0x8000_0000) | (e << 23) | (r & 0x7f_ffff));
        }
    }
    assert!(pats.len() >= 2_000_000);
    with_jit(2, |f| {
        assert_none("spread patterns", mismatches(f, pats.into_iter()))
    });
}

/// All 2^32 bit patterns (NaNs included) against glibc, over 4 threads. Prints the mismatch count and the wall time.
#[test]
#[ignore]
fn fmt_g4_exhaustive() {
    let t0 = Instant::now();
    const THREADS: u64 = 4;
    let total: u64 = 1 << 32;
    let hs: Vec<_> = (0..THREADS)
        .map(|t| {
            std::thread::spawn(move || {
                let (lo, hi) = (t * total / THREADS, (t + 1) * total / THREADS);
                with_jit(2, |f| mismatches(f, (lo..hi).map(|b| b as u32)))
            })
        })
        .collect();
    let (mut n, mut first) = (0u64, Vec::new());
    for h in hs {
        let (c, v) = h.join().unwrap();
        n += c;
        first.extend(v);
    }
    println!(
        "fmt_g4_exhaustive: patterns=4294967296 mismatches={n} wall={:.1}s",
        t0.elapsed().as_secs_f64()
    );
    assert_eq!(n, 0, "first:\n{}", first.join("\n"));
}

/// Native ns per call over 10^7 random patterns (the host's -O2 JIT), glibc's for reference. Prints, asserts nothing.
#[test]
#[ignore]
fn fmt_g4_speed() {
    let mut s = 0x1357_9bdfu32;
    let pats: Vec<f32> = (0..10_000_000)
        .map(|_| f32::from_bits(xorshift(&mut s)))
        .collect();
    with_jit(2, |f| {
        let mut buf = [0u8; 16];
        let t0 = Instant::now();
        let mut sum = 0i64;
        for &v in &pats {
            sum += unsafe { f.call(buf.as_mut_ptr(), v) } as i64;
        }
        let ours_ns = t0.elapsed().as_nanos() as f64 / pats.len() as f64;
        let mut gb = [0u8; 40];
        let t1 = Instant::now();
        for &v in &pats {
            sum += unsafe {
                snprintf(
                    gb.as_mut_ptr() as *mut c_char,
                    40,
                    c"%.4g".as_ptr(),
                    v as f64,
                )
            } as i64;
        }
        let glibc_ns = t1.elapsed().as_nanos() as f64 / pats.len() as f64;
        println!("fmt_g4_speed: ours {ours_ns:.1} ns/call, glibc snprintf {glibc_ns:.1} ns/call (checksum {sum})");
    });
}

/// The first of `names` that runs, else the bare name.
fn tool(names: &[&str]) -> String {
    for n in names {
        if std::process::Command::new(n)
            .arg("--version")
            .output()
            .is_ok()
        {
            return n.to_string();
        }
    }
    names.last().unwrap().to_string()
}

fn run_tool(exe: &str, args: &[&str]) -> String {
    let o = std::process::Command::new(exe)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{exe}: {e}"));
    assert!(
        o.status.success(),
        "{exe} {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// The -O2 function has no `double`, calls only its own internal helpers (no intrinsic, no libcall), and as an object for
/// thumbv7em (cortex-m4), wasm32 and x86-64 has no undefined symbol (`llvm-nm -u`). Prints the sizes.
#[test]
fn fmt_g4_ir_is_integer_only_and_objects_are_freestanding() {
    crate::init_all_targets();
    let nm = tool(&["/opt/llvm/bin/llvm-nm", "llvm-nm"]);
    let size = tool(&["/opt/llvm/bin/llvm-size", "llvm-size"]);
    let objdump = tool(&["/opt/llvm/bin/llvm-objdump", "llvm-objdump"]);
    let host = TargetMachine::get_default_triple()
        .as_str()
        .to_str()
        .unwrap()
        .to_string();
    let targets: [(&str, &str, &str, &str); 3] = [
        (
            crate::ARM_TRIPLE,
            crate::ARM_CPU,
            crate::ARM_FEATURES,
            "thumbv7em",
        ),
        ("wasm32-unknown-unknown", "generic", "", "wasm32"),
        (&host, "x86-64", "", "x86_64"),
    ];
    let dir = std::env::temp_dir().join(format!("fmt_g4_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (triple, cpu, feat, tag) in targets {
        let ctx = Context::create();
        let m = build(&ctx);
        let obj = dir.join(format!("{tag}.o"));
        crate::emit_object_for_triple_opt(&m, &obj, triple, cpu, feat, 2).expect("emits");
        // The emit ran the mid-end in place: `m` holds the -O2 IR.
        let ir = m.print_to_string().to_string();
        assert!(!ir.contains("double"), "{tag}: a double in the IR:\n{ir}");
        assert!(
            !ir.contains("fpext") && !ir.contains("fptrunc"),
            "{tag}: float conversion"
        );
        let mut callees: Vec<String> = ir
            .lines()
            .filter(|l| l.contains(" call ") || l.contains("= call"))
            .map(|l| {
                let at = l.find('@').expect("callee");
                l[at..].split('(').next().unwrap().to_string()
            })
            .collect();
        callees.sort();
        callees.dedup();
        for c in &callees {
            // Its own helpers, or an integer intrinsic that lowers to a few inline instructions on all three targets
            // (abs: compare + select; fshl: shift + or; min / max: compare + select).
            // lifetime.start / end: markers that emit no code.
            const INLINE: [&str; 9] = [
                "@llvm.usub.with.overflow.i32",
                "@llvm.lifetime.start.p0",
                "@llvm.lifetime.end.p0",
                "@llvm.abs.i32",
                "@llvm.fshl.i32",
                "@llvm.umin.i32",
                "@llvm.umax.i32",
                "@llvm.smin.i32",
                "@llvm.smax.i32",
            ];
            assert!(
                c.starts_with("@pdlang_fmt_g4") || INLINE.contains(&c.as_str()),
                "{tag}: a call to {c} (not one of the formatter's own helpers)"
            );
        }
        // `__stack_pointer` is the wasm linker's own global for the shadow stack (the limb arrays live there); it is
        // not a function the host has to supply.
        let undef = run_tool(&nm, &["-u", obj.to_str().unwrap()]);
        let missing: Vec<&str> = undef
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_end().ends_with(" __stack_pointer"))
            .collect();
        assert!(missing.is_empty(), "{tag}: undefined symbols:\n{undef}");
        let sizes = run_tool(&size, &["-A", obj.to_str().unwrap()]);
        println!(
            "fmt_g4 {tag}: calls left in the IR: {callees:?}; undefined symbols: {:?}\n{sizes}",
            undef.trim()
        );
        if tag == "thumbv7em" {
            let dis = run_tool(
                &objdump,
                &["-d", "--no-show-raw-insn", obj.to_str().unwrap()],
            );
            // Instructions per function (the lines `<addr>: <insn>` between the `<name>:` labels).
            let mut per_fn: Vec<(String, usize)> = Vec::new();
            for l in dis.lines() {
                if let Some(name) = l.trim_end().strip_suffix(">:") {
                    per_fn.push((name.rsplit('<').next().unwrap().to_string(), 0));
                } else if l.split_once(':').is_some_and(|(a, b)| {
                    let a = a.trim();
                    !a.is_empty()
                        && a.chars().all(|c| c.is_ascii_hexdigit())
                        && !b.trim().is_empty()
                }) {
                    per_fn.last_mut().expect("a label first").1 += 1;
                }
            }
            let insns: usize = per_fn.iter().map(|f| f.1).sum();
            println!(
                "fmt_g4 thumbv7em: {insns} instructions in the object, per function: {per_fn:?}"
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}
