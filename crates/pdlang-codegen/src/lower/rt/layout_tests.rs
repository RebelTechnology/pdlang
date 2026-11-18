//! The ctx's block layout (`StateAlloc`, docs/DESIGN-memory.md 2.1 and 2.2): on a delay patch, a `tabwrite~`
//! looper, an fexpr~ patch, an hvcc-mode control-table patch, a queue patch and a patch with run-time tables,
//! every slot lies inside its block, the hot block comes first, the blocks are 16-aligned, disjoint and inside
//! `pdlang_ctx_size()`, a slot of 256 words or more other than the queue block is its own block (a run-time
//! table's points too), and a written table's header is hot with its points in their own block. Each patch's ctx
//! module also renders bit for bit what its render module renders, with the guard bytes after `pdlang_ctx_size()`
//! untouched.
use crate::lower::*;
use pdlang_front::pdparse::CompatMode;
use std::cell::RefCell;

/// One slot as `StateAlloc::finish` saw it: name, block, byte offset in the ctx, bytes.
#[derive(Clone, Debug)]
struct SlotRec {
    name: String,
    block: usize,
    off: u64,
    bytes: u64,
}

/// A module's final layout: its slots, (offset, bytes) per block, and the (header, points) slot names of each
/// split written table.
#[derive(Clone, Debug, Default)]
struct Layout {
    slots: Vec<SlotRec>,
    blocks: Vec<(u64, u64)>,
    split: Vec<(String, String)>,
}

thread_local! {
    static LAST: RefCell<Option<Layout>> = const { RefCell::new(None) };
}

/// Called by `StateAlloc::finish` (tests only): keeps the layout of the module being built on this thread.
pub(in crate::lower) fn record(st: &StateAlloc<'_>, blocks: &[(u64, u64)]) {
    let offs = st.slot_byte_offs();
    let slots: Vec<SlotRec> = st
        .slots
        .borrow()
        .iter()
        .zip(&offs)
        .map(|(s, off)| SlotRec {
            name: s.name.clone(),
            block: s.block,
            off: *off,
            bytes: s.words as u64 * CTX_SLOT_BYTES,
        })
        .collect();
    let split = st
        .tabw_split
        .borrow()
        .iter()
        .map(|(h, p)| (slots[*h].name.clone(), slots[*p].name.clone()))
        .collect();
    LAST.with(|l| {
        *l.borrow_mut() = Some(Layout {
            slots,
            blocks: blocks.to_vec(),
            split,
        })
    });
}

fn patch_of(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("p.pd", text).expect("loads"),
    );
    p.compat = mode;
    p
}

const NBLK: usize = 8;
const BS: usize = 64;

/// The render module's `NBLK` blocks of `BS` frames at 48 kHz, (L, R) interleaved per block as it writes them.
fn render(p: &Patch) -> Vec<u32> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "r", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * BS * NBLK];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, BS as i32, NBLK as i32) };
    out.iter().map(|x| x.to_bits()).collect()
}

/// The ctx module's layout, `pdlang_ctx_size()` and its output over `NBLK` process calls of `BS` frames (the
/// render module's order), on a ctx followed by 256 0xA5 guard bytes that must stay untouched.
fn ctx_run(p: &Patch) -> (Layout, u64, Vec<u32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    LAST.with(|l| *l.borrow_mut() = None);
    let m = build_ctx_module_from_graph_seeded(&ctx, "c", p, None)
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    let lay = LAST
        .with(|l| l.borrow_mut().take())
        .expect("the ctx build recorded its layout");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    type ProcFn = unsafe extern "C" fn(*mut u8, *mut f32, i32);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
    let pr = unsafe { ee.get_function::<ProcFn>("pdlang_process") }.expect("process");
    let sz = unsafe { size.call() } as usize;
    let guard = 256usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; (sz + guard) / 16];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = Vec::new();
    for _ in 0..NBLK {
        let mut blk = vec![f32::NAN; 2 * BS];
        unsafe { pr.call(cp, blk.as_mut_ptr(), BS as i32) };
        out.extend(blk.iter().map(|x| x.to_bits()));
    }
    let tail = unsafe { std::slice::from_raw_parts(cp.add(sz), guard) };
    assert!(
        tail.iter().all(|b| *b == 0xA5),
        "pdlang wrote past pdlang_ctx_size()"
    );
    (lay, sz as u64, out)
}

/// The layout rules on `lay` with `pdlang_ctx_size()` `size`.
fn check_layout(lay: &Layout, size: u64) {
    assert!(!lay.blocks.is_empty(), "the hot block always exists");
    // Blocks: back to back from 0 in block order (the hot block first), 16-aligned, multiples of 16, and the
    // ctx is the end of the last one (at least 16 bytes).
    let mut end = 0;
    for (b, (off, bytes)) in lay.blocks.iter().enumerate() {
        assert_eq!(
            *off,
            end,
            "block {} starts where block {} ends",
            b,
            b.max(1) - 1
        );
        assert_eq!(off % 16, 0, "block {} is 16-aligned", b);
        assert_eq!(bytes % 16, 0, "block {} is a multiple of 16 bytes", b);
        if b > 0 {
            assert!(*bytes > 0, "block {} is not empty", b);
        }
        end = off + bytes;
    }
    assert_eq!(
        size,
        end.max(16),
        "pdlang_ctx_size() is the last block's end"
    );
    // Slots: inside their block; slots disjoint.
    for s in &lay.slots {
        let (boff, bbytes) = lay.blocks[s.block];
        assert!(
            s.off >= boff && s.off + s.bytes <= boff + bbytes,
            "slot {} lies inside block {}",
            s.name,
            s.block
        );
        let big = s.bytes >= BLOCK_MIN_WORDS as u64 * CTX_SLOT_BYTES;
        // A written table with fewer than 256 points is one hot slot, header and points.
        let small_tabw = s.name.starts_with("pdtabw")
            && !lay.split.iter().any(|(h, _)| h == &s.name)
            && !s.name.ends_with("_pts")
            && s.bytes < (tabsig::TABW_BUF + BLOCK_MIN_WORDS) as u64 * CTX_SLOT_BYTES;
        if s.name == "q_state" || small_tabw {
            assert_eq!(s.block, 0, "{} stays hot", s.name);
        } else {
            assert_eq!(
                s.block != 0,
                big,
                "slot {} ({} bytes): own block iff 1 KB or more",
                s.name,
                s.bytes
            );
        }
        if s.block != 0 {
            assert_eq!(s.off, boff, "slot {} is its block", s.name);
            assert_eq!(
                lay.slots.iter().filter(|t| t.block == s.block).count(),
                1,
                "block {} holds one slot",
                s.block
            );
        }
    }
    let mut spans: Vec<(u64, u64)> = lay.slots.iter().map(|s| (s.off, s.off + s.bytes)).collect();
    spans.sort();
    for w in spans.windows(2) {
        assert!(w[0].1 <= w[1].0, "slots overlap: {:?}", w);
    }
    // A split written table: header hot (TABW_BUF words), points their own block.
    for (h, p) in &lay.split {
        let hs = lay
            .slots
            .iter()
            .find(|s| &s.name == h)
            .expect("header slot");
        let ps = lay
            .slots
            .iter()
            .find(|s| &s.name == p)
            .expect("points slot");
        assert_eq!(hs.block, 0, "{} is hot", h);
        assert_eq!(
            hs.bytes,
            tabsig::TABW_BUF as u64 * CTX_SLOT_BYTES,
            "{} is the header",
            h
        );
        assert_ne!(ps.block, 0, "{} is its own block", p);
    }
}

/// Lays out `text` in `mode`, checks the rules and that the ctx module renders what the render module does; returns
/// the layout.
fn laid_out(text: &str, mode: CompatMode) -> Layout {
    let p = patch_of(text, mode);
    let (lay, size, out) = ctx_run(&p);
    check_layout(&lay, size);
    assert_eq!(
        out,
        render(&p),
        "ctx output equals render output ({:?})",
        mode
    );
    assert!(
        out.iter().any(|b| *b << 1 != 0),
        "the patch makes sound ({:?})",
        mode
    );
    lay
}

fn block_of(lay: &Layout, name: &str) -> usize {
    lay.slots
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("slot {} in {:?}", name, lay.slots))
        .block
}

/// A 100 ms delay line (its ring 1 KB or more at the default max sr) read 1 ms later, fed by an osc~.
const DELAY: &str =
    "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 delwrite~ dl 100;\n\
#X obj 120 60 delread~ dl 1;\n#X obj 120 120 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
#X connect 0 0 3 1;\n";

#[test]
fn delay_ring_is_its_own_block() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let lay = laid_out(DELAY, mode);
        assert_ne!(block_of(&lay, "del0_buf"), 0, "{:?}", mode);
        assert_eq!(block_of(&lay, "del0_w"), 0, "{:?}", mode);
    }
}

/// `[loadbang]` -> `[bang(` -> `tabwrite~ t` recording `phasor~ 700`, read back by `tabread~ t` at `[sig~ <idx>]`;
/// the table has `n` points.
fn looper(n: usize, idx: usize) -> String {
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 bang;\n#X obj 0 0 phasor~ 700;\n\
         #X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t {n};\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n\
         #X obj 0 0 sig~ {idx};\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
         #X connect 2 0 6 1;\n#X connect 7 0 5 0;\n#X connect 5 0 6 0;\n"
    )
}

#[test]
fn looper_table_points_are_their_own_block() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        // 1000 points: the header hot, the points their own block, read and written across it.
        for idx in [0, 70, 300, 999] {
            let lay = laid_out(&looper(1000, idx), mode);
            assert_eq!(
                lay.split,
                vec![("pdtabw0_st".to_string(), "pdtabw0_st_pts".to_string())],
                "{:?}",
                mode
            );
        }
        // 200 points: header and points stay one hot slot (130 + 200 words).
        let lay = laid_out(&looper(200, 150), mode);
        assert!(lay.split.is_empty(), "{:?}", mode);
        assert_eq!(block_of(&lay, "pdtabw0_st"), 0, "{:?}", mode);
    }
}

/// hvcc mode: a counter (`sig~ 1` -> `rpole~ 1`) recorded from a loadbang by `tabwrite~ t` into `table t 1000`, read
/// back by `tabread~ t` at the counter minus one (eval/hvtabwrite_cycle165_tests.rs's patch).
const HV_LOOPER: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 sig~ 1;\n#X obj 0 0 rpole~ 1;\n#X obj 0 0 -~ 1;\n\
#X obj 0 0 tabread~ t;\n#X obj 0 0 tabwrite~ t;\n#X obj 0 0 dac~;\n#X obj 0 0 loadbang;\n#X obj 0 0 table t 1000;\n\
#X connect 0 0 1 0;\n#X connect 0 0 1 1;\n#X connect 1 0 2 0;\n#X connect 1 0 4 0;\n#X connect 2 0 3 0;\n\
#X connect 3 0 5 0;\n#X connect 6 0 4 0;\n";

#[test]
fn hvcc_looper_table_points_are_their_own_block() {
    let lay = laid_out(HV_LOOPER, CompatMode::Hvcc);
    assert_eq!(
        lay.split,
        vec![("pdtabw0_st".to_string(), "pdtabw0_st_pts".to_string())]
    );
    // The reader (dac~ left) reads back what the writer wrote in the points block this sample: the counter, i + 1.
    let (_, _, out) = ctx_run(&patch_of(HV_LOOPER, CompatMode::Hvcc));
    for i in 0..NBLK * BS {
        let l = f32::from_bits(out[(i / BS) * 2 * BS + i % BS]);
        assert_eq!(l, (i + 1) as f32, "sample {}", i);
    }
}

/// `fexpr~` with four rings of 64 (1 + 4 * 64 words): its slot is its own block.
const FEXPR: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 300;\n#X obj 120 20 sig~ 0.25;\n\
#X obj 20 100 fexpr~ \\$x1[-64] + \\$x2[-64] + \\$x3[-1] + \\$y1[-64] * 0.5;\n#X obj 20 200 dac~;\n\
#X connect 0 0 2 0;\n#X connect 1 0 2 1;\n#X connect 0 0 2 2;\n#X connect 2 0 3 0;\n";

#[test]
fn fexpr_rings_are_their_own_block() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let lay = laid_out(FEXPR, mode);
        assert_ne!(block_of(&lay, "pdfexpr0_st"), 0, "{:?}", mode);
    }
}

/// hvcc mode: the control tables' construction copies (`tab<T>_buf`): a 300-point array whose first three points
/// are `#A 0 1 2 3` (its own block) and an 8-point `table` (hot).
/// (hvcc sizes an array from its `#A` values, so all 300 are given.)
fn ctl_table() -> String {
    format!(
        "#N canvas 0 0 100 100 10;\n#X obj 10 10 osc~ 440;\n#X obj 10 40 dac~;\n\
         #N canvas 0 22 450 278 (subpatch) 0;\n#X array big 300 float 3;\n#A 0 1 2 3{};\n\
         #X restore 10 10 graph;\n#X obj 10 10 table small 8;\n#X connect 0 0 1 0;\n",
        " 0".repeat(297)
    )
}

#[test]
fn hvcc_control_table_follows_the_rule() {
    let p = patch_of(&ctl_table(), CompatMode::Hvcc);
    let (lay, size, out) = ctx_run(&p);
    check_layout(&lay, size);
    assert_eq!(out, render(&p));
    assert_ne!(block_of(&lay, "tab0_buf"), 0);
    assert_eq!(block_of(&lay, "tab1_buf"), 0);
    // pdlang_init wrote the array's construction contents at its block's offset.
    let big = lay.slots.iter().find(|s| s.name == "tab0_buf").unwrap();
    assert_eq!(big.bytes, 300 * 4);
    let ctx = ctx_after_init(&p);
    let word = |i: u64| {
        let o = (big.off + 4 * i) as usize;
        f32::from_le_bytes(ctx[o..o + 4].try_into().unwrap())
    };
    assert_eq!([word(0), word(1), word(2), word(299)], [1.0, 2.0, 3.0, 0.0]);
}

/// The ctx's bytes after `pdlang_init` at 48 kHz on a ctx first filled with 0xA5.
fn ctx_after_init(p: &Patch) -> Vec<u8> {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ctx = Context::create();
    let m = build_ctx_module_from_graph_seeded(&ctx, "c", p, None).expect("lowers");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type SizeFn = unsafe extern "C" fn() -> i32;
    type InitFn = unsafe extern "C" fn(*mut u8, f64);
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    unsafe { std::slice::from_raw_parts(cp, sz) }.to_vec()
}

/// A queue patch: a metro into a line into an `osc~`'s frequency, the osc~ into a delay line (a block after the hot
/// block that holds the queue); with `env`, also an `env~ 1024` (its window in the queue block, the pd modes only)
/// setting a second osc~'s frequency.
fn queue(env: bool) -> String {
    let mut t = String::from(
        "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 metro 1;\n\
         #X msg 20 80 440 \\, 880 2;\n#X obj 20 110 line;\n#X obj 20 140 osc~;\n#X obj 20 200 dac~;\n\
         #X obj 120 140 delwrite~ q 50;\n#X obj 120 170 delread~ q 0.5;\n\
         #X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
         #X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 7 0 5 1;\n",
    );
    if env {
        t.push_str(
            "#X obj 200 140 env~ 1024;\n#X obj 200 170 line;\n#X obj 200 200 osc~;\n#X connect 4 0 8 0;\n\
             #X connect 8 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 5 0;\n",
        );
    }
    t
}

#[test]
fn queue_block_stays_hot() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let env = mode != CompatMode::Hvcc;
        let lay = laid_out(&queue(env), mode);
        assert_eq!(block_of(&lay, "q_state"), 0, "{:?}", mode);
        assert_ne!(block_of(&lay, "del0_buf"), 0, "{:?}", mode);
        let q = lay.slots.iter().find(|s| s.name == "q_state").unwrap();
        if env {
            assert!(
                q.bytes >= 1024,
                "{:?}: the queue block is 1 KB or more",
                mode
            );
        }
    }
}

/// Two tables a metro writes at run time: `table t 1024` (its points 1 KB or more, its own block) and `table u 8`
/// (in the queue block, its cells after `t`'s, so their words move down by `t`'s points). Each 1 ms tick `t b f f`
/// stores `0.37 c` at `t[c % 1024]` and `u[c % 8]`, then bangs a control `tabread4 t` at 4.5 and an `array sum t`.
/// dac~ left: `tabread~ t` at 5; right: `tabread~ u` at 3 + the `tabread4` + the sum (each through `[sig~]`).
const RT_TABLES: &str = "#N canvas 0 0 1 1 10;\n#X obj 0 0 table t 1024;\n#X obj 0 0 table u 8;\n\
#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n#X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n\
#X obj 0 0 % 1024;\n#X obj 0 0 * 0.37;\n#X obj 0 0 tabwrite t;\n#X obj 0 0 % 8;\n#X obj 0 0 tabwrite u;\n\
#X obj 0 0 sig~ 5;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 sig~ 3;\n#X obj 0 0 tabread~ u;\n#X obj 0 0 dac~;\n\
#X msg 0 0 4.5;\n#X obj 0 0 tabread4 t;\n#X obj 0 0 sig~;\n#X obj 0 0 +~;\n#X obj 0 0 array sum t;\n\
#X obj 0 0 sig~;\n#X obj 0 0 +~;\n\
#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n#X connect 5 0 4 1;\n#X connect 4 0 6 0;\n\
#X connect 6 2 7 0;\n#X connect 7 0 9 1;\n#X connect 6 2 10 0;\n#X connect 10 0 11 1;\n#X connect 6 1 8 0;\n\
#X connect 8 0 9 0;\n#X connect 8 0 11 0;\n#X connect 6 0 17 0;\n#X connect 17 0 18 0;\n#X connect 18 0 19 0;\n\
#X connect 6 0 21 0;\n#X connect 21 0 22 0;\n#X connect 12 0 13 0;\n#X connect 14 0 15 0;\n\
#X connect 13 0 16 0;\n#X connect 15 0 20 0;\n#X connect 19 0 20 1;\n#X connect 20 0 23 0;\n\
#X connect 22 0 23 1;\n#X connect 23 0 16 1;\n";

/// docs/DESIGN-memory.md section 6 step B3: a run-time table of 1 KB or more leaves the queue block for a block
/// of its own (`mtab_t`), a smaller one stays in it, and the ctx module (the queue's stores, `tabread4`, `array
/// sum` and the signal readers through the block) renders what the render module (every cell in its queue block)
/// does.
#[test]
fn rt_table_points_are_their_own_block() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let lay = laid_out(RT_TABLES, mode);
        assert_eq!(block_of(&lay, "q_state"), 0, "{:?}", mode);
        assert_ne!(block_of(&lay, "mtab_t"), 0, "{:?}", mode);
        assert!(
            !lay.slots.iter().any(|s| s.name == "mtab_u"),
            "{:?}: the 8-point table stays in the queue block",
            mode
        );
        let q = lay.slots.iter().find(|s| s.name == "q_state").unwrap();
        assert!(
            q.bytes < 1024,
            "{:?}: the queue block ({} bytes) no longer holds t's points",
            mode,
            q.bytes
        );
    }
}
