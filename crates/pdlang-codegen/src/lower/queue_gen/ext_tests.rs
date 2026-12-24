//! The outlet hook's fall-through (`ext_out_fn`, docs/DESIGN-compat.md `ext-outlet-shape`): a message from an outlet
//! with an arm that matches none of its arms calls the runtime's post, `pdlang_ext_shape_drop(block, inst, outlet)`,
//! which posts once per instance (externals/test_extrt_shape.c); a message from an outlet with no arm (nothing
//! connected to it) goes nowhere, with no post, as in Pd. Both pd modes, on the IR of the ctx module.

use inkwell::context::Context;
use pdlang_control::control::ExtClass;
use pdlang_front::pdparse::{self, CompatMode};
use std::sync::Once;

/// `pfxsplit`: a control class of two float outlets (`crates/pdlang-control/testdata/extpath/fixtures/`).
const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/pdlang-control/testdata/extpath/fixtures"
);

/// A `metro` sending a float into `pfxsplit` (box 3), its outlets `outs` each into a `print` of their own.
fn patch(outs: &[usize]) -> String {
    let mut s = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X obj 0 30 metro 25;\n#X obj 0 60 f 3;\n\
#X obj 0 90 pfxsplit;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
        .to_string();
    for (k, o) in outs.iter().enumerate() {
        s.push_str(&format!(
            "#X obj 0 {} print o{};\n#X connect 3 {} {} 0;\n",
            120 + 30 * k,
            o,
            o,
            4 + k
        ));
    }
    s
}

/// The ctx module's IR of `text` in `mode`.
fn ir(text: &str, mode: CompatMode) -> String {
    ExtClass::load_ext_path(&[FIXTURES.to_string()], &["pfxsplit"]).expect("the fixture loads");
    let ctx = Context::create();
    let mut p = pdparse::parse_patch(text).expect("parses");
    p.compat = mode;
    let m = crate::lower::build_ctx_module_from_graph_opts(
        &ctx,
        "t",
        &p,
        None,
        crate::lower::DEFAULT_MAX_SR,
    )
    .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
    let s = m.print_to_string().to_string();
    // the module borrows the context: dropped first
    drop(m);
    s
}

/// The body of the function `name` in `ir`.
fn body<'a>(ir: &'a str, name: &str) -> &'a str {
    let at = ir
        .find(&format!("define internal void @{}(", name))
        .unwrap_or_else(|| panic!("no {}\n{}", name, ir));
    let end = ir[at..].find("\n}\n").expect("the function's end");
    &ir[at..at + end]
}

/// The outlet numbers the hook's fall-through compares with before it posts.
fn drop_outlets(f: &str) -> Vec<String> {
    f.lines()
        .filter(|l| l.contains("%xo.d") && l.contains("icmp eq i32"))
        .map(|l| l.rsplit(", ").next().unwrap_or("").trim().to_string())
        .collect()
}

/// A connected outlet's message of a count no arm has reaches the runtime's post, called once in the hook, past every
/// arm, for that outlet alone: the unconnected outlet 0 has no arm and no post.
#[test]
fn a_message_no_arm_of_its_outlet_takes_calls_the_runtimes_post() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[1]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert_eq!(
            f.matches("call void @pdlang_ext_shape_drop(").count(),
            1,
            "{:?}\n{}",
            mode,
            f
        );
        assert_eq!(drop_outlets(f), vec!["1"], "{:?}\n{}", mode, f);
        // the post comes after the arm, on the fall-through of its match
        let arm = f.find("\narm:").expect("an arm");
        let post = f.find("\ndrop:").expect("the drop block");
        assert!(arm < post, "{:?}\n{}", mode, f);
        assert!(
            ir.contains("declare void @pdlang_ext_shape_drop(ptr, i32, i32)"),
            "{:?}",
            mode
        );
    }
}

/// Both outlets connected: the fall-through posts for a message from either; one call of the post still.
#[test]
fn every_outlet_with_an_arm_reaches_the_post() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[0, 1]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert_eq!(drop_outlets(f), vec!["0", "1"], "{:?}\n{}", mode, f);
        assert_eq!(
            f.matches("call void @pdlang_ext_shape_drop(").count(),
            1,
            "{:?}",
            mode
        );
    }
}

/// No outlet connected: the hook has no arm, so every message goes nowhere with no post, and the module does not
/// import the post.
#[test]
fn a_hook_with_no_arm_never_posts() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[]), mode);
        let f = body(&ir, "pdlang_q_xo0");
        assert!(!f.contains("pdlang_ext_shape_drop"), "{:?}\n{}", mode, f);
        assert!(!ir.contains("@pdlang_ext_shape_drop("), "{:?}", mode);
    }
}

/// `[64 pkre pkim 10(` from a loadbang into `pique`, with the two arrays it names, and a second message box naming
/// `pkre` again into a second `pique` (both after the arrays' graphs).
const PIQUE: &str = "#N canvas 0 0 450 300 12;\n#N canvas 0 0 450 300 (subpatch) 0;\n#X array pkre 8 float 3;\n\
#A 0 1 2 3 4 5 6 7 8;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 300 10 graph;\n#N canvas 0 0 450 300 (subpatch) 0;\n\
#X array pkim 8 float 2;\n#X coords 0 1 8 -1 200 140 1 0 0;\n#X restore 300 200 graph;\n#X obj 0 0 loadbang;\n\
#X msg 0 30 64 pkre pkim 10;\n#X obj 0 60 pique;\n#X obj 0 90 print PK;\n#X msg 100 30 8 pkre nosuch 2;\n\
#X obj 100 60 pique 2;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 2 0 6 0;\n\
#X connect 6 0 7 0;\n#X connect 7 0 5 0;\n";

/// A call whose message carries constant names is one `pdlang_ext_call_fs` with its floats (0 at a name) and a private
/// constant array of a pointer per atom, null at a float and the module's one constant string of each distinct name at
/// a symbol; a module whose every call carries a name imports no `pdlang_ext_call_f`. Each table a name names is
/// registered once, after both constructors (`pdlang_ext_table`), `nosuch` none.
#[test]
fn a_symbol_call_is_one_call_fs_with_a_constant_array() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // the canvas-tree parser, which reads the graphs' arrays
        let ctx = Context::create();
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", PIQUE).expect("parses");
        p.compat = mode;
        let m = crate::lower::build_ctx_module_from_graph_opts(
            &ctx,
            "t",
            &p,
            None,
            crate::lower::DEFAULT_MAX_SR,
        )
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        let ir = m.print_to_string().to_string();
        drop(m);
        assert_eq!(
            ir.matches("call i32 @pdlang_ext_call_fs(").count(),
            2,
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(!ir.contains("@pdlang_ext_call_f("), "{:?}\n{}", mode, ir);
        for name in ["pkre", "pkim", "nosuch"] {
            let def = format!(
                "@x.sym.{} = private unnamed_addr constant [{} x i8] c\"{}\\00\"",
                name,
                name.len() + 1,
                name
            );
            assert_eq!(ir.matches(&def).count(), 1, "{:?} {}\n{}", mode, name, ir);
        }
        assert!(
            ir.contains(
                "private constant [4 x ptr] [ptr null, ptr @x.sym.pkre, ptr @x.sym.pkim, ptr null]"
            ),
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(
            ir.contains("private constant [4 x ptr] [ptr null, ptr @x.sym.pkre, ptr @x.sym.nosuch, ptr null]"),
            "{:?}\n{}",
            mode,
            ir
        );
        // the call's floats, 0 at each name
        assert!(ir.contains("store float 6.400000e+01"), "{:?}", mode);
        assert_eq!(
            ir.matches("call i32 @pdlang_ext_table(").count(),
            2,
            "{:?}\n{}",
            mode,
            ir
        );
        let last_new = ir
            .rfind("call i32 @pdlang_ext_new_floats(")
            .expect("the constructors");
        assert!(
            ir.find("call i32 @pdlang_ext_table(").expect("a table") > last_new,
            "{:?}",
            mode
        );
    }
}

/// `pique` on `pkre`, which a `tabwrite~` a message starts fills, and on `pkim`, which nothing writes: the first is
/// registered once with its own cells in the ctx (`pdlang_ext_table_live`; in the writer's slot, or for 1024 points in
/// their own block), the second with its saved points (`pdlang_ext_table`), after the constructor. With no message into
/// the `tabwrite~` both are saved points and the module does not import the live entry.
#[test]
fn a_table_a_tabwrite_fills_is_registered_with_its_cells() {
    let patch = |points: usize, bang: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 64 pkre pkim 10;\n#X obj 0 60 pique;\n\
             #X obj 0 90 print PK;\n#X obj 90 0 osc~ 440;\n#X obj 90 60 tabwrite~ pkre;\n#X obj 0 120 table pkre {points};\n\
             #X obj 0 150 table pkim {points};\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n\
             #X connect 4 0 5 0;\n{bang}"
        )
    };
    let build = |text: &str, mode| {
        let ctx = Context::create();
        let mut p = pdlang_front::pdtree::parse_patch_file("t.pd", text).expect("parses");
        p.compat = mode;
        let m = crate::lower::build_ctx_module_from_graph_opts(
            &ctx,
            "t",
            &p,
            None,
            crate::lower::DEFAULT_MAX_SR,
        )
        .unwrap_or_else(|e| panic!("{:?}: {}", mode, e));
        m.print_to_string().to_string()
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for points in [64, 1024] {
            let ir = build(&patch(points, "#X connect 0 0 5 0;\n"), mode);
            let live: Vec<&str> = ir
                .lines()
                .filter(|l| l.contains("call i32 @pdlang_ext_table_live("))
                .collect();
            let saved: Vec<&str> = ir
                .lines()
                .filter(|l| l.contains("call i32 @pdlang_ext_table("))
                .collect();
            assert_eq!((live.len(), saved.len()), (1, 1), "{:?}\n{}", mode, ir);
            assert!(live[0].contains(&format!("i32 {})", points)), "{}", live[0]);
            assert!(
                live[0].matches("ptr %").count() == 2,
                "the block and the cells are the ctx's: {}",
                live[0]
            );
            assert!(
                ir.find(live[0]) > ir.rfind("call i32 @pdlang_ext_new_floats("),
                "{:?}",
                mode
            );
            let idle = build(&patch(points, ""), mode);
            assert!(!idle.contains("pdlang_ext_table_live"), "{:?}", mode);
            assert_eq!(idle.matches("call i32 @pdlang_ext_table(").count(), 2);
        }
    }
}

/// Registers the class `name` from its descriptor `text`, in a directory of its own. The tests of one binary run on
/// parallel threads of one process: each caller holds a [`Once`], so no test reads a descriptor another one is
/// writing.
fn register(name: &str, text: &str) {
    let d = std::env::temp_dir().join(format!("pdlang_qgen_{}_{}", name, std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    std::fs::write(d.join(format!("{}.desc", name)), text).expect("write");
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &[name]).expect("loads");
}

/// ELSE's `float2bits` (its `outshapes` line, format 16), registered once per process.
fn float2bits_class() {
    static DONE: Once = Once::new();
    let text ="format             16\nclass              float2bits\nsetup              float2bits_setup\n\
                library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                creation           A_DEFFLOAT\ninlets             c c:float\noutlets            c:anything\n\
                methods            bang float split() set(F)\nsize               80\nheap_ctor          const 0\n\
                heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                variadic           none\nsends              bang=0:1 float=0:1 split=0:3 set=none\n\
                outshapes          0=list:f32,mantissa:f23,exponent:f8,sign:f1\n";
    DONE.call_once(|| register("float2bits", text));
}

/// `0.5` then `split` from a loadbang into float2bits, its outlet into a `print`.
const F2B: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 0.5 \\, split;\n\
#X obj 0 60 float2bits;\n#X obj 0 90 print f2b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

/// The selector bytes an atom hook compares, in order, as characters (`\0` for the NUL).
fn selector_bytes(f: &str) -> String {
    f.lines()
        .filter(|l| l.contains("%xo.se") && l.contains("icmp eq i8"))
        .map(|l| {
            let v: i64 = l
                .rsplit(", ")
                .next()
                .unwrap_or("")
                .trim()
                .parse()
                .expect("a byte");
            if v == 0 {
                '\0'
            } else {
                (v as u8) as char
            }
        })
        .collect()
}

/// A call whose arms have selectors (float2bits' four shapes) is one `pdlang_ext_call_a` with the atom hook, and the
/// module imports no `pdlang_ext_call_f`: the hook takes the selector and the symbol array beside the floats, each arm
/// compares its outlet and count and then its selector byte by byte with constants (`list`, `mantissa`, `exponent`,
/// `sign`, each up to its NUL), with no call of a libc string function. Both calls (`0.5` and `split`) pass a null
/// symbol array.
#[test]
fn a_shape_arm_call_is_one_call_a_with_inline_selector_compares() {
    float2bits_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(F2B, mode);
        assert_eq!(
            ir.matches("call i32 @pdlang_ext_call_a(").count(),
            2,
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(!ir.contains("@pdlang_ext_call_f("), "{:?}\n{}", mode, ir);
        assert!(!ir.contains("@pdlang_ext_call_fs("), "{:?}\n{}", mode, ir);
        assert!(
            ir.contains(
                "declare i32 @pdlang_ext_call_a(ptr, ptr, ptr, ptr, i32, i32, i32, ptr, ptr)"
            ),
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(
            !ir.contains("strcmp") && !ir.contains("memcmp") && !ir.contains("bcmp"),
            "{:?}",
            mode
        );
        for k in 0..2 {
            let name = format!("pdlang_q_xo{}", k);
            let at = ir
                .find(&format!("define internal void @{}(", name))
                .unwrap_or_else(|| panic!("no {}", name));
            assert!(
                ir[at..].starts_with(&format!(
                    "define internal void @{}(ptr %0, i32 %1, i32 %2, i32 %3, ptr %4, i32 %5, ptr %6, ptr %7)",
                    name
                )),
                "{:?}\n{}",
                mode,
                &ir[at..at + 120]
            );
            let f = body(&ir, &name);
            assert_eq!(
                selector_bytes(f),
                "list\0mantissa\0exponent\0sign\0",
                "{:?}\n{}",
                mode,
                f
            );
        }
        assert!(
            ir.matches(", ptr null)").count() >= 2,
            "{:?}: each call's symbol array is null\n{}",
            mode,
            ir
        );
    }
}

/// ELSE's `symbol2any` (format 17: its `symatoms` line and its `outshapes` line of a bang and the given selector),
/// registered once per process.
fn symbol2any_class() {
    static DONE: Once = Once::new();
    let text = "format             17\nclass              symbol2any\nsetup              symbol2any_setup\n\
                library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                creation           (none)\ninlets             c\noutlets            c:anything\n\
                methods            bang symbol\nsize               80\nheap_ctor          const 256\n\
                heap_msg           256\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
                variadic           none\nsends              bang=0:1 symbol=0:1\nsymatoms           symbol=0\n\
                outshapes          0=bang:-,(s):-\n";
    DONE.call_once(|| register("symbol2any", text));
}

/// `symbol foo` then a bang from a loadbang into symbol2any, its outlet into a `print`.
const S2A: &str = "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 symbol foo \\, bang;\n\
#X obj 0 60 symbol2any;\n#X obj 0 90 print s2a;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n";

/// An arm of the given selector (symbol2any's `(s):-`) compares no selector byte: the hook calls the module's one
/// `pdlang_q_symfind` on the message's selector (`%4`), a binary search of `pdlang_qsymsort` (the symbol table's ids
/// sorted by their bytes, a private constant), and runs the arm when the id is found (`%xo.hit`, a signed compare
/// with 0), else falls to the drop post; the `bang` arm keeps its byte compares, and the arm of the given selector
/// is and-ed with the null test of the symbol array as every shape arm is. A module with no such arm (float2bits',
/// pfxsplit's) holds neither the search nor the index.
#[test]
fn a_given_selector_arm_searches_the_sorted_symbol_index() {
    symbol2any_class();
    float2bits_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(S2A, mode);
        assert_eq!(
            ir.matches("define internal i32 @pdlang_q_symfind(ptr")
                .count(),
            1,
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(
            ir.contains("@pdlang_qsymsort = private constant ["),
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(
            !ir.contains("strcmp") && !ir.contains("memcmp") && !ir.contains("bcmp"),
            "{:?}",
            mode
        );
        for k in 0..2 {
            let f = body(&ir, &format!("pdlang_q_xo{}", k));
            assert_eq!(
                f.matches("call i32 @pdlang_q_symfind(ptr %4)").count(),
                1,
                "{:?}\n{}",
                mode,
                f
            );
            assert!(
                f.lines()
                    .any(|l| l.contains("%xo.hit = icmp sge i32 %xo.id, 0")),
                "{:?}\n{}",
                mode,
                f
            );
            assert_eq!(selector_bytes(f), "bang\0", "{:?}\n{}", mode, f);
            assert_eq!(
                f.lines()
                    .filter(|l| l.contains("%xo.mn") && l.ends_with(", %xo.ns"))
                    .count(),
                2,
                "{:?}\n{}",
                mode,
                f
            );
        }
        for other in [self::ir(F2B, mode), self::ir(&patch(&[0, 1]), mode)] {
            assert!(
                !other.contains("pdlang_q_symfind") && !other.contains("pdlang_qsymsort"),
                "{:?}",
                mode
            );
        }
    }
}

/// A patch whose external sends floats only (`pfxsplit`) keeps the float hook: `pdlang_ext_call_f`, a hook of six
/// parameters, no selector compare, and no import of `pdlang_ext_call_a`.
#[test]
fn a_float_only_call_keeps_the_float_hook() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&patch(&[0, 1]), mode);
        assert!(ir.contains("call i32 @pdlang_ext_call_f("), "{:?}", mode);
        assert!(!ir.contains("pdlang_ext_call_a"), "{:?}", mode);
        assert!(
            ir.contains("define internal void @pdlang_q_xo0(ptr %0, i32 %1, i32 %2, i32 %3, i32 %4, ptr %5)"),
            "{:?}",
            mode
        );
        assert!(!ir.contains("%xo.se"), "{:?}", mode);
        assert!(!ir.contains("%xo.ns"), "{:?}", mode);
    }
}

/// Each shape arm of an atom hook runs only when the symbol array (`%7`) is null: the hook tests it once, and every
/// arm's outlet and count match (float2bits' four) is and-ed with that test before its selector compare, so a message
/// holding a symbol atom (passed as float 0 with its name in the array) falls to the runtime's drop post.
#[test]
fn a_shape_arm_runs_only_when_the_symbol_array_is_null() {
    float2bits_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(F2B, mode);
        let f = body(&ir, "pdlang_q_xo0");
        let ns: Vec<&str> = f.lines().filter(|l| l.contains("%xo.ns =")).collect();
        assert_eq!(ns.len(), 1, "{:?}\n{}", mode, f);
        assert!(
            ns[0].contains("icmp eq ptr %7, null"),
            "{:?}: {}",
            mode,
            ns[0]
        );
        assert_eq!(
            f.lines()
                .filter(|l| l.contains("%xo.mn")
                    && l.contains("and i1 %xo.m")
                    && l.ends_with(", %xo.ns"))
                .count(),
            4,
            "{:?}\n{}",
            mode,
            f
        );
        assert_eq!(
            f.matches("call void @pdlang_ext_shape_drop(").count(),
            1,
            "{:?}\n{}",
            mode,
            f
        );
    }
}

/// cyclone's `listfunnel` (format 18: a name at every atom of its `list` and `anything` slots, its outlet's
/// `list:f2` and `list:f1+s1`), registered once per process.
fn listfunnel_class() {
    static DONE: Once = Once::new();
    let text = "format             18\nclass              listfunnel\nsetup              listfunnel_setup\n\
                library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
                creation           A_DEFFLOAT\ninlets             c\noutlets            c:list2\n\
                methods            float symbol list anything offset(f)\nsize               64\n\
                heap_ctor          const 0\nheap_msg           0\nclocks             0\nalloc_in_perform   no\n\
                emits_from_perform no\nvariadic           none\n\
                sends              float=0:1 symbol=0:1 list=0:unbounded anything=0:unbounded offset=none\n\
                symatoms           symbol=0 list=* anything=*\noutshapes          0=list:f2,list:f1+s1\n";
    DONE.call_once(|| register("listfunnel", text));
}

/// `msg` from a loadbang into listfunnel, its outlet into a `print`.
fn lf_patch(msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 listfunnel;\n\
         #X obj 0 90 print lf;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg
    )
}

/// The bytes of the names an atom hook's arms of names compare, in order, as characters (`\0` for the NUL).
fn name_bytes(f: &str) -> String {
    f.lines()
        .filter(|l| l.contains("%xo.ne") && l.contains("icmp eq i8"))
        .map(|l| {
            let v: i64 = l
                .rsplit(", ")
                .next()
                .unwrap_or("")
                .trim()
                .parse()
                .expect("a byte");
            if v == 0 {
                '\0'
            } else {
                (v as u8) as char
            }
        })
        .collect()
}

/// An arm of names (listfunnel's `list:f1+s1` for `[1 foo 3(`) runs on the atom hook with no search: after its
/// outlet, count and `list` selector tests it needs a non-null symbol array (`%xo.nn`) and, per atom, the array's
/// entry (`%xo.y`): null at the float, and at the name non-null and its bytes `foo` and the NUL compared inline
/// (`%xo.ne`), no libc call; the arm of floats (`list:f2`) keeps the null test of the array. The module has neither
/// the symbol search nor its index, and a call of floats only (`[1 2 3(`) has no test of names.
#[test]
fn a_name_arm_compares_each_atom_inline_with_no_search() {
    listfunnel_class();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ir = ir(&lf_patch("1 foo 3"), mode);
        assert_eq!(
            ir.matches("call i32 @pdlang_ext_call_a(").count(),
            1,
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(!ir.contains("@pdlang_ext_call_f("), "{:?}\n{}", mode, ir);
        assert!(
            !ir.contains("pdlang_q_symfind") && !ir.contains("pdlang_qsymsort"),
            "{:?}\n{}",
            mode,
            ir
        );
        assert!(
            !ir.contains("strcmp") && !ir.contains("memcmp") && !ir.contains("bcmp"),
            "{:?}",
            mode
        );
        let f = body(&ir, "pdlang_q_xo0");
        assert_eq!(selector_bytes(f), "list\0list\0", "{:?}\n{}", mode, f);
        assert_eq!(name_bytes(f), "foo\0", "{:?}\n{}", mode, f);
        let nn: Vec<&str> = f.lines().filter(|l| l.contains("%xo.nn =")).collect();
        assert_eq!(nn.len(), 1, "{:?}\n{}", mode, f);
        assert!(
            nn[0].contains("xor i1 %xo.ns, true"),
            "{:?}: {}",
            mode,
            nn[0]
        );
        assert_eq!(
            f.lines()
                .filter(|l| l.contains("%xo.mn") && l.ends_with(", %xo.ns"))
                .count(),
            1,
            "{:?}\n{}",
            mode,
            f
        );
        assert_eq!(
            f.lines()
                .filter(|l| l.contains("%xo.yn") && l.contains("icmp eq ptr"))
                .count(),
            2,
            "{:?}\n{}",
            mode,
            f
        );
        let floats = super::ext_tests::ir(&lf_patch("1 2 3"), mode);
        let f = body(&floats, "pdlang_q_xo0");
        assert_eq!(selector_bytes(f), "list\0", "{:?}\n{}", mode, f);
        assert!(
            !f.contains("%xo.nn") && !f.contains("%xo.y"),
            "{:?}\n{}",
            mode,
            f
        );
    }
}

/// ELSE's `break` (format 19: a name at every atom of its `anything` slot, its outlet's messages parts of the call's),
/// and `brake`, the same class without those lines, each registered once per process.
fn break_classes() {
    static DONE: Once = Once::new();
    let text = |format: u32, class: &str, lines: &str| {
        format!(
            "format             {format}\nclass              {class}\nsetup              {class}_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
             creation           A_DEFSYM\ninlets             c\noutlets            c:list1\n\
             methods            float symbol anything\nsize               64\nheap_ctor          const 0\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nsends              float=0:1 symbol=0:1 anything=0:1\n{lines}"
        )
    };
    DONE.call_once(|| {
        let lines = "symatoms           symbol=0 anything=*\nechoparts          0\n";
        register("break", &text(19, "break", lines));
        register("brake", &text(1, "brake", ""));
    });
}

/// ELSE's `delace` (format 22: its `listsends` rule places each atom, so a list may hold names), and `delacq`, the same
/// class without the `symatoms` line, each registered once per process.
fn delace_classes() {
    static DONE: Once = Once::new();
    let text = |format: u32, class: &str, lines: &str| {
        format!(
            "format             {format}\nclass              {class}\nsetup              {class}_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
             creation           A_GIMME\ninlets             c\noutlets            c:list1 c:anything\n\
             methods            list\nsize               72\nheap_ctor          const 16\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nsends              list=0:1,1:1\nlistsends          list=deal\n{lines}"
        )
    };
    DONE.call_once(|| {
        register("delace", &text(22, "delace", "symatoms           list=*\n"));
        register("delacq", &text(13, "delacq", ""));
    });
}

/// A dealt list with names is one call on the atom hook, whose outlets compare the names the rule gives them: the
/// first, second and last atom of `list foo 1 bar 2 baz` on outlet 0, floats alone on outlet 1. A list of floats builds
/// the module it built without the `symatoms` line, on the float hook, but for the class's name.
#[test]
fn a_dealt_list_compares_its_names_on_the_outlet_the_rule_gives_them() {
    delace_classes();
    let patch = |class: &str, msg: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 {} 2;\n\
             #X obj 0 90 print a;\n#X obj 90 90 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n",
            msg, class
        )
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let named = ir(&patch("delace", "list foo 1 bar 2 baz"), mode);
        assert_eq!(
            named.matches("call i32 @pdlang_ext_call_a(").count(),
            1,
            "{:?}\n{}",
            mode,
            named
        );
        assert_eq!(
            name_bytes(body(&named, "pdlang_q_xo0")),
            "foo\0bar\0baz\0",
            "{:?}\n{}",
            mode,
            named
        );
        let floats = ir(&patch("delace", "1 2 3 4 5"), mode);
        assert!(
            !floats.contains("pdlang_ext_call_a"),
            "{:?}\n{}",
            mode,
            floats
        );
        let plain = ir(&patch("delacq", "1 2 3 4 5"), mode);
        assert_eq!(floats, plain.replace("delacq", "delace"), "{:?}", mode);
    }
}

/// A class that sends its message on whole beside a `listsends` rule of its float lists (`routeall`): the call's hook
/// compares the names of a list with names on each outlet, through `pdlang_ext_call_a`; a list of floats calls through
/// the float hook, its IR that of the class without the `symatoms` and `echoparts` lines.
#[test]
fn a_list_sent_on_whole_compares_its_names_on_both_outlets() {
    static DONE: Once = Once::new();
    let text = |format: u32, class: &str, lines: &str| {
        format!(
            "format             {format}\nclass              {class}\nsetup              {class}_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
             creation           A_GIMME\ninlets             c c:float\noutlets            c:list1 c:list1\n\
             methods            list anything\nsize               96\nheap_ctor          const 32\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nsends              list=0:1,1:1 anything=0:1,1:1\n\
             listsends          list=one:0|1\n{lines}"
        )
    };
    DONE.call_once(|| {
        let lines = "symatoms           list=* anything=*\nechoparts          0 1 whole\n";
        register("routea", &text(23, "routea", lines));
        register("routeq", &text(13, "routeq", ""));
    });
    let patch = |class: &str, msg: &str| {
        format!(
            "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 {} 1;\n\
             #X obj 0 90 print a;\n#X obj 90 90 print b;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n\
             #X connect 2 0 3 0;\n#X connect 2 1 4 0;\n",
            msg, class
        )
    };
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let named = ir(&patch("routea", "list 1 foo 2 bar"), mode);
        assert_eq!(
            named.matches("call i32 @pdlang_ext_call_a(").count(),
            1,
            "{:?}\n{}",
            mode,
            named
        );
        assert_eq!(
            name_bytes(body(&named, "pdlang_q_xo0")),
            "foo\0bar\0foo\0bar\0",
            "{:?}\n{}",
            mode,
            named
        );
        let floats = ir(&patch("routea", "1 2 3"), mode);
        assert!(
            !floats.contains("pdlang_ext_call_a"),
            "{:?}\n{}",
            mode,
            floats
        );
        let plain = ir(&patch("routeq", "1 2 3"), mode);
        assert_eq!(floats, plain.replace("routeq", "routea"), "{:?}", mode);
    }
}

/// `msg` from a loadbang into `[<class> -]`, its outlet into a `print`.
fn brk_patch(class: &str, msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 {} -;\n\
         #X obj 0 90 print brk;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg, class
    )
}

/// ELSE's `hot` (format 20: it keeps the last message of each inlet, and every call sends them), and `hoq`, the same
/// class without those lines, each registered once per process.
fn hot_classes() {
    static DONE: Once = Once::new();
    let text = |format: u32, class: &str, lines: &str| {
        format!(
            "format             {format}\nclass              {class}\nsetup              {class}_setup\n\
             library            test\npd                 0.56-5 f009fd8d  extrt 1\n\
             creation           A_DEFFLOAT\ninlets             c c\noutlets            c:list1 c:list1\n\
             methods            list anything set(g)\nsize               80\nheap_ctor          const 4352\n\
             heap_msg           0\nclocks             0\nalloc_in_perform   no\nemits_from_perform no\n\
             variadic           none\nproxy_inlets       1=_hot_proxy:list,anything,set(g)\n\
             sends              list=0:1,1:1 anything=0:1,1:1 set=none 1:list=0:1,1:1 1:anything=0:1,1:1 1:set=none\n\
             {lines}"
        )
    };
    DONE.call_once(|| {
        let lines =
            "symatoms           list=* anything=* set=*\nstored             call *=* set zero\n";
        register("hot", &text(20, "hot", lines));
        register("hoq", &text(1, "hoq", ""));
    });
}

/// `msg` from a loadbang into the left inlet of `[<class>]`, its left outlet into a `print`.
fn hot_patch(class: &str, msg: &str) -> String {
    format!(
        "#N canvas 0 0 450 300 12;\n#X obj 0 0 loadbang;\n#X msg 0 30 {};\n#X obj 0 60 {};\n#X obj 0 90 print h;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
        msg, class
    )
}

/// A box of a `stored` class with messages of names has an arm of the hook for each message its inlet can keep, on
/// every call, matched by selector and names on the atom hook: a call of `2` may send the `foo x` an earlier call
/// kept. A box whose messages are all floats runs on the float hook, its arms matched by count, and with one float
/// alone its module is the one of the class without the line, but for the class's name.
#[test]
fn an_arm_per_kept_message_and_floats_alone_as_without_the_line() {
    hot_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let mixed = ir(&hot_patch("hot", "foo x \\, 2"), mode);
        assert_eq!(
            mixed.matches("call i32 @pdlang_ext_call_a(").count(),
            2,
            "{:?}\n{}",
            mode,
            mixed
        );
        assert!(
            !mixed.contains("@pdlang_ext_call_f("),
            "{:?}\n{}",
            mode,
            mixed
        );
        for hook in ["pdlang_q_xo0", "pdlang_q_xo1"] {
            let f = body(&mixed, hook);
            let sels = selector_bytes(f);
            assert!(
                sels.contains("foo\0") && sels.contains("float\0") && sels.len() == 10,
                "{:?} {}: {:?}",
                mode,
                hook,
                sels
            );
            assert_eq!(name_bytes(f), "x\0", "{:?} {}", mode, hook);
        }
        let floats = ir(&hot_patch("hot", "1 \\, 2 3"), mode);
        assert_eq!(
            floats.matches("call i32 @pdlang_ext_call_f(").count(),
            2,
            "{:?}\n{}",
            mode,
            floats
        );
        assert!(
            !floats.contains("pdlang_ext_call_a"),
            "{:?}\n{}",
            mode,
            floats
        );
        let one = ir(&hot_patch("hot", "5"), mode);
        let plain = ir(&hot_patch("hoq", "5"), mode);
        assert_eq!(one, plain.replace("hoq", "hot"), "{:?}", mode);
    }
}

/// The outlet of parts of break's call `-a 1 2 -b x 3 -c` has the ten arms of its parts on the one atom hook, each its
/// selector's bytes and then its names' compared inline, with no search of the symbol table and no libc call. A float
/// call's module is the one of the class without the lines, on the float hook, but for the class's name.
#[test]
fn an_arm_per_part_of_the_message_and_a_float_call_as_without_the_line() {
    break_classes();
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let parts = ir(&brk_patch("break", "-a 1 2 -b x 3 -c"), mode);
        assert_eq!(
            parts.matches("call i32 @pdlang_ext_call_a(").count(),
            1,
            "{:?}\n{}",
            mode,
            parts
        );
        for no in [
            "pdlang_q_symfind",
            "pdlang_qsymsort",
            "strcmp",
            "memcmp",
            "bcmp",
        ] {
            assert!(!parts.contains(no), "{:?}: {}", mode, no);
        }
        let f = body(&parts, "pdlang_q_xo0");
        assert_eq!(
            selector_bytes(f),
            "-a\0-a\0-a\0-a\0-b\0-b\0-b\0x\0x\0-c\0",
            "{:?}\n{}",
            mode,
            f
        );
        assert_eq!(
            name_bytes(f),
            "-b\0-b\0x\0-b\0x\0-c\0x\0x\0-c\0-c\0",
            "{:?}\n{}",
            mode,
            f
        );
        let float = ir(&brk_patch("break", "5"), mode);
        assert!(
            float.contains("call i32 @pdlang_ext_call_f(") && !float.contains("pdlang_ext_call_a"),
            "{:?}\n{}",
            mode,
            float
        );
        let plain = ir(&brk_patch("brake", "5"), mode);
        assert_eq!(float, plain.replace("brake", "break"), "{:?}", mode);
    }
}
