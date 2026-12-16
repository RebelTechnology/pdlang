//! `-fextrt=`: the `-c` object of a patch with C externals (p250_e_lrshiftbob: lrshift~, bob~) imports the runtime
//! with `external` and defines it, in its COMDAT groups, with `embed` and with no flag; `embed` from a pdlang built
//! without the runtime is an error; a patch without externals gives the same object under each value.

use super::run_io;
use std::path::PathBuf;

const P250: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/patches/externals/p250_e_lrshiftbob.pd"
);

const HELLO: &str = "#N canvas 0 50 450 300 12;\n#X obj 30 30 osc~ 440;\n#X obj 30 80 dac~;\n\
                     #X connect 0 0 1 0;\n#X connect 0 0 1 1;\n";

/// A fresh directory under `SCRATCH_DIR` (else the system temp dir), removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::env::var_os("SCRATCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("pdlang_extrtflag_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn p(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `pdlang <pd> -c -o <out> <extra...>`: the exit status, standard error and the object (empty on a failure).
fn compile(pd: &str, out: &str, extra: &[&str]) -> (u8, String, Vec<u8>) {
    let mut a: Vec<String> = [pd, "-c", "-o", out]
        .iter()
        .map(|s| s.to_string())
        .collect();
    a.extend(extra.iter().map(|s| s.to_string()));
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let rc = run_io(&a, &mut o, &mut e);
    let obj = std::fs::read(out).unwrap_or_default();
    let _ = std::fs::remove_file(out);
    (rc, String::from_utf8_lossy(&e).to_string(), obj)
}

/// A little-endian ELF object's COMDAT group signatures and the names of its symbols, each with whether it is
/// defined (a section index other than `SHN_UNDEF`).
fn elf(o: &[u8]) -> (Vec<String>, Vec<(String, bool)>) {
    assert_eq!(&o[..4], b"\x7fELF");
    let wide = o[4] == 2;
    let u16_at = |i: usize| u16::from_le_bytes([o[i], o[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes(o[i..i + 4].try_into().unwrap()) as usize;
    let word = |i: usize| {
        if wide {
            u64::from_le_bytes(o[i..i + 8].try_into().unwrap()) as usize
        } else {
            u32_at(i)
        }
    };
    let (shoff, shnum) = if wide {
        (word(0x28), u16_at(0x3C))
    } else {
        (word(0x20), u16_at(0x30))
    };
    let shsize = if wide { 64 } else { 40 };
    // (type, file offset, size, link, info) of section i
    let sh = |i: usize| {
        let h = shoff + i * shsize;
        let (off, size, link) = if wide { (24, 32, 40) } else { (16, 20, 24) };
        (
            u32_at(h + 4),
            word(h + off),
            word(h + size),
            u32_at(h + link),
            u32_at(h + link + 4),
        )
    };
    let cstr = |at: usize| {
        let end = o[at..].iter().position(|&b| b == 0).unwrap();
        String::from_utf8_lossy(&o[at..at + end]).to_string()
    };
    let symsize = if wide { 24 } else { 16 };
    let sym = |tab: usize, k: usize| {
        let (_, off, _, strtab, _) = sh(tab);
        let s = off + k * symsize;
        let shndx = if wide { u16_at(s + 6) } else { u16_at(s + 14) };
        (cstr(sh(strtab).1 + u32_at(s)), shndx != 0)
    };
    let (mut groups, mut syms) = (Vec::new(), Vec::new());
    for i in 0..shnum {
        let (ty, _, size, link, info) = sh(i);
        if ty == 17 {
            groups.push(sym(link, info).0);
        } else if ty == 2 {
            syms.extend((1..size / symsize).map(|k| sym(i, k)));
        }
    }
    (groups, syms)
}

fn defines(syms: &[(String, bool)], name: &str) -> bool {
    syms.iter().any(|(n, d)| n == name && *d)
}

fn imports(syms: &[(String, bool)], name: &str) -> bool {
    syms.iter().any(|(n, d)| n == name && !*d)
}

/// Whether the object `o` imports the runtime: no COMDAT group, no `gensym` or `pdlang_extrt_abi_<n>` defined,
/// `pdlang_ext_start_block` undefined.
fn imports_runtime(o: &[u8]) -> bool {
    let (groups, syms) = elf(o);
    groups.is_empty()
        && imports(&syms, "pdlang_ext_start_block")
        && !defines(&syms, "gensym")
        && !syms
            .iter()
            .any(|(n, d)| *d && n.starts_with("pdlang_extrt_abi_"))
}

/// Whether the object `o` defines the runtime: `gensym` in its group `pdlang_extrt_<n>.gensym`, and
/// `pdlang_extrt_abi_<n>`.
fn defines_runtime(o: &[u8]) -> bool {
    let (groups, syms) = elf(o);
    defines(&syms, "gensym")
        && syms
            .iter()
            .any(|(n, d)| *d && n.starts_with("pdlang_extrt_abi_"))
        && groups
            .iter()
            .any(|g| g.starts_with("pdlang_extrt_") && g.ends_with(".gensym"))
}

/// On native and thumbv7em-none-eabihf: `-fextrt=external` imports the runtime (no group, no `pdlang_extrt_abi_<n>`
/// or `gensym`, `pdlang_ext_start_block` undefined); `-fextrt=embed` and no flag define `gensym` in its group
/// `pdlang_extrt_<n>.gensym`; from a pdlang built without the runtime (the no-flag object imports it) `-fextrt=embed`
/// is the error naming `PDLANG_EXTRT_CLANG`, and no object is written. The last `-fextrt=` wins, byte for byte, and
/// `-fextrt=embed` writes the no-flag object.
#[test]
fn fextrt_external_imports_and_embed_defines_the_runtime() {
    let d = Dir::new("p250");
    for target in [None, Some("--target=thumbv7em-none-eabihf")] {
        let t: Vec<&str> = target.into_iter().collect();
        let with = |flags: &[&str], name: &str| {
            let mut a = t.clone();
            a.extend(flags);
            compile(P250, &d.p(name), &a)
        };
        let exts: Vec<Vec<u8>> = [
            &["-fextrt=external"][..],
            &["-fextrt=embed", "-fextrt=external"][..],
        ]
        .into_iter()
        .map(|flags| {
            let (rc, err, ext) = with(flags, "x.o");
            assert_eq!((rc, err.as_str()), (0, ""), "{:?} {:?}", target, flags);
            assert!(imports_runtime(&ext), "{:?} {:?}", target, flags);
            ext
        })
        .collect();
        assert!(exts[0] == exts[1], "{:?}: the last -fextrt=", target);

        let (rc, err, auto) = with(&[], "a.o");
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", target);
        let (rc, err, embed) = with(&["-fextrt=embed"], "e.o");
        if imports_runtime(&auto) {
            eprintln!(
                "{:?}: pdlang was built without its externals runtime",
                target
            );
            assert!(
                auto == exts[0],
                "{:?}: no runtime, yet the objects differ",
                target
            );
            assert_eq!(rc, 1, "{:?}: {}", target, err);
            assert!(
                err.contains("error: -fextrt=embed: ")
                    && err.contains("PDLANG_EXTRT_CLANG")
                    && err.contains("use -fextrt=external"),
                "{:?}: {}",
                target,
                err
            );
            assert!(embed.is_empty() && !std::path::Path::new(&d.p("e.o")).exists());
            continue;
        }
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", target);
        assert!(defines_runtime(&auto), "{:?}: no flag", target);
        assert!(
            embed == auto,
            "{:?}: -fextrt=embed is not the default",
            target
        );
        let (_, _, last) = with(&["-fextrt=external", "-fextrt=embed"], "l.o");
        assert!(last == embed, "{:?}: the last -fextrt=", target);
    }
}

/// A patch without externals: the same object under `-fextrt=embed`, `-fextrt=external` and no flag, on each target.
#[test]
fn fextrt_leaves_a_patch_without_externals() {
    let d = Dir::new("hello");
    let pd = d.p("hello.pd");
    std::fs::write(&pd, HELLO).unwrap();
    for target in [
        None,
        Some("--target=wasm32"),
        Some("--target=thumbv7em-none-eabihf"),
    ] {
        let objs: Vec<Vec<u8>> = [None, Some("-fextrt=embed"), Some("-fextrt=external")]
            .into_iter()
            .map(|f| {
                let mut a: Vec<&str> = target.into_iter().collect();
                a.extend(f);
                let (rc, err, obj) = compile(&pd, &d.p("h.o"), &a);
                assert_eq!((rc, err.as_str()), (0, ""), "{:?} {:?}", target, f);
                obj
            })
            .collect();
        assert!(objs[0] == objs[1] && objs[1] == objs[2], "{:?}", target);
    }
}

/// A bad value is the usage error naming the flag, before anything is compiled.
#[test]
fn fextrt_bad_value_is_a_usage_error() {
    let d = Dir::new("bad");
    let (rc, err, obj) = compile(P250, &d.p("b.o"), &["-fextrt=auto"]);
    assert_ne!(rc, 0);
    assert!(
        err.contains("error: invalid value 'auto' in '-fextrt=auto'"),
        "{}",
        err
    );
    assert!(
        err.contains("the values are: embed and external"),
        "{}",
        err
    );
    assert!(obj.is_empty());
}

/// LLVM's `-min-jump-table-entries` at its default, as in a process that has emitted no wasm32 object.
fn llvm_default_jump_tables() {
    let args = [c"pdlang", c"-min-jump-table-entries=4"];
    let argv: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();
    // SAFETY: argv holds NUL-terminated strings that outlive the call, and LLVM keeps no pointer to them.
    unsafe {
        inkwell::llvm_sys::support::LLVMParseCommandLineOptions(
            argv.len() as i32,
            argv.as_ptr(),
            c"".as_ptr(),
        )
    };
}

/// p250's native and thumbv7em objects, with and without the runtime, are the bytes of a process that has emitted no
/// wasm32 object while other compiles of this process emit wasm32 objects, and after they did: the wasm32 backend
/// sets LLVM's process-wide `-min-jump-table-entries` to 2, which turned `pdlang_block_info`'s switch of two cases
/// into a jump table (`compile::codegen_scope`).
#[test]
fn p250s_objects_do_not_depend_on_wasm32_compiles_in_the_process() {
    const FLAGS: [&[&str]; 4] = [
        &[],
        &["-fextrt=external"],
        &["--target=thumbv7em-none-eabihf"],
        &["--target=thumbv7em-none-eabihf", "-fextrt=external"],
    ];
    let d = Dir::new("det");
    let all = |tag: &str| -> Vec<Vec<u8>> {
        FLAGS
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let (rc, err, obj) = compile(P250, &d.p(&format!("{}{}.o", tag, k)), f);
                assert_eq!((rc, err.as_str()), (0, ""), "{:?}", f);
                obj
            })
            .collect()
    };
    llvm_default_jump_tables();
    let alone = all("a");
    let wasm = |k: usize| {
        let (rc, err, obj) = compile(P250, &d.p(&format!("w{}.o", k)), &["--target=wasm32"]);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert!(!obj.is_empty());
    };
    let during: Vec<Vec<Vec<u8>>> = std::thread::scope(|s| {
        let w = s.spawn(|| (0..6).for_each(wasm));
        let objs = (0..3).map(|k| all(&format!("d{}_", k))).collect();
        w.join().unwrap();
        objs
    });
    let after = all("z");
    let runs = during
        .iter()
        .map(|o| ("while", o))
        .chain([("after", &after)]);
    for (when, objs) in runs {
        for (k, f) in FLAGS.iter().enumerate() {
            assert!(
                objs[k] == alone[k],
                "{} wasm32 compiles, {:?}: {} B, alone {} B",
                when,
                f,
                objs[k].len(),
                alone[k].len()
            );
        }
    }
}

/// p259g_two_boxes: two `choice` boxes, each a class that can allocate when a message arrives (`heap_msg` 16,384 B),
/// so each warns `ext-message-heap` once, at its box, with its share of `pdlang_heap_size()`, and the compile
/// succeeds; `-Wno-ext-message-heap` silences both, `-Werror=ext-message-heap` fails the compile with them as errors
/// and writes no object. p250_e_lrshiftbob's classes have no such rule: no warning.
#[test]
fn ext_message_heap_warns_at_each_box_and_obeys_wno_and_werror() {
    const P259G: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/patches/externals/p259g_two_boxes.pd"
    );
    let d = Dir::new("msgheap");
    let o = d.p("m.o");
    let text = |obj: usize| {
        format!(
            "warning: `choice` (object {}) allocates when a message arrives: pdlang_heap_size() counts 16400 bytes \
             for it (its constructor, the constant messages the patch sends it and its descriptor's cap); a message \
             past what the host's heap holds is dropped and undone [-Wext-message-heap]",
            obj
        )
    };
    for mode in ["-fcompat=libpd", "-fcompat=pdlang"] {
        let (rc, err, obj) = compile(P259G, &o, &[mode]);
        assert_eq!(rc, 0, "{}: {}", mode, err);
        assert!(!obj.is_empty(), "{}", mode);
        for (line, k) in [(9, 7), (10, 8)] {
            let at = format!("p259g_two_boxes.pd:{}:15: {}", line, text(k));
            assert_eq!(err.matches(&at).count(), 1, "{}: {}\n{}", mode, at, err);
        }
        assert_eq!(err.matches("[-Wext-message-heap]").count(), 2, "{}", err);
        assert!(err.contains("2 warnings generated."), "{}", err);
        let (rc, err, obj) = compile(P259G, &o, &[mode, "-Wno-ext-message-heap"]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
        assert!(!obj.is_empty(), "{}", mode);
        let (rc, err, obj) = compile(P259G, &o, &[mode, "-Werror=ext-message-heap"]);
        assert_eq!(rc, super::EXIT_ERROR, "{}: {}", mode, err);
        assert_eq!(
            err.matches("[-Werror,-Wext-message-heap]").count(),
            2,
            "{}: {}",
            mode,
            err
        );
        assert!(
            err.contains("error: `choice` (object 7) allocates"),
            "{}",
            err
        );
        assert!(obj.is_empty(), "{}", mode);
        let (rc, err, _) = compile(P250, &o, &[mode]);
        assert_eq!((rc, err.as_str()), (0, ""), "{}", mode);
    }
}
