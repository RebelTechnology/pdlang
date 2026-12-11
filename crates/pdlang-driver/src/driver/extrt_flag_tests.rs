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

/// Held by each test that compares objects: p250_e_lrshiftbob's native object compiled while another test of this
/// file compiled in the same process was measured to differ (7,960 B against the 7,800 B of a compile alone).
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

/// On native and thumbv7em-none-eabihf: `-fextrt=external` imports the runtime (no group, no `pdlang_extrt_abi_<n>`
/// or `gensym`, `pdlang_ext_start_block` undefined); `-fextrt=embed` writes the no-flag object, which defines `gensym`
/// in its group `pdlang_extrt_<n>.gensym`; from a pdlang built without the runtime (the no-flag object imports it)
/// `-fextrt=embed` is the error naming `PDLANG_EXTRT_CLANG`, and no object is written.
#[test]
fn fextrt_external_imports_and_embed_defines_the_runtime() {
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let d = Dir::new("p250");
    for target in [None, Some("--target=thumbv7em-none-eabihf")] {
        let t: Vec<&str> = target.into_iter().collect();
        let with = |flag: Option<&str>, name: &str| {
            let mut a = t.clone();
            a.extend(flag);
            compile(P250, &d.p(name), &a)
        };
        let (rc, err, ext) = with(Some("-fextrt=external"), "x.o");
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", target);
        let (groups, syms) = elf(&ext);
        assert!(groups.is_empty(), "{:?}: {:?}", target, groups);
        assert!(imports(&syms, "pdlang_ext_start_block"), "{:?}", target);
        assert!(!defines(&syms, "gensym"), "{:?}", target);
        assert!(
            !syms
                .iter()
                .any(|(n, d)| *d && n.starts_with("pdlang_extrt_abi_")),
            "{:?}",
            target
        );

        let (rc, err, auto) = with(None, "a.o");
        assert_eq!((rc, err.as_str()), (0, ""), "{:?}", target);
        let (rc, err, embed) = with(Some("-fextrt=embed"), "e.o");
        let (groups, syms) = elf(&auto);
        if groups.is_empty() {
            eprintln!(
                "{:?}: pdlang was built without its externals runtime",
                target
            );
            assert!(
                auto == ext,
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
        assert!(
            embed == auto,
            "{:?}: -fextrt=embed is not the default",
            target
        );
        assert!(defines(&syms, "gensym"), "{:?}", target);
        assert!(
            syms.iter()
                .any(|(n, d)| *d && n.starts_with("pdlang_extrt_abi_")),
            "{:?}",
            target
        );
        assert!(
            groups
                .iter()
                .any(|g| g.starts_with("pdlang_extrt_") && g.ends_with(".gensym")),
            "{:?}: {:?}",
            target,
            &groups[..groups.len().min(8)]
        );
        // the last -fextrt= wins (same output name: the object names it)
        let mut a = t.clone();
        a.extend(["-fextrt=embed", "-fextrt=external"]);
        assert!(compile(P250, &d.p("x.o"), &a).2 == ext, "{:?}", target);
    }
}

/// A patch without externals: the same object under `-fextrt=embed`, `-fextrt=external` and no flag, on each target.
#[test]
fn fextrt_leaves_a_patch_without_externals() {
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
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
