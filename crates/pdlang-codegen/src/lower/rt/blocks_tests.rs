//! B2 (docs/DESIGN-memory.md section 6): host-placed ctx blocks. `pdlang_block_info` reports the block table;
//! `pdlang_init_blocks(blocks, sr, heap, heap_bytes)` initialises a ctx whose blocks a tiered host placed where it
//! wants (none of these patches has C externals, so no heap: NULL and 0). A
//! delay patch, a `tabwrite~` looper (a split written table) and a run-time-queue patch are each placed with
//! every block in its own buffer (reverse order, gaps, 0xA5 guard bytes around each) and render the SAME output,
//! over every `PDLANG_CTX_PARTITION` block partition, as the single back-to-back ctx `pdlang_init(ctx)` fills,
//! with every guard byte untouched. The block table self-checks: every size a multiple of 16, the offsets
//! back to back, their sum `pdlang_ctx_size()`, block 0 the hot block, the table ordered by descending
//! `per_sample`. B3: a run-time table of 1 KB or more (a control `tabwrite` writes it) is its own block, placed
//! the same way.
use crate::lower::*;
use inkwell::execution_engine::ExecutionEngine;
use inkwell::targets::{InitializationConfig, Target};
use inkwell::OptimizationLevel;
use pdlang_front::pdparse::CompatMode;

const NBLK: usize = 8;
const BS: usize = 64;
const GUARD: usize = 64;

/// The C `pdlang_block_info_t` (docs/DESIGN-memory.md 3.1).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BlockInfo {
    name: *const u8,
    size: u32,
    align: u32,
    access: i32,
    per_sample: u32,
    offset: u32,
}

type SizeFn = unsafe extern "C" fn() -> i32;
type InitFn = unsafe extern "C" fn(*mut u8, f64);
type InitBlocksFn = unsafe extern "C" fn(*const *mut u8, f64, *mut u8, u32);
type InfoFn = unsafe extern "C" fn(i32, *mut BlockInfo) -> i32;

fn patch_of(text: &str, mode: CompatMode) -> Patch {
    let mut p = pdlang_front::pdparse::hvcc_mode(
        pdlang_front::pdtree::load_patch_file("p.pd", text).expect("loads"),
    );
    p.compat = mode;
    p
}

/// JIT the ctx module of `p`; returns the engine (kept alive) so the caller can resolve its functions.
fn engine<'c>(ctx: &'c Context, p: &Patch) -> ExecutionEngine<'c> {
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let m = build_ctx_module_from_graph_seeded(ctx, "c", p, None)
        .unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    m.create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine")
}

/// The block table of a JITted module.
fn block_table(ee: &ExecutionEngine) -> Vec<BlockInfo> {
    let info = unsafe { ee.get_function::<InfoFn>("pdlang_block_info") }.expect("block_info");
    let n = unsafe { info.call(0, std::ptr::null_mut()) };
    assert!(n >= 1, "at least the hot block");
    (0..n)
        .map(|i| {
            let mut bi = BlockInfo::default();
            let r = unsafe { info.call(i, &mut bi) };
            assert_eq!(r, n, "block_info returns the count");
            bi
        })
        .collect()
}

/// The single-buffer render: `pdlang_init(ctx)` then `NBLK` `pdlang_process` of `BS` frames, (L, R) per block.
fn render_one_ctx(ee: &ExecutionEngine) -> Vec<u32> {
    let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.expect("size");
    let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.expect("init");
    let pr = crate::lower::abi::test_proc::PlanarProc::get(ee).expect("process");
    let sz = unsafe { size.call() } as usize;
    let mut buf = vec![0xA5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5_A5A5u128; sz / 16];
    let cp = buf.as_mut_ptr() as *mut u8;
    unsafe { init.call(cp, 48000.0) };
    let mut out = Vec::new();
    for _ in 0..NBLK {
        let mut blk = vec![f32::NAN; 2 * BS];
        unsafe { pr.call(cp, blk.as_mut_ptr(), BS as i32) };
        out.extend(blk.iter().map(|x| x.to_bits()));
    }
    out
}

/// One host-placed block: a buffer of `GUARD` 0xA5 bytes, the block, `GUARD` 0xA5 bytes. The block base is the
/// middle; the guards must stay 0xA5.
struct Placed {
    buf: Vec<u8>,
    off: usize, // the block's byte offset inside `buf` (= GUARD)
    len: usize,
}

impl Placed {
    fn new(size: usize) -> Self {
        Placed {
            buf: vec![0xA5u8; GUARD + size + GUARD],
            off: GUARD,
            len: size,
        }
    }
    fn base(&mut self) -> *mut u8 {
        unsafe { self.buf.as_mut_ptr().add(self.off) }
    }
    fn guards_intact(&self) -> bool {
        self.buf[..GUARD].iter().all(|b| *b == 0xA5)
            && self.buf[GUARD + self.len..].iter().all(|b| *b == 0xA5)
    }
}

/// Render `p` with every block placed in its own buffer (allocated in reverse table order, so the host layout is
/// nothing like back-to-back), over the partition `sizes` (process-call lengths cycling through the list), and
/// return the output and whether every guard held.
fn render_placed(ee: &ExecutionEngine, table: &[BlockInfo], sizes: &[usize]) -> (Vec<u32>, bool) {
    let init_blocks =
        unsafe { ee.get_function::<InitBlocksFn>("pdlang_init_blocks") }.expect("init_blocks");
    let pr = crate::lower::abi::test_proc::PlanarProc::get(ee).expect("process");
    // Allocate each block in its own guarded buffer, in REVERSE order (and with the buffers interleaved by the
    // guards, so block i + 1 is not after block i in memory).
    let mut placed: Vec<Placed> = table.iter().map(|b| Placed::new(b.size as usize)).collect();
    let mut order: Vec<usize> = (0..table.len()).collect();
    order.reverse();
    let mut bases = vec![std::ptr::null_mut::<u8>(); table.len()];
    for i in order {
        bases[i] = placed[i].base();
    }
    // no C externals: no heap
    unsafe { init_blocks.call(bases.as_ptr(), 48000.0, std::ptr::null_mut(), 0) };
    let hot = bases[0];
    // Render the full stream over the partition, reassembled into the NBLK x BS (L, R) layout.
    let per = BS * NBLK;
    let mut l = vec![f32::NAN; per];
    let mut r = vec![f32::NAN; per];
    let maxc = *sizes.iter().max().unwrap();
    let mut chunk = vec![f32::NAN; 2 * maxc];
    let (mut pos, mut k) = (0usize, 0usize);
    while pos < per {
        let mut c = sizes[k % sizes.len()];
        k += 1;
        if c > per - pos {
            c = per - pos;
        }
        unsafe { pr.call(hot, chunk.as_mut_ptr(), c as i32) };
        l[pos..pos + c].copy_from_slice(&chunk[..c]);
        r[pos..pos + c].copy_from_slice(&chunk[c..2 * c]);
        pos += c;
    }
    let mut out = Vec::with_capacity(2 * per);
    for b in 0..NBLK {
        out.extend(l[b * BS..(b + 1) * BS].iter().map(|x| x.to_bits()));
        out.extend(r[b * BS..(b + 1) * BS].iter().map(|x| x.to_bits()));
    }
    let intact = placed.iter().all(|p| p.guards_intact());
    (out, intact)
}

/// The block-table self-check (docs/DESIGN-memory.md 2.2, 3.1).
fn check_table(table: &[BlockInfo], ctx_size: u32) {
    assert!(!table.is_empty(), "the hot block always exists");
    assert_eq!(table[0].offset, 0, "block 0 is at offset 0");
    let mut end = 0u32;
    let mut prev_ps: Option<u32> = None;
    for (i, b) in table.iter().enumerate() {
        assert_eq!(b.align, 16, "block {} aligned to 16", i);
        assert_eq!(b.size % 16, 0, "block {} size a multiple of 16", i);
        assert_eq!(b.offset, end, "block {} is back to back", i);
        end += b.size;
        if i == 0 {
            assert_eq!(unsafe { cstr(b.name) }, "hot", "block 0 is the hot block");
        } else if let Some(p) = prev_ps {
            assert!(
                b.per_sample <= p,
                "block {} per_sample {} <= previous {}",
                i,
                b.per_sample,
                p
            );
        }
        prev_ps = Some(b.per_sample);
    }
    assert_eq!(end, ctx_size, "the blocks sum to pdlang_ctx_size()");
}

unsafe fn cstr(p: *const u8) -> String {
    std::ffi::CStr::from_ptr(p as *const std::os::raw::c_char)
        .to_string_lossy()
        .into_owned()
}

/// Lay out `text` in `mode`, self-check the table, and assert the placed render equals the single-ctx render,
/// over several partitions, with every guard byte untouched.
fn check_placement(text: &str, mode: CompatMode) {
    let ctx = Context::create();
    let p = patch_of(text, mode);
    let ee = engine(&ctx, &p);
    let table = block_table(&ee);
    let sz = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size").unwrap().call() } as u32;
    check_table(&table, sz);
    let want = render_one_ctx(&ee);
    assert!(
        want.iter().any(|b| *b << 1 != 0),
        "the patch makes sound ({:?})",
        mode
    );
    // PDLANG_CTX_PARTITION's listed shapes, plus the whole block.
    for sizes in [
        vec![BS],
        vec![1, 7, 64, 480, 13],
        vec![1],
        vec![13, 1, 7],
        vec![BS * NBLK],
    ] {
        let (got, intact) = render_placed(&ee, &table, &sizes);
        assert!(intact, "guards intact ({:?}, partition {:?})", mode, sizes);
        assert_eq!(
            got, want,
            "placed render equals one-ctx render ({:?}, partition {:?})",
            mode, sizes
        );
    }
}

/// A 100 ms delay line (its ring 1 KB or more at the default max sr) read 1 ms later, fed by an osc~.
const DELAY: &str =
    "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 delwrite~ dl 100;\n\
#X obj 120 60 delread~ dl 1;\n#X obj 120 120 dac~;\n#X connect 0 0 1 0;\n#X connect 2 0 3 0;\n\
#X connect 0 0 3 1;\n";

#[test]
fn delay_blocks_placed_separately() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        check_placement(DELAY, mode);
    }
}

/// `[loadbang]` -> `[bang(` -> `tabwrite~ t` recording `phasor~ 700` into a 1000-point `table t`, read back by
/// `tabread~ t` at `[sig~ 300]`: the table's points are their own block, reached from the points block's base.
const LOOPER: &str =
    "#N canvas 0 0 1 1 10;\n#X obj 0 0 loadbang;\n#X msg 0 0 bang;\n#X obj 0 0 phasor~ 700;\n\
#X obj 0 0 tabwrite~ t;\n#X obj 0 0 table t 1000;\n#X obj 0 0 tabread~ t;\n#X obj 0 0 dac~;\n\
#X obj 0 0 sig~ 300;\n#X connect 0 0 1 0;\n#X connect 1 0 3 0;\n#X connect 2 0 3 0;\n\
#X connect 2 0 6 1;\n#X connect 7 0 5 0;\n#X connect 5 0 6 0;\n";

#[test]
fn looper_blocks_placed_separately() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        check_placement(LOOPER, mode);
    }
}

/// A run-time-queue patch: a metro into a line into an `osc~`'s frequency, the osc~ into a 50 ms delay line (a
/// block after the hot block that holds the queue).
const QUEUE: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 loadbang;\n#X obj 20 50 metro 1;\n\
#X msg 20 80 440 \\, 880 2;\n#X obj 20 110 line;\n#X obj 20 140 osc~;\n#X obj 20 200 dac~;\n\
#X obj 120 140 delwrite~ q 50;\n#X obj 120 170 delread~ q 0.5;\n\
#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n\
#X connect 4 0 5 0;\n#X connect 4 0 6 0;\n#X connect 7 0 5 1;\n";

#[test]
fn queue_blocks_placed_separately() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        check_placement(QUEUE, mode);
    }
}

/// A single-block patch (no slot of 1 KB or more): one hot block, `pdlang_init_blocks` with one base equal to
/// `pdlang_init(ctx)`, and `pdlang_block_info` reports exactly one block.
const SMALL: &str = "#N canvas 0 0 900 700 10;\n#X obj 20 20 osc~ 440;\n#X obj 20 60 dac~;\n\
#X connect 0 0 1 0;\n";

#[test]
fn single_block_patch_has_one_block() {
    for mode in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let p = patch_of(SMALL, mode);
        let ee = engine(&ctx, &p);
        let table = block_table(&ee);
        assert_eq!(table.len(), 1, "one block ({:?})", mode);
        check_placement(SMALL, mode);
    }
}

/// Two `tabwrite~`-written (split) tables, each read by a `tabplay~`: `t1` of 400 points, looped (its done
/// outlet drives its own inlet); `t2` of 300 points, stopped (a `stop` message). The larger table is written
/// first, so it is created before the smaller one; both points blocks have the same per_sample, so the table
/// orders them smallest-first, which places the larger (first-created) block LAST in the ctx. `ctx_size` must
/// then reach that block, not the last-created one: a patch with a single large block, or one whose creation
/// order already matches the exposed order, never exercises this. `check_placement` asserts the block table
/// sums to `pdlang_ctx_size()` and that the host-placed render matches the back-to-back `pdlang_init(ctx)`
/// with every guard byte untouched.
const TABPLAY_WRITTEN: &str =
    "#N canvas 0 0 1 1 10;\n#X obj 20 20 loadbang;\n#X msg 20 50 bang;\n#X msg 20 80 stop;\n\
#X obj 20 110 phasor~ 700;\n#X obj 20 140 tabwrite~ t1;\n#X obj 20 170 table t1 400;\n\
#X obj 20 200 tabplay~ t1;\n#X obj 20 230 tabwrite~ t2;\n#X obj 20 260 table t2 300;\n\
#X obj 20 290 tabplay~ t2;\n#X obj 20 320 dac~;\n#X connect 0 0 1 0;\n#X connect 1 0 4 0;\n\
#X connect 3 0 4 0;\n#X connect 1 0 7 0;\n#X connect 3 0 7 0;\n#X connect 0 0 6 0;\n\
#X connect 6 1 6 0;\n#X connect 0 0 2 0;\n#X connect 0 0 9 0;\n#X connect 2 0 9 0;\n\
#X connect 6 0 10 0;\n#X connect 9 0 10 1;\n";

#[test]
fn tabplay_written_tables_blocks_placed_separately() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        let ctx = Context::create();
        let p = patch_of(TABPLAY_WRITTEN, mode);
        let ee = engine(&ctx, &p);
        let table = block_table(&ee);
        // The hot block plus two points blocks, the larger one exposed last though it was created first.
        assert_eq!(table.len(), 3, "hot + two points blocks ({:?})", mode);
        let last = table.last().unwrap();
        assert!(
            last.size >= table[1].size,
            "the furthest block is the larger table ({:?})",
            mode
        );
        check_placement(TABPLAY_WRITTEN, mode);
    }
}

/// A 1024-point `table t` a metro writes at run time (a run-time table, the queue's `mtabs`): each 1 ms tick the
/// counter `c` drives `t b f f`, whose outlets store `0.37 c` at point `c % 1024` (`tabwrite t`) and then bang a
/// control `tabread t` of point 5 into `[sig~]` (dac~ right). With `SIGNAL`, `tabread~ t` at `[sig~ 5]` also reads
/// the table every sample (dac~ left).
fn rt_table(signal: bool) -> String {
    let reader = if signal {
        "#X obj 0 0 sig~ 5;\n#X obj 0 0 tabread~ t;\n#X connect 13 0 14 0;\n#X connect 14 0 11 0;\n"
    } else {
        ""
    };
    format!(
        "#N canvas 0 0 1 1 10;\n#X obj 0 0 table t 1024;\n#X obj 0 0 loadbang;\n#X obj 0 0 metro 1;\n\
         #X obj 0 0 f;\n#X obj 0 0 + 1;\n#X obj 0 0 t b f f;\n#X obj 0 0 % 1024;\n#X obj 0 0 * 0.37;\n\
         #X obj 0 0 tabwrite t;\n#X msg 0 0 5;\n#X obj 0 0 tabread t;\n#X obj 0 0 dac~;\n#X obj 0 0 sig~;\n\
         {reader}#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 3 1;\n\
         #X connect 3 0 5 0;\n#X connect 5 2 6 0;\n#X connect 6 0 8 1;\n#X connect 5 1 7 0;\n#X connect 7 0 8 0;\n\
         #X connect 5 0 9 0;\n#X connect 9 0 10 0;\n#X connect 10 0 12 0;\n#X connect 12 0 11 1;\n"
    )
}

/// docs/DESIGN-memory.md section 6 step B3: a run-time table of 1 KB or more is a block of its own (`table t`,
/// 4096 bytes), not words of the hot queue block; SAMPLE when a signal reader reads it, else CONTROL (per_sample 0).
/// Placed with every block in its own guarded buffer it renders as `pdlang_init(ctx)` does.
#[test]
fn rt_table_blocks_placed_separately() {
    for mode in [CompatMode::Libpd, CompatMode::Pdlang] {
        for signal in [true, false] {
            let text = rt_table(signal);
            let ctx = Context::create();
            let p = patch_of(&text, mode);
            let ee = engine(&ctx, &p);
            let table = block_table(&ee);
            let names: Vec<String> = table.iter().map(|b| unsafe { cstr(b.name) }).collect();
            // (A `table` object's init-time copy, `tab<T>_buf`, is a block of its own as before.)
            let k = names
                .iter()
                .position(|n| n == "table t")
                .unwrap_or_else(|| {
                    panic!(
                        "the run-time table is its own block ({:?}, signal {}, blocks {:?})",
                        mode, signal, names
                    )
                });
            let t = &table[k];
            assert_eq!(t.size, 4096, "1024 points ({:?})", mode);
            assert!(
                (table[0].size as usize) < 4096,
                "the hot block no longer holds the points ({:?}, hot {} bytes)",
                mode,
                table[0].size
            );
            if signal {
                assert_eq!(t.access, 0, "read by tabread~: SAMPLE ({:?})", mode);
                assert!(t.per_sample > 0, "({:?})", mode);
            } else {
                assert_eq!(t.access, 1, "read by the queue only: CONTROL ({:?})", mode);
                assert_eq!(t.per_sample, 0, "({:?})", mode);
            }
            check_placement(&text, mode);
        }
    }
}
