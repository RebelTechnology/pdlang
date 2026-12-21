//! The persistent-state ABI's slots and the control run time (static / timed / sig->ctl delivery).

use super::{
    build_queue_init, entry_alloca, freq_to_inc, freq_to_inc_pd, freq_to_inc_pd_osc, pd_osc_word,
    qwc, AddressSpace, BasicTypeEnum, Builder, Context, ControlPlan, CtlOp, FloatValue,
    FunctionValue, IntPredicate, IntValue, Linkage, Module, OscInstance, PdVd, PhasorMode,
    PointerValue, QPhase, QueueRt, Signal,
};
use pdlang_control::control::CellId;
use pdlang_front::ids::NodeId;

/// Which state ABI a graph module is emitted for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StateAbi {
    /// `pdlang_render(out, sr, bs, nblk)`: every state cell is an entry-block
    /// `alloca`, all blocks rendered in ONE call (the oracle path, unchanged).
    Render,
    /// `pdlang_ctx_size` / `pdlang_init(ctx, sr)` / `pdlang_process(ctx, out, n)` (`out[0]` / `out[1]`
    /// the channel buffers):
    /// every state cell and every k-rate init constant lives in the host-owned
    /// `ctx`; one `pdlang_process` call renders one block. See docs/STATE-ABI.md.
    Ctx,
}

/// Bytes per ctx slot. Every state cell / k-rate constant pdlang emits today is
/// an f32 or i32 (osc~/phasor~ phase + inc, filter cells + coefficients, noise~
/// LCG, s~/r~ var), so the layout is a flat array of 4-byte slots.
pub(super) const CTX_SLOT_BYTES: u64 = 4;
/// Host allocation alignment (and size granularity) of the ctx (STATE-ABI.md), and of every block in it.
const CTX_ALIGN: u64 = 16;
/// A slot of this many 4-byte words (1 KB) or more is its own block (docs/DESIGN-memory.md 2.1); every
/// smaller slot is in the hot block, block 0.
pub(super) const BLOCK_MIN_WORDS: usize = 256;
/// The 4-byte words a block's base-pointer word takes in the hot block (docs/DESIGN-memory.md 2.3, 2.2): two,
/// so one word holds a pointer on every target (4 bytes on thumbv7em / wasm32, 8 on a 64-bit native target);
/// stored and loaded with `align 4`, like the pd-mode f64 cells, so a 4-byte slot grid holds it.
const PTR_WORDS: usize = 2;

/// One ctx slot (ctx ABI): its name, pointer in `pdlang_init`, block, first word inside its block and size in
/// 4-byte words. Pointers are opaque, so its element type lives on each load / store, not here.
pub(super) struct Slot<'ctx> {
    pub(super) name: String,
    pub(super) ptr: PointerValue<'ctx>,
    pub(super) block: usize,
    pub(super) word: usize,
    pub(super) words: usize,
}

/// The ONE state allocator: every per-object state cell is created
/// through `alloc`, so the render ABI gets the historical entry-block `alloca`
/// (same type, same name => byte-identical IR) and the ctx ABI gets a slot in
/// the host-owned context.
///
/// Ctx layout (docs/DESIGN-memory.md 2.1, 2.2): a slot of [`BLOCK_MIN_WORDS`] or more is a block of its own,
/// every other slot is in the hot block (block 0) at the next 4-byte word. The hot block comes first, then
/// every other block in allocation order, each at the next 16-byte boundary and padded to a multiple of 16.
/// A hot slot's offset is final when it is allocated; a block's offset is known only once the last hot slot
/// is, so its pointer in `pdlang_init` is built with offset 0 and given its offset by [`Self::finish`].
pub(super) struct StateAlloc<'ctx> {
    /// `Some(ctx)` (the hot block's base, `blocks[0]` loaded at the top of `pdlang_init_blocks`) in the ctx ABI.
    pub(super) ctxp: Option<PointerValue<'ctx>>,
    /// Ctx ABI only: the `void *const *blocks` parameter of `pdlang_init_blocks`. Each non-hot block's base is
    /// `blocks[i]`, loaded once when the block is created and stored in its hot pointer word (2.3).
    blocks_param: std::cell::Cell<Option<PointerValue<'ctx>>>,
    /// Ctx ABI only: every slot, in allocation order.
    pub(super) slots: std::cell::RefCell<Vec<Slot<'ctx>>>,
    /// Ctx ABI only: per block, its base pointer in `pdlang_init_blocks`: block 0 is `ctxp`; block `i > 0` is
    /// `blocks[i]`, loaded when the block is created. A slot's pointer is built on its block's base.
    block_base: std::cell::RefCell<Vec<PointerValue<'ctx>>>,
    /// Ctx ABI only: per block, the hot word of its base-pointer word (block 0 has none, word unused). The
    /// process / send / queue functions load the block's base from this word; [`PTR_WORDS`] words each.
    block_ptr_word: std::cell::RefCell<Vec<usize>>,
    /// Ctx ABI only: per non-hot block (in creation order), the `&blocks[i]` GEP in `pdlang_init_blocks`. Its
    /// element index is the block's EXPOSED index (`pdlang_block_info` order, by descending `per_sample`),
    /// patched by [`Self::finish`] once every block's `per_sample` is known.
    block_elem_gep: std::cell::RefCell<Vec<PointerValue<'ctx>>>,
    /// Ctx ABI only: per block (creation order), its exposed index in the back-to-back layout and block table;
    /// `[]` until [`Self::finish`] sets it. Block 0 (hot) is always exposed index 0.
    exposed: std::cell::RefCell<Vec<usize>>,
    /// Ctx ABI only: (header slot, points slot) of each written table whose points are their own block
    /// ([`Self::alloc_tabw`]).
    tabw_split: std::cell::RefCell<Vec<(usize, usize)>>,
    /// Ctx ABI only: the blocks [`Self::alloc_own_block`] made, each with what the block table says of it.
    own_blocks: std::cell::RefCell<Vec<OwnBlock>>,
    /// Set by [`Self::finish`]: the layout is final, no slot may be added.
    finished: std::cell::Cell<bool>,
    /// Ctx ABI only: the `heap` and `heap_bytes` parameters of `pdlang_init_blocks`, the C externals heap the host
    /// gives (docs/STATE-ABI.md "C externals as units").
    heap_param: std::cell::Cell<Option<(PointerValue<'ctx>, IntValue<'ctx>)>>,
    /// The C externals heap's minimum in bytes (a multiple of 16; 0 without C externals), set by the externals'
    /// init: `pdlang_heap_size()`, and the bytes `pdlang_init(ctx, sr)` places after the last block.
    heap_bytes: std::cell::Cell<u64>,
}

/// A block whose block-table entry its maker sets ([`StateAlloc::alloc_own_block`]): its creation-order index, its
/// tool-facing name, its `per_sample` estimate and whether it is touched per message only (`PDLANG_ACCESS_CONTROL`).
#[derive(Clone, Debug)]
pub(super) struct OwnBlock {
    pub(super) block: usize,
    pub(super) label: String,
    pub(super) per_sample: u32,
    pub(super) control: bool,
}

impl<'ctx> StateAlloc<'ctx> {
    pub(super) fn new(ctxp: Option<PointerValue<'ctx>>) -> Self {
        StateAlloc {
            ctxp,
            blocks_param: std::cell::Cell::new(None),
            slots: std::cell::RefCell::new(Vec::new()),
            block_base: std::cell::RefCell::new(ctxp.into_iter().collect()),
            block_ptr_word: std::cell::RefCell::new(vec![0]),
            block_elem_gep: std::cell::RefCell::new(Vec::new()),
            exposed: std::cell::RefCell::new(Vec::new()),
            tabw_split: std::cell::RefCell::new(Vec::new()),
            own_blocks: std::cell::RefCell::new(Vec::new()),
            finished: std::cell::Cell::new(false),
            heap_param: std::cell::Cell::new(None),
            heap_bytes: std::cell::Cell::new(0),
        }
    }

    /// Ctx ABI: record the `heap` / `heap_bytes` parameters of `pdlang_init_blocks` (set by `bgm_entry`).
    pub(super) fn set_heap_param(&self, heap: PointerValue<'ctx>, bytes: IntValue<'ctx>) {
        self.heap_param.set(Some((heap, bytes)));
    }

    /// Ctx ABI: the `heap` / `heap_bytes` parameters of `pdlang_init_blocks`; `None` in the render ABI.
    pub(super) fn heap_param(&self) -> Option<(PointerValue<'ctx>, IntValue<'ctx>)> {
        self.heap_param.get()
    }

    /// Record the C externals heap's minimum, `bytes` (a multiple of 16).
    pub(super) fn set_heap_bytes(&self, bytes: u64) {
        self.heap_bytes.set(bytes);
    }

    /// The C externals heap's minimum in bytes: 0 without C externals.
    pub(super) fn heap_bytes(&self) -> u64 {
        self.heap_bytes.get()
    }

    /// Ctx ABI: record the `void *const *blocks` parameter of `pdlang_init_blocks` so each non-hot block's base
    /// can be loaded from it as the block is created (2.3). Called by `bgm_entry` right after `ctxp = blocks[0]`.
    pub(super) fn set_blocks_param(&self, blocks: PointerValue<'ctx>) {
        self.blocks_param.set(Some(blocks));
    }

    /// A pointer to one fresh 4-byte state cell of type `ty` (f32 or i32).
    pub(super) fn alloc(
        &self,
        builder: &Builder<'ctx>,
        ty: BasicTypeEnum<'ctx>,
        name: &str,
    ) -> PointerValue<'ctx> {
        match self.ctxp {
            None => entry_alloca(builder, ty, name),
            Some(c) => self.alloc_words(builder, c, ty, name, 1),
        }
    }

    /// Ctx ABI: one slot of `words` consecutive 4-byte words of element type `_ty`: its own block when it
    /// has [`BLOCK_MIN_WORDS`] or more, else at the hot block's next word.
    pub(super) fn alloc_words(
        &self,
        builder: &Builder<'ctx>,
        c: PointerValue<'ctx>,
        _ty: BasicTypeEnum<'ctx>,
        name: &str,
        words: usize,
    ) -> PointerValue<'ctx> {
        self.alloc_slot(builder, c, name, words, words < BLOCK_MIN_WORDS)
    }

    /// Ctx ABI: one slot of `words` words, in the hot block when `hot`, else its own block.
    fn alloc_slot(
        &self,
        builder: &Builder<'ctx>,
        c: PointerValue<'ctx>,
        name: &str,
        words: usize,
        hot: bool,
    ) -> PointerValue<'ctx> {
        assert!(
            !self.finished.get(),
            "ctx slot {} allocated after the layout is final",
            name
        );
        if hot {
            // The hot block (block 0): base `c` (= `ctxp` = `blocks[0]`), next free hot word.
            let word = self.hot_words();
            let p = ctx_slot_ptr(builder, c, word, name);
            self.slots.borrow_mut().push(Slot {
                name: name.to_string(),
                ptr: p,
                block: 0,
                word,
                words,
            });
            return p;
        }
        // A new non-hot block: reserve its base-pointer word in the hot block, load `blocks[i]` once as the
        // block's base, store it in that word (2.3), and build the slot on that base at word 0.
        let block = self.blocks();
        let base = self.new_block_base(builder, c, block, None);
        let p = ctx_slot_ptr(builder, base, 0, name);
        self.slots.borrow_mut().push(Slot {
            name: name.to_string(),
            ptr: p,
            block,
            word: 0,
            words,
        });
        p
    }

    /// Ctx ABI: create block `block`'s base pointer (2.3). Its [`PTR_WORDS`]-word pointer word is hot word `at`
    /// when given (a word a hot slot already holds, [`Self::alloc_block_in`]), else a new hot slot at the current
    /// free word. Loads `blocks[block]` from `blocks_param`, stores it in the pointer word (so the process /
    /// send / queue functions can load it), records it as the block's base and returns it. Render ABI never
    /// reaches here (no non-hot block: every render slot is an alloca).
    fn new_block_base(
        &self,
        builder: &Builder<'ctx>,
        c: PointerValue<'ctx>,
        block: usize,
        at: Option<usize>,
    ) -> PointerValue<'ctx> {
        let llctx = c.get_type().get_context();
        let i8ptr = llctx.ptr_type(AddressSpace::default());
        let (wp, word) = match at {
            Some(word) => (
                ctx_slot_ptr(builder, c, word, &format!("block{}_base", block)),
                word,
            ),
            None => {
                // The pointer word is a hot slot, so it lands in the hot block at the current free word.
                let word = self.hot_words();
                let wp = ctx_slot_ptr(builder, c, word, &format!("block{}_base", block));
                self.slots.borrow_mut().push(Slot {
                    name: format!("block{}_base", block),
                    ptr: wp,
                    block: 0,
                    word,
                    words: PTR_WORDS,
                });
                (wp, word)
            }
        };
        // blocks[block], loaded `align 4` (the pointer word sits on a 4-byte slot boundary).
        let blocks = self
            .blocks_param
            .get()
            .expect("pdlang_init_blocks set the blocks parameter before the first non-hot block");
        let elem = ctx_slot_ptr_elem(builder, blocks, block, i8ptr, &format!("block{}_p", block));
        let base = builder
            .build_load(i8ptr, elem, &format!("block{}_base.v", block))
            .unwrap()
            .into_pointer_value();
        base.as_instruction()
            .expect("a load")
            .set_alignment(4)
            .unwrap();
        builder
            .build_store(wp, base)
            .unwrap()
            .set_alignment(4)
            .unwrap();
        let mut bb = self.block_base.borrow_mut();
        let mut bw = self.block_ptr_word.borrow_mut();
        debug_assert_eq!(bb.len(), block, "blocks created in order");
        bb.push(base);
        bw.push(word);
        self.block_elem_gep.borrow_mut().push(elem);
        base
    }

    /// Ctx ABI: a block of its own of `words` 4-byte words whatever its size (one below [`BLOCK_MIN_WORDS`] too), for
    /// state the module does not lay out itself (the externals runtime's, `unit::ext::emit_init`). The block table
    /// names it `label` and gives it `per_sample` and the access `control` says ([`OwnBlock`]). Returns its base in
    /// `pdlang_init_blocks`.
    pub(super) fn alloc_own_block(
        &self,
        builder: &Builder<'ctx>,
        name: &str,
        words: usize,
        label: &str,
        per_sample: u32,
        control: bool,
    ) -> PointerValue<'ctx> {
        let c = self.ctxp.expect("ctx ABI");
        let p = self.alloc_slot(builder, c, name, words, false);
        let block = self.slots.borrow()[self.index_of(p)].block;
        self.own_blocks.borrow_mut().push(OwnBlock {
            block,
            label: label.to_string(),
            per_sample,
            control,
        });
        p
    }

    /// Ctx ABI: the entry [`Self::alloc_own_block`] set for creation-order block `block`, if it made it.
    pub(super) fn own_block(&self, block: usize) -> Option<OwnBlock> {
        self.own_blocks
            .borrow()
            .iter()
            .find(|b| b.block == block)
            .cloned()
    }

    /// `n` cells of type `ty` that stay in the hot block whatever their size (the queue block, `q_state`,
    /// until it is split): as [`Self::alloc_array`] otherwise.
    pub(super) fn alloc_hot_array(
        &self,
        builder: &Builder<'ctx>,
        ty: inkwell::types::IntType<'ctx>,
        name: &str,
        n: usize,
    ) -> PointerValue<'ctx> {
        match self.ctxp {
            None => entry_alloca(builder, ty.array_type(n as u32), name),
            Some(c) => self.alloc_slot(builder, c, name, n, true),
        }
    }

    /// Ctx ABI: a run-time table's points, `n` words that are a block of their own (whatever `n`: the caller
    /// moves only tables of [`BLOCK_MIN_WORDS`] or more), whose base-pointer word is word `ptr` of the hot slot
    /// `owner` (the queue block, which reserves it, so the queue functions reach the table through their block
    /// pointer). Returns the points' pointer in `pdlang_init_blocks`.
    pub(super) fn alloc_block_in(
        &self,
        builder: &Builder<'ctx>,
        name: &str,
        n: usize,
        owner: PointerValue<'ctx>,
        ptr: usize,
    ) -> PointerValue<'ctx> {
        let c = self.ctxp.expect("ctx ABI");
        assert!(
            !self.finished.get(),
            "ctx slot {} allocated after the layout is final",
            name
        );
        let at = {
            let s = &self.slots.borrow()[self.index_of(owner)];
            assert!(
                s.block == 0 && ptr + PTR_WORDS <= s.words,
                "the pointer word is inside the hot owner"
            );
            s.word + ptr
        };
        let block = self.blocks();
        let base = self.new_block_base(builder, c, block, Some(at));
        let p = ctx_slot_ptr(builder, base, 0, name);
        self.slots.borrow_mut().push(Slot {
            name: name.to_string(),
            ptr: p,
            block,
            word: 0,
            words: n,
        });
        p
    }

    /// Ctx ABI: a written table's slot `name` (eval/tabsig.rs `TABW_*`) of `n` points: (header, points).
    /// With fewer than [`BLOCK_MIN_WORDS`] points it is one hot slot of `TABW_BUF + n` words and `points` is
    /// `None`; else its `TABW_BUF`-word header is a hot slot and its points are their own block, the slot
    /// `<name>_pts` (see [`Self::tabw_pts`]).
    pub(super) fn alloc_tabw(
        &self,
        builder: &Builder<'ctx>,
        c: PointerValue<'ctx>,
        name: &str,
        n: usize,
    ) -> (PointerValue<'ctx>, Option<PointerValue<'ctx>>) {
        use super::eval::tabsig::TABW_BUF;
        if n < BLOCK_MIN_WORDS {
            return (self.alloc_slot(builder, c, name, TABW_BUF + n, true), None);
        }
        let h = self.alloc_slot(builder, c, name, TABW_BUF, true);
        let p = self.alloc_slot(builder, c, &format!("{}_pts", name), n, false);
        let (hi, pi) = (self.index_of(h), self.index_of(p));
        self.tabw_split.borrow_mut().push((hi, pi));
        (h, Some(p))
    }

    /// Ctx ABI: a written table header `hdr`'s points slot pointer in `pdlang_init_blocks` when the points are
    /// their own block ([`Self::alloc_tabw`]), else `None` (the points follow the header). In `pdlang_process`
    /// the caller remaps it to the points block's base, which a point is then addressed from (B2).
    pub(super) fn tabw_pts_ptr(&self, hdr: PointerValue<'ctx>) -> Option<PointerValue<'ctx>> {
        let hi = self.index_of(hdr);
        self.tabw_split
            .borrow()
            .iter()
            .find(|(h, _)| *h == hi)
            .map(|(_, p)| self.slots.borrow()[*p].ptr)
    }

    /// Ctx ABI, once the layout is final: the word index, from the base a point is addressed from
    /// ([`Self::tabw_pts_ptr`]: the points block's base when they are their own block, else the header `hdr`),
    /// of a written table's first point: 0 when the points are their own block (B2: the base is the points
    /// block, so a point is at `base + index`), `TABW_BUF` when they follow the header in one slot.
    pub(super) fn tabw_pts(&self, hdr: PointerValue<'ctx>) -> u64 {
        if self.tabw_pts_ptr(hdr).is_some() {
            0
        } else {
            super::eval::tabsig::TABW_BUF as u64
        }
    }

    /// Ctx ABI: the number of blocks so far (the hot block counts from the start).
    pub(super) fn blocks(&self) -> usize {
        // Blocks are numbered in allocation order, so the last non-hot slot holds the highest.
        1 + self
            .slots
            .borrow()
            .iter()
            .rev()
            .find(|s| s.block != 0)
            .map_or(0, |s| s.block)
    }

    /// Ctx ABI: the 4-byte words allocated so far in the hot block.
    fn hot_words(&self) -> usize {
        self.slots
            .borrow()
            .iter()
            .filter(|s| s.block == 0)
            .map(|s| s.words)
            .sum()
    }

    /// Ctx ABI: (byte offset, bytes) of each block, indexed by CREATION order, with offsets assigned in the
    /// back-to-back EXPOSED layout (block-table order; [`Self::finish`] sets the order, allocation order until
    /// then). Each block starts at the end of the one before it in exposed order and is a multiple of
    /// [`CTX_ALIGN`] bytes (the hot block may be empty). The hot block is exposed index 0, so its offset is 0.
    pub(super) fn block_layout(&self) -> Vec<(u64, u64)> {
        let n = self.blocks();
        let mut words = vec![0usize; n];
        for s in self.slots.borrow().iter() {
            words[s.block] += s.words;
        }
        let size = |w: usize| (w as u64 * CTX_SLOT_BYTES).div_ceil(CTX_ALIGN) * CTX_ALIGN;
        // Creation order until `finish`; exposed order after it.
        let order: Vec<usize> = {
            let e = self.exposed.borrow();
            if e.is_empty() {
                (0..n).collect()
            } else {
                // `e[internal]` = exposed index; invert to exposed -> internal.
                let mut inv = vec![0usize; n];
                for (internal, &exp) in e.iter().enumerate() {
                    inv[exp] = internal;
                }
                inv
            }
        };
        let mut out = vec![(0u64, 0u64); n];
        let mut off = 0;
        for internal in order {
            let s = size(words[internal]);
            out[internal] = (off, s);
            off += s;
        }
        out
    }

    /// Ctx ABI: block-table order (exposed index -> creation-order block id), set by [`Self::finish`]. The hot
    /// block is exposed index 0. Before `finish`, creation order.
    pub(super) fn exposed_order(&self) -> Vec<usize> {
        let n = self.blocks();
        let e = self.exposed.borrow();
        if e.is_empty() {
            return (0..n).collect();
        }
        let mut inv = vec![0usize; n];
        for (internal, &exp) in e.iter().enumerate() {
            inv[exp] = internal;
        }
        inv
    }

    /// Ctx ABI: the hot word of each block's base-pointer word (2.3), block order; block 0 (hot) has no
    /// pointer word (its entry, word 0, is unused). The process / send / queue functions load block `i`'s base
    /// from `ctx + 4 * block_ptr_words()[i]`; `pdlang_init_blocks` stored it there.
    pub(super) fn block_ptr_words(&self) -> Vec<usize> {
        self.block_ptr_word.borrow().clone()
    }

    /// Ctx ABI: the byte offset in the ctx of every slot, slot order (its block's offset plus its place in
    /// the block). Used by the layout tests' `record`.
    #[cfg(test)]
    pub(super) fn slot_byte_offs(&self) -> Vec<u64> {
        let lay = self.block_layout();
        self.slots
            .borrow()
            .iter()
            .map(|s| lay[s.block].0 + s.word as u64 * CTX_SLOT_BYTES)
            .collect()
    }

    /// Ctx ABI: the byte offset in the ctx of slot `i`.
    pub(super) fn slot_byte_off(&self, i: usize) -> u64 {
        let s = &self.slots.borrow()[i];
        self.block_layout()[s.block].0 + s.word as u64 * CTX_SLOT_BYTES
    }

    /// Ctx ABI: the layout is final (no slot is allocated after this): every non-hot slot's pointer in
    /// Ctx ABI: the layout is final (no slot is allocated after this). `per_sample[i]` is the estimated 4-byte
    /// accesses per sample of creation-order block `i` (the hot block's is its cell count), used to order the
    /// block table (docs/DESIGN-memory.md 2.2, 3.1): the hot block is exposed index 0, every other block
    /// follows by descending `per_sample`, ties smallest-first (then creation order). Patches each non-hot
    /// block's `blocks[i]` GEP in `pdlang_init_blocks` to its exposed index, and records the order for
    /// [`Self::block_layout`] / [`Self::exposed_order`]. Every slot's pointer is already built on its block's
    /// base (the hot block's `ctxp`, or `blocks[i]` loaded when the block was created), so no slot pointer is
    /// patched. A render module (no block) never calls this.
    pub(super) fn finish(&self, per_sample: &[u32]) {
        self.finished.set(true);
        let n = self.blocks();
        assert_eq!(per_sample.len(), n, "one per_sample per block");
        // Bytes per creation-order block (for the smallest-first tie-break).
        let mut words = vec![0usize; n];
        for s in self.slots.borrow().iter() {
            words[s.block] += s.words;
        }
        // Non-hot blocks sorted by (descending per_sample, ascending size, ascending creation id).
        let mut rest: Vec<usize> = (1..n).collect();
        rest.sort_by(|&a, &b| {
            per_sample[b]
                .cmp(&per_sample[a])
                .then(words[a].cmp(&words[b]))
                .then(a.cmp(&b))
        });
        // exposed[creation id] = exposed index. The hot block is 0.
        let mut exposed = vec![0usize; n];
        for (pos, &internal) in rest.iter().enumerate() {
            exposed[internal] = pos + 1;
        }
        // Patch each non-hot block's blocks[i] GEP element index to its exposed index.
        let i32t = self
            .ctxp
            .expect("ctx ABI")
            .get_type()
            .get_context()
            .i32_type();
        for (k, gep) in self.block_elem_gep.borrow().iter().enumerate() {
            let internal = k + 1; // block_elem_gep[k] is block k + 1 (creation order)
            let gi = gep.as_instruction().expect("a GEP instruction");
            let idx = i32t.const_int(exposed[internal] as u64, false);
            assert!(
                gi.set_operand(1, idx),
                "the blocks[i] GEP has an index operand"
            );
        }
        *self.exposed.borrow_mut() = exposed;
        #[cfg(test)]
        {
            let lay = self.block_layout();
            layout_tests::record(self, &lay);
        }
    }

    /// A pointer to `n` consecutive 4-byte cells of type `ty` (e.g. the
    /// control schedule's `sts` / `ord` tables): an entry-block `[n x ty]`
    /// alloca in the render ABI, one `n`-word slot in the ctx ABI.
    pub(super) fn alloc_array(
        &self,
        builder: &Builder<'ctx>,
        ty: inkwell::types::IntType<'ctx>,
        name: &str,
        n: usize,
    ) -> PointerValue<'ctx> {
        match self.ctxp {
            None => entry_alloca(builder, ty.array_type(n as u32), name),
            Some(c) => self.alloc_words(builder, c, ty.into(), name, n),
        }
    }

    /// pd mode, docs/STATE-ABI.md "pd mode": one f64 cell: an entry-block `alloca double` in the
    /// render ABI, one slot of two 4-byte words in the ctx ABI (4-byte aligned: every access to it is
    /// emitted with `align 4`, see [`load_f64`] / [`store_f64`]).
    pub(super) fn alloc_f64(&self, builder: &Builder<'ctx>, name: &str) -> PointerValue<'ctx> {
        let f64t = builder.get_insert_block().unwrap().get_context().f64_type();
        match self.ctxp {
            None => entry_alloca(builder, f64t, name),
            Some(c) => self.alloc_words(builder, c, f64t.into(), name, 2),
        }
    }

    /// Ctx ABI: the slot index of a pointer this allocator returned in pdlang_init.
    pub(super) fn index_of(&self, p: PointerValue<'ctx>) -> usize {
        self.slots
            .borrow()
            .iter()
            .position(|s| s.ptr == p)
            .expect("pointer was allocated by this StateAlloc")
    }

    /// Ctx ABI: the pointer, in a function whose `pctx` is the ctx (the hot block's base), of the slot `p`
    /// (a pointer this allocator returned in pdlang_init): built as `pdlang_process` builds it, on its block's
    /// base, which block `i > 0` loads from its hot pointer word.
    pub(super) fn slot_ptr_from_ctx(
        &self,
        builder: &Builder<'ctx>,
        pctx: PointerValue<'ctx>,
        p: PointerValue<'ctx>,
        name: &str,
    ) -> PointerValue<'ctx> {
        let (block, word) = {
            let s = &self.slots.borrow()[self.index_of(p)];
            (s.block, s.word)
        };
        let base = if block == 0 {
            pctx
        } else {
            let w = self.block_ptr_words()[block];
            let wp = ctx_slot_ptr(builder, pctx, w, &format!("{}.blk", name));
            let ptrt = pctx.get_type();
            let v = builder
                .build_load(ptrt, wp, &format!("{}.blkv", name))
                .unwrap()
                .into_pointer_value();
            v.as_instruction().unwrap().set_alignment(4).unwrap();
            v
        };
        ctx_slot_ptr(builder, base, word, name)
    }

    /// Ctx ABI: bytes the host must allocate: the blocks ([`Self::blocks_size`]), then the C externals heap's
    /// minimum ([`Self::heap_bytes`]), which `pdlang_init(ctx, sr)` places at `ctx + blocks_size()`.
    pub(super) fn ctx_size(&self) -> u64 {
        self.blocks_size() + self.heap_bytes()
    }

    /// Ctx ABI: the end of the furthest-reaching block (whole 16-byte units, at least one).
    pub(super) fn blocks_size(&self) -> u64 {
        // `block_layout` is indexed by creation order; offsets are assigned in exposed order, so the last
        // creation-order entry is not the highest-addressed block. Take the end of whichever block reaches
        // furthest.
        let end = self
            .block_layout()
            .iter()
            .map(|(o, s)| o + s)
            .max()
            .unwrap_or(0);
        end.max(CTX_ALIGN)
    }
}

/// `&blocks[idx]` — element `idx` of a `void *const *` (an `i8**`), for `pdlang_init_blocks` to load block
/// `idx`'s base. The GEP strides by the target's pointer size (opaque pointers: the element type `elem` on
/// the GEP, the load type on the load).
pub(super) fn ctx_slot_ptr_elem<'ctx>(
    builder: &Builder<'ctx>,
    blocks: PointerValue<'ctx>,
    idx: usize,
    elem: inkwell::types::PointerType<'ctx>,
    name: &str,
) -> PointerValue<'ctx> {
    let llctx = blocks.get_type().get_context();
    let off = llctx.i32_type().const_int(idx as u64, false);
    // SAFETY: the host passes a `blocks` array with one entry per block (pdlang_block_info count).
    unsafe { builder.build_in_bounds_gep(elem, blocks, &[off], name) }.unwrap()
}

/// `ctx + idx * 4` (an i8 GEP) — slot `idx` of the ctx. Pointers are opaque
/// (LLVM >= 15), so the slot's element type lives on each load/store, not here.
pub(super) fn ctx_slot_ptr<'ctx>(
    builder: &Builder<'ctx>,
    ctxp: PointerValue<'ctx>,
    idx: usize,
    name: &str,
) -> PointerValue<'ctx> {
    let llctx = ctxp.get_type().get_context();
    let off = llctx
        .i32_type()
        .const_int(idx as u64 * CTX_SLOT_BYTES, false);
    // SAFETY: `off` is within the host-allocated ctx (pdlang_ctx_size covers it).
    unsafe { builder.build_in_bounds_gep(llctx.i8_type(), ctxp, &[off], name) }.unwrap()
}

/// Delay-line handles for the per-sample body. Empty for every patch
/// without a reached `delread~`.
#[derive(Default)]
pub(super) struct DelayRt<'ctx> {
    /// Per used table (first-use order): (write head `w`, buffer base, `size`).
    pub(super) tables: Vec<(PointerValue<'ctx>, PointerValue<'ctx>, IntValue<'ctx>)>,
    /// Per used reader (first-encounter order): (read head `r`, table index,
    /// read-before-write, delread~ node index).
    pub(super) readers: Vec<(PointerValue<'ctx>, usize, bool, usize)>,
    /// Per used reader (`readers` order): `Some` for a pd-mode reader the run-time queue drives
    /// (`PdRead::queued`), whose head [`super::delay::pd_delread_apply`] re-seeks at a tick start.
    pub(super) pd_qrd: Vec<Option<super::delay::PdRead>>,
    /// Per used table: the resolved signal feeding its `delwrite~` (`None` for
    /// a bare vd~ table, never written).
    pub(super) inputs: Vec<Option<Signal>>,
    /// Per used table (`tables` order; empty without a `switch~`): `Some(flag)` for a line whose `delwrite~` is inside
    /// a switched sub-patch canvas, the hidden `sig~` node of that canvas (`switch::delay_gates`): the write and every
    /// read of the line, with their heads' steps, run only while the flag is on.
    pub(super) gates: Vec<Option<usize>>,
    /// vd~. Per used table (empty without vd~): `Some((table head
    /// cell, SZ, SZ - 1))` when a vd~ reads the table.
    #[allow(clippy::type_complexity)]
    pub(super) vt: Vec<Option<(PointerValue<'ctx>, FloatValue<'ctx>, FloatValue<'ctx>)>>,
    /// `(float) sr / 1000.0f` for vd~ and for an hvcc-mode `delread~` whose delay time the queue sets
    /// (`DelayReader::hv_queued`, `delay::hv_delread_apply`); `None` without either.
    pub(super) s1k: Option<FloatValue<'ctx>>,
    /// Per used vd~ (first-encounter order): its table index.
    pub(super) vds: Vec<usize>,
    /// Per used table (the index `tables` uses), its index in `DelayPlan::tables`
    /// (read only by the hvcc-order emission, `DelayPlan::hv_seq`).
    pub(super) plan_tables: Vec<usize>,
    /// Per used vd~ (`vds` order), `Some` for Pd's `sigvd_perform` (a pd-mode table).
    pub(super) pd_vd: Vec<Option<PdVd>>,
    /// Per used table (empty without a pd-mode vd~), `Some((float) ((S - 1) - n))` when a pd-mode vd~ reads
    /// it (`S` the ring size, `c_n + 2`, `pd_size_ir`; `n` the line's block), which `pd_vd_ir` takes down by
    /// `PD_RING_EXTRA - 1` to Pd's `limit = c_n - n`. A table with `Some` here keeps its ring after `PD_VD_GUARD`
    /// guard words (`delay.rs` `pd_ring_base`).
    pub(super) pd_lim: Vec<Option<FloatValue<'ctx>>>,
    /// Per used table (empty without a pd-mode vd~): the block length its objects run at, 64 or `N` of a canvas
    /// below one tick (`DelayTable::bs`).
    pub(super) pd_bs: Vec<u32>,
    /// Pd's `x_sr` = `(t_float) (sr * 0.001)` (double product), with a pd-mode vd~ or a queue-driven
    /// pd-mode delread~.
    pub(super) pd_srv: Option<FloatValue<'ctx>>,
    /// The sample's index in Pd's 64-sample tick (0 at the first sample), with a pd-mode vd~.
    pub(super) pd_tick: Option<PointerValue<'ctx>>,
    /// A cut tick (`lower/unit.rs`): per used vd~ (`vds` order), true when a segment before the last evaluates it,
    /// before any of the tick's delay writes (its read is offset by the sample's place in the tick, [`PdVdInst::ahead`]).
    /// Empty for every other patch.
    pub(super) vd_early: Vec<bool>,
    /// pd modes: per interned block ring (`SendRecvPlan::blocks` order) its 64-word
    /// buffer; empty without a previous-block `r~` / `catch~` read.
    pub(super) blk_bufs: Vec<PointerValue<'ctx>>,
    /// The rings' shared index (0..63, the sample's place in Pd's 64-sample tick); `None` without rings.
    pub(super) blk_tick: Option<PointerValue<'ctx>>,
    /// A patch with block units (`lower/unit.rs`): each unit's input vectors (`unit<K>_in<E>`) and output vectors
    /// (`unit<K>_out<P>`), 64 words each, and the taps (`tap<K>`) a cut tick's segments hand each other.
    pub(super) unit_in: Vec<PointerValue<'ctx>>,
    pub(super) unit_out: Vec<PointerValue<'ctx>>,
    pub(super) taps: Vec<PointerValue<'ctx>>,
    /// The ring state of each reblocked canvas (`lower/unit/region.rs`), in the order of the plan's region units.
    pub(super) regions: Vec<super::unit::region::RegionRt<'ctx>>,
    /// A patch with block units: the staging that lets `pdlang_process` take any `n` (`lower/unit.rs`
    /// [`super::unit::Stage`]); `None` for every other patch.
    pub(super) stage: Option<super::unit::Stage<'ctx>>,
}

/// What one `vd~` needs in the per-sample body: its table's buffer,
/// remote head cell and k-rate constants.
#[derive(Clone, Copy)]
pub(super) struct VdInst<'ctx> {
    pub(super) buf: PointerValue<'ctx>,
    pub(super) th: PointerValue<'ctx>,
    pub(super) sz: FloatValue<'ctx>,
    pub(super) szm1: FloatValue<'ctx>,
    pub(super) s1k: FloatValue<'ctx>,
    /// Pd's `sigvd_perform` (then `th` / `sz` / `szm1` / `s1k` are unused placeholders).
    pub(super) pd: Option<PdVdInst<'ctx>>,
}

/// A pd-mode vd~'s handles in the per-sample body.
#[derive(Clone, Copy)]
pub(super) struct PdVdInst<'ctx> {
    /// The table's write head cell (the ring index of the next write).
    pub(super) w: PointerValue<'ctx>,
    /// The ring size `S` (`c_n + 2`, `delay.rs` `PD_RING_EXTRA`); the ring starts `PD_VD_GUARD` words into the buffer.
    pub(super) size: IntValue<'ctx>,
    pub(super) srv: FloatValue<'ctx>,
    pub(super) limit: FloatValue<'ctx>,
    /// This sample's place in the tick.
    pub(super) tick: PdTick<'ctx>,
    pub(super) mode: PdVd,
    /// The block length the vd~ runs at: 64, or the `N` of a canvas below one tick (its sample index in the block is
    /// `tick mod N`).
    pub(super) bs: u32,
    /// The vd~ is read in a cut tick's segment before the last, where the write head `w` still stands at the tick's
    /// start: its read adds the sample's place in the tick to `w`, and no write of this sample has happened.
    pub(super) ahead: bool,
}

/// A pd-mode vd~'s place in Pd's 64-sample tick, as the sample loop knows it.
#[derive(Clone, Copy)]
pub(super) enum PdTick<'ctx> {
    /// The sample's index `t` in the tick (0..=63): the tick cell's value, or a cut tick's loop counter.
    Index(IntValue<'ctx>),
    /// `fn = 63 - t` itself, the sample loop's down counter off a cut tick (`abi.rs` `emit_block_loop`, `vd_slot`).
    Down(IntValue<'ctx>),
}

impl<'ctx> DelayRt<'ctx> {
    /// The per-vd~ handles, in `Signal::VdRead` index order. `tick`: this sample's place in the tick (with a pd-mode
    /// vd~); `early`: the loop is a cut tick's segment before the last.
    pub(super) fn vd_insts(&self, tick: Option<PdTick<'ctx>>, early: bool) -> Vec<VdInst<'ctx>> {
        self.vds
            .iter()
            .enumerate()
            .map(|(k, ti)| {
                if let Some(Some(mode)) = self.pd_vd.get(k) {
                    let srv = self.pd_srv.expect("pd vd~ srv");
                    let limit = self.pd_lim[*ti].expect("pd vd~ limit");
                    return VdInst {
                        buf: self.tables[*ti].1,
                        th: self.tables[*ti].0,
                        sz: limit,
                        szm1: limit,
                        s1k: srv,
                        pd: Some(PdVdInst {
                            w: self.tables[*ti].0,
                            size: self.tables[*ti].2,
                            srv,
                            limit,
                            tick: tick.expect("pd vd~ tick"),
                            mode: *mode,
                            bs: self.pd_bs.get(*ti).copied().unwrap_or(64),
                            ahead: early && self.vd_early.get(k).copied().unwrap_or(false),
                        }),
                    };
                }
                let (th, sz, szm1) = self.vt[*ti].expect("vd~ table has vd state");
                VdInst {
                    buf: self.tables[*ti].1,
                    th,
                    sz,
                    szm1,
                    s1k: self.s1k.expect("vd~ s1k"),
                    pd: None,
                }
            })
            .collect()
    }
}

/// One control-schedule state update, resolved to cells (see `pdlang_control::control::CtlOp` for hvcc's semantics). `k` indexes `CtlRt::k`, the
/// sr-dependent i32 constants computed once by init.
#[derive(Clone, Copy, Debug)]
pub(super) enum RtOp<'ctx> {
    Ramp {
        line: usize,
        v: f32,
        k: usize,
    },
    Jump {
        line: usize,
        v: f32,
    },
    Stop {
        line: usize,
    },
    Freq {
        kph: usize,
        k: usize,
    },
    Phase {
        slot: usize,
        u: u32,
    },
    /// A message-driven osc~'s increment (`kosc` index).
    OscFreq {
        kosc: usize,
        k: usize,
        /// On a pd-mode slot, the `k` index of the step's low 11 bits
        /// (Pd's 2^-43-cycle grid, kernels.rs `PD_OSC_WORDS` word 2); `None` in hvcc mode.
        lo: Option<usize>,
    },
    /// A message-driven sig~'s value (`sigs` index).
    Sig {
        sig: usize,
        v: f32,
    },
    /// `pdlang_host_print(ctx, label, ts, atoms, n)` (docs/STATE-ABI.md).
    Print {
        f: FunctionValue<'ctx>,
        ctxp: PointerValue<'ctx>,
        label: PointerValue<'ctx>,
        atoms: PointerValue<'ctx>,
        n: u32,
    },
}

/// The static loadbang event schedule at run time (docs/DESIGN-control.md section 4; docs/STATE-ABI.md). `None` for every patch
/// without control (byte-identical IR).
pub(super) struct CtlRt<'ctx> {
    /// Absolute sample counter (u32, wraps like hvcc's timestamps).
    pub(super) now: PointerValue<'ctx>,
    /// Next undelivered dispatch rank.
    pub(super) ev: PointerValue<'ctx>,
    /// Per rank: the dispatch timestamp (`[ndisp x i32]`).
    pub(super) sts: PointerValue<'ctx>,
    /// Per rank: the dispatch index (`[ndisp x i32]`).
    pub(super) ord: PointerValue<'ctx>,
    pub(super) ndisp: usize,
    /// Per dispatch index: its updates in order (empty for a dispatch of a [`DispGroup`]).
    pub(super) disp_ops: Vec<Vec<RtOp<'ctx>>>,
    /// The sets of same-shaped dispatches that share one dispatch case (pd modes only; `None` in hvcc mode and
    /// on every plan without such a set, so their IR is unchanged).
    pub(super) groups: Option<DispGroups<'ctx>>,
    /// The sample rate (f64) a group case computes its rate-dependent words from (`Some` only when one does): the
    /// init parameter in the render ABI, its ctx slot's value in `pdlang_process`.
    pub(super) grp_sr: Option<FloatValue<'ctx>>,
    /// Per dispatch index: the i32 cell holding the sample its prints report (set at init, [`dispatch_print_ts`]);
    /// `Some` only for a dispatch with a print (libpd / pdlang mode), so every other plan's IR is unchanged.
    pub(super) disp_pts: Vec<Option<PointerValue<'ctx>>>,
    /// Per `line~` (file order): (node, [n, x, m, t] cells). In pd mode (`pd` is `Some`) the four
    /// cells are Pd's ticksleft, value, inc, target (`pdlang_control::control::PdLine`).
    pub(super) lines: Vec<(NodeId, [PointerValue<'ctx>; 4])>,
    /// Rule L: per `line~`, pd mode only, the three more cells
    /// [biginc, f, retarget (i32 nticks, 0 = none)]; empty in hvcc mode (unchanged IR).
    pub(super) line_pd: Vec<[PointerValue<'ctx>; 3]>,
    /// Per message-driven `phasor~`: (node, phase slot, increment cell).
    pub(super) kph: Vec<(NodeId, usize, PointerValue<'ctx>)>,
    /// Per message-driven `osc~`: (node, phase slot, increment cell).
    pub(super) kosc: Vec<(NodeId, usize, PointerValue<'ctx>)>,
    /// Per message-driven `sig~`: (node, f32 value cell).
    pub(super) sigs: Vec<(NodeId, PointerValue<'ctx>)>,
    /// Per `line~` or `vline~` inside a `switch~` canvas (the static schedule's or the queue's): (its node, the canvas's
    /// flag, the hidden `sig~` node, `switch::switched_line`). The block loop steps such a box only while the flag is
    /// non-zero. Then, per `switch~` canvas nested in another: (its flag node, the flag of the switched canvas right
    /// around it, `switch::nest_gates`), so a nested flag is on only while each flag around it is (`abi.rs`
    /// `switch_flag_on`). Empty for every other patch (unchanged IR).
    pub(super) line_gates: Vec<(NodeId, NodeId)>,
    /// Per message-driven `osc~` or `phasor~` inside a `switch~` canvas (in `kph`, `kosc` or the queue's
    /// `inc_words` / `phasor_words`): (its node, the canvas's flag, `switch::switched_osc`). The block loop steps its
    /// phase only while the flag is on (`abi.rs` `switch_flag_on`). Empty for every other patch (unchanged IR).
    pub(super) osc_gates: Vec<(NodeId, NodeId)>,
    /// The sr-dependent i32 constants (line~ ramp lengths, phasor~ increments).
    pub(super) k: Vec<IntValue<'ctx>>,
    /// The timed print-event table (docs/STATE-ABI.md 4m-4q); `None`
    /// on every static-schedule patch (unchanged IR).
    pub(super) timed: Option<TimedRt<'ctx>>,
    /// The run-time control queue (docs/STATE-ABI.md 4r); `None` on every
    /// patch without a queue plan (unchanged IR).
    pub(super) queue: Option<QueueRt<'ctx>>,
    /// Per queue-driven pd-mode `vline~` (`QueuePlan::vline_cells`): (node, word of its first cell in the queue
    /// block, segment cap); `emit_block_loop` runs its perform each sample (eval/vline.rs).
    pub(super) vlines: Vec<(NodeId, usize, u32)>,
    /// `-fcompat=libpd`'s tick delivery of the static schedule
    /// (`ControlPlan::pd_ticks`). Then `sts` is a private constant `[ndisp x double]` of Pd times and
    /// `ord` a private constant `[ndisp x i32]` (globals, not state). `None`: hvcc mode (unchanged IR).
    pub(super) pd: Option<PdTickRt<'ctx>>,
    /// The patch's compatibility mode, which picks `emit_block_loop`'s loop (the block
    /// loop in libpd and pdlang mode, the per-sample loop in hvcc mode). Not read by any other lowering.
    pub(super) mode: pdlang_front::pdparse::CompatMode,
}

/// Pd's scheduler state in pd mode (docs/DESIGN-pd-ticks.md section 3): the end of the
/// current tick `A` and the tick length `TPT`, both f64 in Pd time units.
#[derive(Clone, Copy)]
pub(super) struct PdTickRt<'ctx> {
    pub(super) a: PointerValue<'ctx>,
    pub(super) tpt: PointerValue<'ctx>,
}

/// The shortest run of same-shaped dispatches that shares one dispatch case ([`DispGroup`]); a shorter run keeps
/// one case per dispatch.
pub(super) const DISP_GROUP_MIN: usize = 8;

#[cfg(test)]
thread_local! {
    /// A unit test's group minimum in place of [`DISP_GROUP_MIN`] (`usize::MAX`: every dispatch its own case).
    pub(super) static DISP_GROUP_MIN_TEST: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

/// [`DISP_GROUP_MIN`], or a unit test's override.
fn disp_group_min() -> usize {
    #[cfg(test)]
    if let Some(m) = DISP_GROUP_MIN_TEST.with(|c| c.get()) {
        return m;
    }
    DISP_GROUP_MIN
}

/// One update of a dispatch group's case, the [`RtOp`] it stands for with its per-dispatch constants taken from
/// the group's tables ([`DispGroup::cols`], one column per constant, in op order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GroupOp {
    /// A pd-mode `line~` ramp: two columns, the target and the ramp time (ms), Pd's nticks computed at dispatch.
    Ramp { line: usize },
    /// A pd-mode `line~` jump: one column, the value.
    Jump { line: usize },
    /// A pd-mode `line~` stop: no column.
    Stop { line: usize },
    /// A pd-mode `phasor~`'s frequency: one column, its increment computed at dispatch.
    Freq { kph: usize },
    /// A pd-mode message-driven `osc~`'s frequency: one column, its (inc, steplo) computed at dispatch.
    OscFreq { kosc: usize },
    /// A message-driven `sig~`'s value: one column.
    Sig { sig: usize },
    /// A phase message: one i32 column, the phase bits.
    Phase { slot: usize },
}

/// One per-dispatch constant of a [`GroupOp`]: a float (a frequency, value or ramp time) or a phase's bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum GroupConst {
    F(f32),
    U(u32),
}

/// The update targets a dispatch's [`CtlOp`]s resolve to, as `build_ctl_rt`'s cells index them: the `line~`
/// nodes (file order), the message-driven `phasor~` and `osc~` nodes (each with its slot's pd flag), the
/// message-driven `sig~` nodes and the oscillator slots' nodes.
pub(super) struct GroupTargets {
    pub(super) lines: Vec<NodeId>,
    pub(super) kph: Vec<(NodeId, bool)>,
    pub(super) kosc: Vec<(NodeId, bool)>,
    pub(super) sigs: Vec<NodeId>,
    pub(super) slots: Vec<NodeId>,
}

/// A pd-mode dispatch's updates as a group shape and its constants, the updates `build_ctl_rt`'s `conv` makes
/// of them (an update of an unreached target dropped); `None` when the dispatch keeps a case of its own: it
/// prints (its print reports its own sample), drives a non-pd oscillator slot, or names a `line~` with no cells.
pub(super) fn group_shape(
    ops: &[CtlOp],
    t: &GroupTargets,
) -> Option<(Vec<GroupOp>, Vec<GroupConst>)> {
    let mut shape = Vec::new();
    let mut c = Vec::new();
    let line_of = |node: usize| {
        t.lines
            .iter()
            .position(|n| *n == NodeId::from_untyped(node))
    };
    for op in ops {
        match *op {
            CtlOp::Print { .. } => return None,
            CtlOp::LineRamp { node, v, ms } => {
                let line = line_of(node)?;
                if pdlang_control::control::pd_line_is_ramp(ms) {
                    shape.push(GroupOp::Ramp { line });
                    c.extend([GroupConst::F(v), GroupConst::F(ms)]);
                } else {
                    shape.push(GroupOp::Jump { line });
                    c.push(GroupConst::F(v));
                }
            }
            CtlOp::LineJump { node, v } => {
                shape.push(GroupOp::Jump {
                    line: line_of(node)?,
                });
                c.push(GroupConst::F(v));
            }
            CtlOp::LineStop { node } => shape.push(GroupOp::Stop {
                line: line_of(node)?,
            }),
            CtlOp::PhasorFreq { node, f } => {
                if let Some(i) = t.kph.iter().position(|x| x.0 == NodeId::from_untyped(node)) {
                    if !t.kph[i].1 {
                        return None;
                    }
                    shape.push(GroupOp::Freq { kph: i });
                    c.push(GroupConst::F(f));
                } else if let Some(i) = t
                    .kosc
                    .iter()
                    .position(|x| x.0 == NodeId::from_untyped(node))
                {
                    if !t.kosc[i].1 {
                        return None;
                    }
                    shape.push(GroupOp::OscFreq { kosc: i });
                    c.push(GroupConst::F(f));
                }
            }
            CtlOp::SigSet { node, v } => {
                if let Some(sig) = t.sigs.iter().position(|n| *n == NodeId::from_untyped(node)) {
                    shape.push(GroupOp::Sig { sig });
                    c.push(GroupConst::F(v));
                }
            }
            CtlOp::PhasorPhase { node, phase } => {
                if let Some(slot) = t
                    .slots
                    .iter()
                    .position(|n| *n == NodeId::from_untyped(node))
                {
                    shape.push(GroupOp::Phase { slot });
                    c.push(GroupConst::U(phase));
                }
            }
        }
    }
    Some((shape, c))
}

/// The sets of at least `min` (and 2) dispatches with one shape (`None`: a dispatch that keeps its own case), each
/// its dispatch indices in order, the sets ordered by their first index. The dispatches of one set need not be
/// consecutive: two ramps at once interleave their grain ticks.
pub(super) fn group_sets(shapes: &[Option<&[GroupOp]>], min: usize) -> Vec<Vec<usize>> {
    let mut sets: Vec<(&[GroupOp], Vec<usize>)> = Vec::new();
    for (d, s) in shapes.iter().enumerate() {
        let Some(s) = *s else { continue };
        match sets.iter_mut().find(|(k, _)| *k == s) {
            Some((_, m)) => m.push(d),
            None => sets.push((s, vec![d])),
        }
    }
    sets.into_iter()
        .map(|(_, m)| m)
        .filter(|m| m.len() >= min.max(2))
        .collect()
}

/// A set of same-shaped dispatches ([`group_sets`]) delivered by one dispatch case, which reads its constants
/// from compile-time tables indexed by the dispatch's row ([`DispGroups::row`]), so the code does not grow with
/// the set's size (a long control `line` ramp's grain ticks).
#[derive(Clone)]
pub(super) struct DispGroup<'ctx> {
    /// The dispatch indices, in order; dispatch `members[r]` is row `r` of each table.
    pub(super) members: Vec<usize>,
    pub(super) ops: Vec<GroupOp>,
    /// Per column: a private constant `[n x float]` table (`[n x i32]` for a phase), `n` the member count.
    pub(super) cols: Vec<PointerValue<'ctx>>,
}

/// The dispatch groups of a static schedule and the two private constant `[ndisp x i32]` tables that route a
/// dispatch to its group's case.
#[derive(Clone)]
pub(super) struct DispGroups<'ctx> {
    pub(super) groups: Vec<DispGroup<'ctx>>,
    /// Per dispatch index: its group's index + 1, 0 for a dispatch with a case of its own (`ctl_grp_of`).
    pub(super) of: PointerValue<'ctx>,
    /// Per dispatch index: its row in its group's tables, 0 outside a group (`ctl_grp_row`).
    pub(super) row: PointerValue<'ctx>,
}

impl DispGroups<'_> {
    /// Whether dispatch `d` is delivered by a group's case.
    pub(super) fn grouped(&self, d: usize) -> bool {
        self.groups
            .iter()
            .any(|g| g.members.binary_search(&d).is_ok())
    }
}

/// A private constant `[n x i32]` table.
fn i32_table<'ctx>(module: &Module<'ctx>, name: &str, vals: &[u32]) -> PointerValue<'ctx> {
    let i32t = module.get_context().i32_type();
    let v: Vec<IntValue> = vals
        .iter()
        .map(|u| i32t.const_int(*u as u64, false))
        .collect();
    let gv = module.add_global(i32t.array_type(vals.len() as u32), None, name);
    gv.set_initializer(&i32t.const_array(&v));
    gv.set_linkage(Linkage::Private);
    gv.set_constant(true);
    gv.as_pointer_value()
}

/// A group's private constant tables, one per column of its shape (`ctl_grp<g>_c<c>`).
fn group_tables<'ctx>(
    module: &Module<'ctx>,
    g: usize,
    consts: &[&[GroupConst]],
) -> Vec<PointerValue<'ctx>> {
    let f32t = module.get_context().f32_type();
    (0..consts.first().map_or(0, |c| c.len()))
        .map(|c| {
            let name = format!("ctl_grp{}_c{}", g, c);
            if matches!(consts[0][c], GroupConst::U(_)) {
                let vals: Vec<u32> = consts
                    .iter()
                    .map(|r| match r[c] {
                        GroupConst::U(u) => u,
                        GroupConst::F(_) => unreachable!("one shape, one column type"),
                    })
                    .collect();
                return i32_table(module, &name, &vals);
            }
            let vals: Vec<FloatValue> = consts
                .iter()
                .map(|r| match r[c] {
                    GroupConst::F(v) => f32t.const_float(v as f64),
                    GroupConst::U(_) => unreachable!("one shape, one column type"),
                })
                .collect();
            let gv = module.add_global(f32t.array_type(consts.len() as u32), None, &name);
            gv.set_initializer(&f32t.const_array(&vals));
            gv.set_linkage(Linkage::Private);
            gv.set_constant(true);
            gv.as_pointer_value()
        })
        .collect()
}

/// A group case's updates for its row `j` (< its member count; the routing tables give it): [`emit_rt_ops`]'s pd-mode
/// updates with each constant loaded from its table, the rate-dependent words (Pd's nticks, a phasor~'s or
/// osc~'s increment) computed from `cl.grp_sr` by the arithmetic init uses for a case of its own.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_group_ops<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    g: &DispGroup<'ctx>,
    j: IntValue<'ctx>,
    cl: &CtlRt<'ctx>,
    oscs: &[OscInstance<'ctx>],
) {
    let mut col = 0usize;
    let mut next = |ty: BasicTypeEnum<'ctx>, nm: &str| {
        let c = col;
        col += 1;
        // SAFETY: 0 <= j < n, inside the column's `[n x T]` table.
        let p = unsafe { builder.build_in_bounds_gep(ty, g.cols[c], &[j], &format!("{}.p", nm)) }
            .unwrap();
        builder.build_load(ty, p, nm).unwrap()
    };
    let sr = || cl.grp_sr.expect("a group case's rate");
    for op in &g.ops {
        match *op {
            GroupOp::Ramp { line } => {
                let v = next(f32t.into(), "evg.v");
                let ms = next(f32t.into(), "evg.ms").into_float_value();
                let [_, _, _, tp] = cl.lines[line].1;
                builder.build_store(tp, v).unwrap();
                let n = pd_nticks_val_ir(module, builder, sr(), ms, "evg");
                builder.build_store(cl.line_pd[line][2], n).unwrap();
            }
            GroupOp::Jump { line } => {
                let v = next(f32t.into(), "evg.v");
                let [np, xp, _, tp] = cl.lines[line].1;
                builder.build_store(tp, v).unwrap();
                builder.build_store(xp, v).unwrap();
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder
                    .build_store(cl.line_pd[line][2], i32t.const_zero())
                    .unwrap();
            }
            GroupOp::Stop { line } => {
                emit_rt_ops(builder, f32t, i32t, &[RtOp::Stop { line }], cl, oscs, None)
            }
            GroupOp::Freq { kph } => {
                let f = next(f32t.into(), "evg.f").into_float_value();
                let inc = freq_to_inc_pd(module, builder, f32t, i32t, sr(), f);
                builder.build_store(cl.kph[kph].2, inc).unwrap();
            }
            GroupOp::OscFreq { kosc } => {
                let f = next(f32t.into(), "evg.f").into_float_value();
                let (inc, lo) = freq_to_inc_pd_osc(module, builder, f32t, i32t, sr(), f);
                builder.build_store(cl.kosc[kosc].2, inc).unwrap();
                // The phase (words 0, 1) is kept: Pd's osc~ does not reset it.
                let slp = pd_osc_word(
                    builder,
                    i32t,
                    oscs[cl.kosc[kosc].1].phase_ptr,
                    2,
                    "pdosc_slp",
                );
                builder.build_store(slp, lo).unwrap();
            }
            GroupOp::Sig { sig } => {
                let v = next(f32t.into(), "evg.v");
                builder.build_store(cl.sigs[sig].1, v).unwrap();
            }
            GroupOp::Phase { slot } => {
                let u = next(i32t.into(), "evg.u");
                builder.build_store(oscs[slot].phase_ptr, u).unwrap();
            }
        }
    }
}

/// An `align 4` f64 load (a pd-mode ctx f64 cell sits on a 4-byte slot boundary).
pub(super) fn load_f64<'ctx>(
    builder: &Builder<'ctx>,
    p: PointerValue<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    let f64t = p.get_type().get_context().f64_type();
    let v = builder.build_load(f64t, p, nm).unwrap().into_float_value();
    v.as_instruction()
        .expect("a load")
        .set_alignment(4)
        .unwrap();
    v
}

/// Rule P, `control::pd_print_ts`: the sample a pd-mode `print` reports for Pd time `s` (f64) with
/// tick length `tpt` (f64): `fptoui.sat(floor(s * 64 / tpt + PD_PRINT_EPS))`, the reference's expression.
pub(super) fn pd_print_ts_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    s: FloatValue<'ctx>,
    tpt: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = module.get_context();
    let f64t = llctx.f64_type();
    let i32t = llctx.i32_type();
    let m = builder
        .build_float_mul(s, f64t.const_float(64.0), &format!("{}_m", nm))
        .unwrap();
    let q = builder
        .build_float_div(m, tpt, &format!("{}_q", nm))
        .unwrap();
    let x = builder
        .build_float_add(
            q,
            f64t.const_float(pdlang_control::control::PD_PRINT_EPS),
            &format!("{}_x", nm),
        )
        .unwrap();
    let fl = module.get_function("llvm.floor.f64").unwrap_or_else(|| {
        module.add_function("llvm.floor.f64", f64t.fn_type(&[f64t.into()], false), None)
    });
    let x = builder
        .build_call(fl, &[x.into()], &format!("{}_f", nm))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("f64")
        .into_float_value();
    let cv = module
        .get_function("llvm.fptoui.sat.i32.f64")
        .unwrap_or_else(|| {
            module.add_function(
                "llvm.fptoui.sat.i32.f64",
                i32t.fn_type(&[f64t.into()], false),
                None,
            )
        });
    builder
        .build_call(cv, &[x.into()], nm)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("i32")
        .into_int_value()
}

/// An `align 4` f64 store (see [`load_f64`]).
pub(super) fn store_f64<'ctx>(builder: &Builder<'ctx>, p: PointerValue<'ctx>, v: FloatValue<'ctx>) {
    builder.build_store(p, v).unwrap().set_alignment(4).unwrap();
}

/// Pd's tick in sample-clock units (`control::sclock_tick`: `t = (double)((float)64 / (float)sr) *
/// 14112000 * 2^k`, its i64 part and 32 fraction bits, f64 at init only). Shared by the static schedule
/// (`pfx` "ctl_sc") and the timed plan (`pfx` "tev_sc"); the value names are `<pfx>_srf` .. `<pfx>_tf`.
pub(super) fn pd_sclock_tick_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    c: pdlang_control::control::SClock,
    pfx: &str,
) -> (IntValue<'ctx>, IntValue<'ctx>) {
    let llctx = sr.get_type().get_context();
    let (i32t, i64t, f32t, f64t) = (
        llctx.i32_type(),
        llctx.i64_type(),
        llctx.f32_type(),
        llctx.f64_type(),
    );
    let nm = |s: &str| format!("{}_{}", pfx, s);
    let srf = builder.build_float_trunc(sr, f32t, &nm("srf")).unwrap();
    let q64 = builder
        .build_float_div(f32t.const_float(64.0), srf, &nm("q"))
        .unwrap();
    let qd = builder.build_float_ext(q64, f64t, &nm("qd")).unwrap();
    let tv = builder
        .build_float_mul(
            qd,
            f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS * 1000.0),
            &nm("tpt"),
        )
        .unwrap();
    let t = builder
        .build_float_mul(
            tv,
            f64t.const_float((1u64 << c.frac_bits) as f64),
            &nm("tu"),
        )
        .unwrap();
    let ti = builder
        .build_float_to_signed_int(t, i64t, &nm("ti"))
        .unwrap();
    let tif = builder
        .build_signed_int_to_float(ti, f64t, &nm("tif"))
        .unwrap();
    let fr = builder.build_float_sub(t, tif, &nm("fr")).unwrap();
    let fr = builder
        .build_float_mul(fr, f64t.const_float(4294967296.0), &nm("fr32"))
        .unwrap();
    let sat = module
        .get_function("llvm.fptoui.sat.i32.f64")
        .unwrap_or_else(|| {
            module.add_function(
                "llvm.fptoui.sat.i32.f64",
                i32t.fn_type(&[f64t.into()], false),
                None,
            )
        });
    let fu = builder
        .build_call(sat, &[fr.into()], &nm("fu"))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("i32")
        .into_int_value();
    let tf = builder.build_int_z_extend(fu, i64t, &nm("tf")).unwrap();
    (ti, tf)
}

/// The static schedule's and the timed plan's first sample of the tick `n` that holds sample-clock time
/// `s` (i64) on Pd's tick `(ti, tf)` ([`pd_sclock_tick_ir`]; `control::SClockTick::holding`): `n = s / (ti + 1)`,
/// plus one when `end(n + 1) = (n + 1) * ti + (((n + 1) * tf) >> 32) <= s`; returns `n * 64` as i32.
pub(super) fn pd_tick_start_ir<'ctx>(
    builder: &Builder<'ctx>,
    tick: (IntValue<'ctx>, IntValue<'ctx>),
    s: IntValue<'ctx>,
    nm: &dyn Fn(&str) -> String,
) -> IntValue<'ctx> {
    let (ti, tf) = tick;
    let i64t = ti.get_type();
    let i32t = i64t.get_context().i32_type();
    let one = i64t.const_int(1, false);
    let ti1 = builder.build_int_add(ti, one, &nm("ti1")).unwrap();
    let n0 = builder.build_int_unsigned_div(s, ti1, &nm("n0")).unwrap();
    let n1 = builder.build_int_add(n0, one, &nm("n1")).unwrap();
    let e1 = builder.build_int_mul(n1, ti, &nm("e1")).unwrap();
    let f1 = builder.build_int_mul(n1, tf, &nm("f1")).unwrap();
    let f1 = builder
        .build_right_shift(f1, i64t.const_int(32, false), false, &nm("f1s"))
        .unwrap();
    let e1 = builder.build_int_add(e1, f1, &nm("e1f")).unwrap();
    let le = builder
        .build_int_compare(IntPredicate::ULE, e1, s, &nm("le"))
        .unwrap();
    let sh = builder
        .build_select(le, n1, n0, &nm("tick"))
        .unwrap()
        .into_int_value();
    let sh = builder
        .build_left_shift(sh, i64t.const_int(6, false), &nm("smp"))
        .unwrap();
    builder.build_int_truncate(sh, i32t, &nm("smp32")).unwrap()
}

/// libpd mode's tick rule for a timed event of Pd time `s` (f64), as
/// `control::pd_effect`: `64 * k` for the tick `k` with `A_k <= s < A_(k+1)`, `A_0 = 0`, `A_(k+1) = A_k + tpt`
/// accumulated in f64 as `sched_tick` does (`m_sched.c:365-390`). An internal module function
/// `pdlang_tev_pd_tick(s, tpt)` (created once; init only), bounded at 2^25 ticks (its result fits an i32) and
/// returning 0 for a `tpt` that is not > 0 (no such sr reaches a render).
pub(super) fn pd_tick_of_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    s: FloatValue<'ctx>,
    tpt: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = module.get_context();
    let (i32t, f64t) = (llctx.i32_type(), llctx.f64_type());
    let name = "pdlang_tev_pd_tick";
    let f = module.get_function(name).unwrap_or_else(|| {
        let f = module.add_function(
            name,
            i32t.fn_type(&[f64t.into(), f64t.into()], false),
            Some(Linkage::Internal),
        );
        let b = llctx.create_builder();
        let entry = llctx.append_basic_block(f, "entry");
        let lp = llctx.append_basic_block(f, "loop");
        let step = llctx.append_basic_block(f, "step");
        let done = llctx.append_basic_block(f, "done");
        let sv = f.get_nth_param(0).unwrap().into_float_value();
        let pv = f.get_nth_param(1).unwrap().into_float_value();
        b.position_at_end(entry);
        let ok = b
            .build_float_compare(
                inkwell::FloatPredicate::OGT,
                pv,
                f64t.const_float(0.0),
                "ok",
            )
            .unwrap();
        b.build_conditional_branch(ok, lp, done).unwrap();
        b.position_at_end(lp);
        let a = b.build_phi(f64t, "a").unwrap();
        let k = b.build_phi(i32t, "k").unwrap();
        let av = a.as_basic_value().into_float_value();
        let kv = k.as_basic_value().into_int_value();
        let next = b.build_float_add(av, pv, "next").unwrap();
        let lt = b
            .build_float_compare(inkwell::FloatPredicate::OLT, sv, next, "lt")
            .unwrap();
        let cap = b
            .build_int_compare(IntPredicate::UGE, kv, i32t.const_int(1 << 25, false), "cap")
            .unwrap();
        let stop = b.build_or(lt, cap, "stop").unwrap();
        b.build_conditional_branch(stop, done, step).unwrap();
        b.position_at_end(step);
        let k1 = b.build_int_add(kv, i32t.const_int(1, false), "k1").unwrap();
        b.build_unconditional_branch(lp).unwrap();
        a.add_incoming(&[(&f64t.const_float(0.0), entry), (&next, step)]);
        k.add_incoming(&[(&i32t.const_zero(), entry), (&k1, step)]);
        b.position_at_end(done);
        let r = b.build_phi(i32t, "r").unwrap();
        r.add_incoming(&[(&i32t.const_zero(), entry), (&kv, lp)]);
        let smp = b
            .build_left_shift(
                r.as_basic_value().into_int_value(),
                i32t.const_int(6, false),
                "smp",
            )
            .unwrap();
        b.build_return(Some(&smp)).unwrap();
        f
    });
    builder
        .build_call(f, &[s.into(), tpt.into()], nm)
        .unwrap()
        .try_as_basic_value()
        .basic()
        .expect("i32")
        .into_int_value()
}

/// The init-computed print-event table of a timed plan
/// (control::TimedPlan), delivered by the per-sample loop when `now >= ts`.
#[derive(Clone)]
pub(super) struct TimedRt<'ctx> {
    /// Next undelivered event (i32).
    pub(super) next: PointerValue<'ctx>,
    /// Events in the chosen leaf (i32).
    pub(super) n: PointerValue<'ctx>,
    /// `[cap x i32]` timestamps.
    pub(super) ts: PointerValue<'ctx>,
    /// `[cap x i32]` template indices.
    pub(super) tpl: PointerValue<'ctx>,
    /// Rule P: `[cap x i32]` the sample each event's print reports (Pd's logical time); `Some` only
    /// under -fcompat=libpd, where `ts` stays hvcc's delivery sample.
    pub(super) pts: Option<PointerValue<'ctx>>,
    /// `[cap * nf x f32]` timer values (only if some template has one).
    pub(super) f: Option<PointerValue<'ctx>>,
    pub(super) nf: usize,
    pub(super) templates: Vec<(String, Vec<pdlang_control::control::TAtom>)>,
    /// `pdlang_host_print`'s ctx argument (the current function's ctx, or NULL).
    pub(super) print_ctx: PointerValue<'ctx>,
    /// The deferred (`list store` `send`) events; `None` on every plan without one.
    pub(super) def: Option<DeferredRt<'ctx>>,
    /// The signal -> control cells (`snapshot~`, `threshold~`, timed `sig~` values);
    /// `None` on every plan without a signal -> control object (unchanged layout and IR).
    pub(super) sc: Option<SigCtlRt<'ctx>>,
}

/// The run-time state of the signal -> control objects of a timed plan
/// (docs/STATE-ABI.md 4qf-4qk, docs/DESIGN-control-runtime.md section 21).
#[derive(Clone)]
pub(super) struct SigCtlRt<'ctx> {
    /// Per template, its action (control::TimedPlan::acts; empty = all prints).
    pub(super) acts: Vec<pdlang_control::control::TAct>,
    /// The value cell of every message-driven `sig~` (CtlRt::sigs).
    pub(super) sig_cells: Vec<(NodeId, PointerValue<'ctx>)>,
    /// `snapshot~`: (armed i32, value f32). One pair per `snapshot~` (SigCtl::snaps).
    pub(super) snap: Vec<(PointerValue<'ctx>, PointerValue<'ctx>)>,
    pub(super) thr: Option<ThrRt<'ctx>>,
    /// [`pdlang_control::control::SigCtl::pd`]: the per-sample code writes each snap value cell
    /// at the tick's last sample (`now & 63 == 63`) instead of at an armed read.
    pub(super) pd_snap: bool,
}

/// `threshold~` on a timed plan: its state (f32, 0 / 1), the mode's other cells ([`ThrCells`]) and
/// the print labels of each outlet.
#[derive(Clone)]
pub(super) struct ThrRt<'ctx> {
    pub(super) state: PointerValue<'ctx>,
    /// A bang computed at a process() call's LAST sample, held for the next call (quotes
    /// dac M19 M23): 0 = none, k + 1 = outlet k (i32), and its timestamp (i32).
    pub(super) pend: PointerValue<'ctx>,
    pub(super) pts: PointerValue<'ctx>,
    pub(super) cells: ThrCells<'ctx>,
    pub(super) outs: [Vec<String>; 2],
}

/// The cells of a timed `threshold~` besides its state, per compatibility mode.
#[derive(Clone)]
pub(super) enum ThrCells<'ctx> {
    /// hvcc mode, `SignalSchmitt` [T3/T4]: debounceCounter (i32), the two dead times in samples (i32,
    /// computed once in init from the run-time sr) and the compile-time thresholds.
    Hv {
        cnt: PointerValue<'ctx>,
        tk: PointerValue<'ctx>,
        rk: PointerValue<'ctx>,
        t_val: f32,
        r_val: f32,
    },
    /// libpd / pdlang mode, Pd 0.56-5's `t_threshold_tilde` (`d_ctl.c:736-753`), each f32: `x_deadwait` (ms
    /// left), whether this tick still looks for a crossing (0 / 1), `x_hithresh`, `x_lothresh`, `x_hideadtime`,
    /// `x_lodeadtime` (ms; init: the creation arguments, a later `set` overwrites them) and `x_msecpertick`
    /// (`(float)(64 * 1000.0 / sr)`, computed once in init). The bang is reported at the end of its tick
    /// (rule P: [`pdlang_control::control::ThrPlan::pd`]).
    Pd {
        wait: PointerValue<'ctx>,
        act: PointerValue<'ctx>,
        hi: PointerValue<'ctx>,
        lo: PointerValue<'ctx>,
        hidead: PointerValue<'ctx>,
        lodead: PointerValue<'ctx>,
        mspt: PointerValue<'ctx>,
    },
}

impl<'ctx> ThrRt<'ctx> {
    /// Every cell pointer passed through `f` (the cells of another ctx base).
    pub(super) fn remap(&self, f: &dyn Fn(PointerValue<'ctx>) -> PointerValue<'ctx>) -> Self {
        let cells = match &self.cells {
            ThrCells::Hv {
                cnt,
                tk,
                rk,
                t_val,
                r_val,
            } => ThrCells::Hv {
                cnt: f(*cnt),
                tk: f(*tk),
                rk: f(*rk),
                t_val: *t_val,
                r_val: *r_val,
            },
            ThrCells::Pd {
                wait,
                act,
                hi,
                lo,
                hidead,
                lodead,
                mspt,
            } => ThrCells::Pd {
                wait: f(*wait),
                act: f(*act),
                hi: f(*hi),
                lo: f(*lo),
                hidead: f(*hidead),
                lodead: f(*lodead),
                mspt: f(*mspt),
            },
        };
        ThrRt {
            state: f(self.state),
            pend: f(self.pend),
            pts: f(self.pts),
            cells,
            outs: self.outs.clone(),
        }
    }

    /// Rule P: [`pdlang_control::control::ThrPlan::pd`] (the pd modes' cells).
    pub(super) fn pd(&self) -> bool {
        matches!(self.cells, ThrCells::Pd { .. })
    }
}

/// The chosen leaf's DEFERRED print events (control::TimedPlan::deferred) and the
/// start of the previous block (the host's previous process() call / render block).
#[derive(Clone)]
pub(super) struct DeferredRt<'ctx> {
    /// Next undelivered deferred event (i32).
    pub(super) next: PointerValue<'ctx>,
    /// Deferred events in the chosen leaf (i32).
    pub(super) n: PointerValue<'ctx>,
    /// `[dcap x i32]` the send timestamps.
    pub(super) ts: PointerValue<'ctx>,
    /// `[dcap x i32]` template indices.
    pub(super) tpl: PointerValue<'ctx>,
    /// Rule P: `[dcap x i32]` the sample each deferred print reports in pd mode (the send's Pd time).
    pub(super) pts: Option<PointerValue<'ctx>>,
    /// The sample index of the current block's first sample, from the previous block (i32).
    pub(super) prev: PointerValue<'ctx>,
}

/// hvcc's `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0)`
/// (HeavyContext.hpp:39): `fmaxf(0, ms)` folded (ms is a literal), then double
/// multiply, double divide, `fptoui` to u32. Init-time only.
pub(super) fn ms2samples_ir<'ctx>(
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    ms: f32,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = sr.get_type().get_context();
    let m = if ms > 0.0 { ms } else { 0.0 };
    let a = builder
        .build_float_mul(
            llctx.f64_type().const_float(m as f64),
            sr,
            &format!("{}_msr", nm),
        )
        .unwrap();
    let b = builder
        .build_float_div(
            a,
            llctx.f64_type().const_float(1000.0),
            &format!("{}_ms", nm),
        )
        .unwrap();
    builder
        .build_float_to_unsigned_int(b, llctx.i32_type(), &format!("{}_smp", nm))
        .unwrap()
}

/// Rule L: Pd's `line~` tick count for a run-time f32 `ms` (> 0):
/// `nticks = x_inletwas * x_dspticktomsec; if (!nticks) nticks = 1` (d_ctl.c:101-102) with
/// `x_dspticktomsec = (float) sr / 64000` (d_ctl.c:193), f32 arithmetic (`control::pd_line_nticks`).
/// The conversion is LLVM's defined `fptosi.sat` (C's `(int)` is undefined out of range).
pub(super) fn pd_nticks_val_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    ms: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    pd_nticks_val_at_ir(
        module,
        builder,
        sr,
        ms,
        pdlang_control::control::LineBlock::ROOT,
        nm,
    )
}

/// [`pd_nticks_val_ir`] for a `line~` of block `b` (a region's canvas: `control::pd_line_dtm_at`):
/// `x_dspticktomsec = ((float) sr * overlap) / (1000 N)`, the ramp counted in runs of the canvas.
pub(super) fn pd_nticks_val_at_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    ms: FloatValue<'ctx>,
    b: pdlang_control::control::LineBlock,
    nm: &str,
) -> IntValue<'ctx> {
    let llctx = sr.get_type().get_context();
    let (i32t, f32t) = (llctx.i32_type(), llctx.f32_type());
    let srf = builder
        .build_float_trunc(sr, f32t, &format!("{}_pdsr", nm))
        .unwrap();
    let dtm = if b == pdlang_control::control::LineBlock::ROOT {
        builder
            .build_float_div(srf, f32t.const_float(64000.0), &format!("{}_pddtm", nm))
            .unwrap()
    } else {
        let s = builder
            .build_float_mul(
                srf,
                f32t.const_float(b.overlap as f64),
                &format!("{}_pdrsr", nm),
            )
            .unwrap();
        builder
            .build_float_div(
                s,
                f32t.const_float((1000 * b.n) as f64),
                &format!("{}_pddtm", nm),
            )
            .unwrap()
    };
    let p = builder
        .build_float_mul(ms, dtm, &format!("{}_pdp", nm))
        .unwrap();
    let sat = module
        .get_function("llvm.fptosi.sat.i32.f32")
        .unwrap_or_else(|| {
            let ty = i32t.fn_type(&[f32t.into()], false);
            module.add_function("llvm.fptosi.sat.i32.f32", ty, None)
        });
    let n = builder
        .build_call(sat, &[p.into()], &format!("{}_pdn0", nm))
        .unwrap()
        .try_as_basic_value()
        .basic()
        .unwrap()
        .into_int_value();
    let z = builder
        .build_int_compare(
            IntPredicate::EQ,
            n,
            i32t.const_zero(),
            &format!("{}_pdz", nm),
        )
        .unwrap();
    builder
        .build_select(z, i32t.const_int(1, false), n, &format!("{}_pdn", nm))
        .unwrap()
        .into_int_value()
}

/// [`pd_nticks_val_ir`] for a compile-time ms (a static-schedule ramp; computed once by init).
pub(super) fn pd_nticks_ir<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    sr: FloatValue<'ctx>,
    ms: f32,
    nm: &str,
) -> IntValue<'ctx> {
    let f32t = sr.get_type().get_context().f32_type();
    pd_nticks_val_ir(module, builder, sr, f32t.const_float(ms as f64), nm)
}

/// Rule L: one sample of a pd-mode `line~` at absolute sample `now`,
/// the seven cells `c` = [ticksleft (i32), value, inc, target, biginc, f, retarget (i32)]
/// (`control::PdLine::sample`, d_ctl.c:92-124 one sample at a time). At a tick start (`now & 63 == 0`):
/// flush a big-or-small value, consume a pending retarget, then `f = value` while ticks are left, else
/// `value = target`. Output `f` (`f += inc`) while ticks are left, else `target`; at the tick's last
/// sample `value += biginc; ticksleft -= 1`. Straight-line selects (no branch). `bin`: the retarget's `biginc`
/// computed before the sample loop ([`emit_pd_line_biginc`]), or `None` to compute it here. A loop in runs that know
/// their place in the tick takes these steps once a run instead ([`PdLineRun`]).
pub(super) fn emit_pd_line_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    now: IntValue<'ctx>,
    c: [PointerValue<'ctx>; 7],
    bin: Option<FloatValue<'ctx>>,
    nm: &str,
) -> FloatValue<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let lo = builder
        .build_and(now, i32t.const_int(63, false), &n("lo"))
        .unwrap();
    emit_pd_line_step(builder, f32t, i32t, lo, 64, c, bin, nm)
}

/// PD_BIGORSMALL (m_pd.h:940-945) of a pd-mode `line~`'s loaded `value` cell `v0`: bit 29 == bit 30 of the f32
/// bits; a tick start flushes such a value to 0.
fn pd_line_bos<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    v0: FloatValue<'ctx>,
    nm: &str,
) -> IntValue<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let bits = builder
        .build_bit_cast(v0, i32t, &n("vbits"))
        .unwrap()
        .into_int_value();
    let m29 = i32t.const_int(0x2000_0000, false);
    let b29 = builder.build_and(bits, m29, &n("b29")).unwrap();
    let sh = builder
        .build_right_shift(bits, i32t.const_int(1, false), false, &n("vsh"))
        .unwrap();
    let b30 = builder.build_and(sh, m29, &n("b30")).unwrap();
    builder
        .build_int_compare(IntPredicate::EQ, b29, b30, &n("bos"))
        .unwrap()
}

/// The retarget's `biginc = (target - value) / ticks` (d_ctl.c:104) of a pd-mode `line~` on its cells `c`, as
/// [`emit_pd_line_step`] computes it at a tick start, emitted where the cells hold their tick-start values: a block
/// loop's run header, whose run starts at a tick start whenever it holds one (a run never crosses a tick start, and
/// only the header writes the cells between the run's start and its first sample). Its value is read only at a tick
/// start with a retarget pending; elsewhere it is unused (and may be inf or NaN, never trapping).
pub(super) fn emit_pd_line_biginc<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    c: [PointerValue<'ctx>; 7],
    nm: &str,
) -> FloatValue<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let [_, vp, _, tp, _, _, rtp] = c;
    let v0 = builder
        .build_load(f32t, vp, &n("hv0"))
        .unwrap()
        .into_float_value();
    let bos = pd_line_bos(builder, i32t, v0, &n("h"));
    let v1 = builder
        .build_select(bos, f32t.const_float(0.0), v0, &n("hv1"))
        .unwrap()
        .into_float_value();
    let tg = builder
        .build_load(f32t, tp, &n("htg"))
        .unwrap()
        .into_float_value();
    let r = builder
        .build_load(i32t, rtp, &n("hrt"))
        .unwrap()
        .into_int_value();
    let d = builder.build_float_sub(tg, v1, &n("hd")).unwrap();
    let rf = builder
        .build_signed_int_to_float(r, f32t, &n("hrf"))
        .unwrap();
    builder.build_float_div(d, rf, &n("hbin")).unwrap()
}

/// One sample of a pd-mode `line~` at sample `lo` (`0..block`) of a perform over `block` samples (`PdLine::sample_of`):
/// the root's tick (`block` 64, `lo = now & 63`, [`emit_pd_line_sample`]) or a region's run (`block` its `N`, `lo` the
/// run's sample: the ramp steps once a run). The perform's prologue at `lo == 0`, `inc = (1 / block) biginc`
/// (Pd's `x_1overn`, `d_ctl.c:106`), the tick-end update at `lo == block - 1`. `bin_pre`: the retarget's `biginc`
/// from [`emit_pd_line_biginc`] (the division then stays out of the sample loop), or `None` to compute it here.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_pd_line_step<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    lo: IntValue<'ctx>,
    block: u64,
    c: [PointerValue<'ctx>; 7],
    bin_pre: Option<FloatValue<'ctx>>,
    nm: &str,
) -> FloatValue<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let [tlp, vp, incp, _, bip, fp, rtp] = c;
    let zi = i32t.const_zero();
    let at0 = builder
        .build_int_compare(IntPredicate::EQ, lo, zi, &n("at0"))
        .unwrap();
    let at63 = builder
        .build_int_compare(
            IntPredicate::EQ,
            lo,
            i32t.const_int(block - 1, false),
            &n("at63"),
        )
        .unwrap();
    let s = pd_line_tick_start(builder, f32t, i32t, at0, block, c, bin_pre, nm);
    let y = builder
        .build_select(s.has, s.f0, s.tg, &n("y"))
        .unwrap()
        .into_float_value();
    let f1 = builder.build_float_add(s.f0, s.inc, &n("f1")).unwrap();
    let (v3, tl2) = pd_line_tick_end(builder, i32t, at63, &s, nm);
    builder.build_store(vp, v3).unwrap();
    builder.build_store(tlp, tl2).unwrap();
    builder.build_store(bip, s.bi).unwrap();
    builder.build_store(incp, s.inc).unwrap();
    builder.build_store(rtp, s.r1).unwrap();
    builder.build_store(fp, f1).unwrap();
    y
}

/// A pd-mode `line~`'s values after its tick-start step ([`pd_line_tick_start`]): the `value`, `ticksleft`, `target`,
/// `biginc`, `inc` and retarget the tick goes on with, whether ticks are left, and `f` at the step's sample.
struct PdLineTick<'ctx> {
    v2: FloatValue<'ctx>,
    tl1: IntValue<'ctx>,
    tg: FloatValue<'ctx>,
    bi: FloatValue<'ctx>,
    inc: FloatValue<'ctx>,
    r1: IntValue<'ctx>,
    has: IntValue<'ctx>,
    f0: FloatValue<'ctx>,
}

/// The tick-start step of a pd-mode `line~` on its cells `c` (d_ctl.c:92-123 before the sample loop), taken where
/// `at0` holds (a sample at the perform's start) and the cells' values passed through elsewhere: flush a big-or-small
/// value, consume a pending retarget (`bin_pre` its `biginc`, else computed here; `inc = (1 / block) biginc`), then
/// `f = value` while ticks are left, else `value = target`. Straight-line selects; it loads the cells and stores none.
#[allow(clippy::too_many_arguments)]
fn pd_line_tick_start<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    at0: IntValue<'ctx>,
    block: u64,
    c: [PointerValue<'ctx>; 7],
    bin_pre: Option<FloatValue<'ctx>>,
    nm: &str,
) -> PdLineTick<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let ldf = |p: PointerValue<'ctx>, s: &str| {
        builder
            .build_load(f32t, p, &n(s))
            .unwrap()
            .into_float_value()
    };
    let ldi = |p: PointerValue<'ctx>, s: &str| {
        builder.build_load(i32t, p, &n(s)).unwrap().into_int_value()
    };
    let sel_f = |c: IntValue<'ctx>, a: FloatValue<'ctx>, b: FloatValue<'ctx>, s: &str| {
        builder
            .build_select(c, a, b, &n(s))
            .unwrap()
            .into_float_value()
    };
    let sel_i = |c: IntValue<'ctx>, a: IntValue<'ctx>, b: IntValue<'ctx>, s: &str| {
        builder
            .build_select(c, a, b, &n(s))
            .unwrap()
            .into_int_value()
    };
    let [tlp, vp, incp, tp, bip, fp, rtp] = c;
    let zi = i32t.const_zero();
    let v0 = ldf(vp, "v0");
    let bos = pd_line_bos(builder, i32t, v0, nm);
    let flush = builder.build_and(at0, bos, &n("flush")).unwrap();
    let v1 = sel_f(flush, f32t.const_float(0.0), v0, "v1");
    // The retarget (d_ctl.c:99-107).
    let r = ldi(rtp, "rt");
    let rnz = builder
        .build_int_compare(IntPredicate::NE, r, zi, &n("rnz"))
        .unwrap();
    let ret = builder.build_and(at0, rnz, &n("ret")).unwrap();
    let tl0 = ldi(tlp, "tl0");
    let tl1 = sel_i(ret, r, tl0, "tl1");
    let tg = ldf(tp, "tg");
    let bin = match bin_pre {
        Some(b) => b,
        None => {
            let d = builder.build_float_sub(tg, v1, &n("d")).unwrap();
            let rf = builder
                .build_signed_int_to_float(r, f32t, &n("rf"))
                .unwrap();
            builder.build_float_div(d, rf, &n("bin")).unwrap()
        }
    };
    let iin = builder
        .build_float_mul(
            f32t.const_float((1.0f64 / block as f64) as f32 as f64),
            bin,
            &n("iin"),
        )
        .unwrap();
    let bi = sel_f(ret, bin, ldf(bip, "bi0"), "bi");
    let inc = sel_f(ret, iin, ldf(incp, "inc0"), "inc");
    let r1 = sel_i(ret, zi, r, "rt1");
    // ticksleft ? f = value : value = target (d_ctl.c:108-123).
    let has = builder
        .build_int_compare(IntPredicate::NE, tl1, zi, &n("has"))
        .unwrap();
    let nhas = builder.build_not(has, &n("nhas")).unwrap();
    let snap = builder.build_and(at0, nhas, &n("snap")).unwrap();
    let v2 = sel_f(snap, tg, v1, "v2");
    let f0 = sel_f(at0, v2, ldf(fp, "f0"), "f");
    PdLineTick {
        v2,
        tl1,
        tg,
        bi,
        inc,
        r1,
        has,
        f0,
    }
}

/// The tick-end step of a pd-mode `line~` (d_ctl.c:117-118) where `at63` holds (the tick's last sample is done), on
/// the values its tick start left `s`: `value += biginc; ticksleft -= 1` while ticks are left. Returns the new
/// `value` and `ticksleft`.
fn pd_line_tick_end<'ctx>(
    builder: &Builder<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    at63: IntValue<'ctx>,
    s: &PdLineTick<'ctx>,
    nm: &str,
) -> (FloatValue<'ctx>, IntValue<'ctx>) {
    let n = |x: &str| format!("{}_{}", nm, x);
    let upd = builder.build_and(at63, s.has, &n("upd")).unwrap();
    let vb = builder.build_float_add(s.v2, s.bi, &n("vb")).unwrap();
    let v3 = builder
        .build_select(upd, vb, s.v2, &n("v3"))
        .unwrap()
        .into_float_value();
    let tlm = builder
        .build_int_sub(s.tl1, i32t.const_int(1, false), &n("tlm"))
        .unwrap();
    let tl2 = builder
        .build_select(upd, tlm, s.tl1, &n("tl2"))
        .unwrap()
        .into_int_value();
    (v3, tl2)
}

/// A pd-mode `line~` of the root's tick stepped in runs that never cross a tick start, each run told its place in
/// the tick (a block loop's run, `abi::emit_block_loop`): [`emit_pd_line_run_start`] in the run's header,
/// [`emit_pd_line_run_sample`] per sample, [`emit_pd_line_run_end`] after the run. The same steps as
/// [`emit_pd_line_sample`] on every sample, op for op, but a sample tests no place in the tick: the tick-start step
/// can hold only at a run's first sample and the tick-end step only at its last, and between them the ramp's
/// `ticksleft`, `target` and `inc` are fixed, `f` alone steps (in `f`, an entry alloca: a register after mem2reg).
///
/// A run is idle when no ticks are left once its start has consumed a pending retarget (`ticksleft == 0` after the
/// tick-start step; a retarget pending at a tick start always leaves ticks). Then every sample of the run outputs
/// `target`, the tick-start step leaves `biginc`, `inc` and the retarget as they are and sets `value = target` where
/// the run starts a tick, the tick-end step changes nothing, and `f` is dead: a tick start with ticks left sets
/// `f = value` before any read, and within a tick only a ramp's run reads it, which a delivery starts by setting it
/// (`control::PdLine::msg_mid`). So the run start branches on it: an idle run computes no `biginc` (an fdiv) and no
/// tick-start step, and its run end writes no cell.
pub(super) struct PdLineRun<'ctx> {
    tick: PdLineTick<'ctx>,
    f: PointerValue<'ctx>,
}

impl<'ctx> PdLineRun<'ctx> {
    /// Whether ticks are left in the run (it ramps); fixed for the run.
    pub(super) fn ramps(&self) -> IntValue<'ctx> {
        self.tick.has
    }

    /// The output of every sample of an idle run (`target`, loaded once by the run start); `f` is then dead, so a
    /// body that knows the run is idle outputs this and steps nothing ([`emit_pd_line_run_sample`] in a ramp).
    pub(super) fn idle_out(&self) -> FloatValue<'ctx> {
        self.tick.tg
    }
}

/// The run start of a pd-mode `line~` on its cells `c` ([`PdLineRun`]), emitted after every delivery that reaches
/// the run's first sample: whether ticks are left once a retarget pending where `at0` holds (the run starts a tick)
/// is consumed, then, in a block of its own when they are (`<nm>.ramp`), the retarget's `biginc`
/// ([`emit_pd_line_biginc`]) and the tick-start step, storing the run's `biginc`, `inc` and retarget cells and `f` at
/// the run's first sample in the slot `f` (the `value` and `ticksleft` cells wait for the run's end); else
/// (`<nm>.idle`) only `value = target` where `at0` holds. The builder ends in the join (`<nm>.join`).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_pd_line_run_start<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    at0: IntValue<'ctx>,
    c: [PointerValue<'ctx>; 7],
    f: PointerValue<'ctx>,
    nm: &str,
) -> PdLineRun<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let [tlp, vp, incp, tp, bip, _, rtp] = c;
    // Whether ticks are left after the tick-start step (`pd_line_tick_start`'s `has`).
    let r = builder
        .build_load(i32t, rtp, &n("irt"))
        .unwrap()
        .into_int_value();
    let rnz = builder
        .build_int_compare(IntPredicate::NE, r, i32t.const_zero(), &n("irnz"))
        .unwrap();
    let ret = builder.build_and(at0, rnz, &n("iret")).unwrap();
    let tl0 = builder
        .build_load(i32t, tlp, &n("itl0"))
        .unwrap()
        .into_int_value();
    let tl1 = builder
        .build_select(ret, r, tl0, &n("itl1"))
        .unwrap()
        .into_int_value();
    let has = builder
        .build_int_compare(IntPredicate::NE, tl1, i32t.const_zero(), &n("ihas"))
        .unwrap();
    let tg = builder
        .build_load(f32t, tp, &n("itg"))
        .unwrap()
        .into_float_value();
    let bramp = ctx.append_basic_block(func, &format!("{}.ramp", nm));
    let bidle = ctx.append_basic_block(func, &format!("{}.idle", nm));
    let bjoin = ctx.append_basic_block(func, &format!("{}.join", nm));
    builder.build_conditional_branch(has, bramp, bidle).unwrap();
    builder.position_at_end(bramp);
    let bin = emit_pd_line_biginc(builder, f32t, i32t, c, nm);
    let tick = pd_line_tick_start(builder, f32t, i32t, at0, 64, c, Some(bin), nm);
    builder.build_store(bip, tick.bi).unwrap();
    builder.build_store(incp, tick.inc).unwrap();
    builder.build_store(rtp, tick.r1).unwrap();
    builder.build_store(f, tick.f0).unwrap();
    let bramp_end = builder.get_insert_block().expect("a block");
    builder.build_unconditional_branch(bjoin).unwrap();
    builder.position_at_end(bidle);
    let v0 = builder
        .build_load(f32t, vp, &n("iv0"))
        .unwrap()
        .into_float_value();
    let vi = builder
        .build_select(at0, tg, v0, &n("iv"))
        .unwrap()
        .into_float_value();
    builder.build_store(vp, vi).unwrap();
    // `f` is dead in an idle run: the slot only needs a defined value for the samples' unused step.
    builder.build_store(f, tg).unwrap();
    builder.build_unconditional_branch(bjoin).unwrap();
    builder.position_at_end(bjoin);
    let zf = f32t.const_float(0.0);
    let phf = |a: FloatValue<'ctx>, b: FloatValue<'ctx>, s: &str| {
        let p = builder.build_phi(f32t, &n(s)).unwrap();
        p.add_incoming(&[(&a, bramp_end), (&b, bidle)]);
        p.as_basic_value().into_float_value()
    };
    // The run end reads `v2` and `bi` only where ticks are left; an idle run's samples step `f` by 0.
    let tick = PdLineTick {
        v2: phf(tick.v2, tg, "jv2"),
        tl1,
        tg,
        bi: phf(tick.bi, zf, "jbi"),
        inc: phf(tick.inc, zf, "jinc"),
        r1: tick.r1,
        has,
        f0: tick.f0,
    };
    PdLineRun { tick, f }
}

/// One sample of a pd-mode `line~` in a run ([`PdLineRun`]): `f` while ticks are left, else `target`; `f += inc`.
pub(super) fn emit_pd_line_run_sample<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    r: &PdLineRun<'ctx>,
    nm: &str,
) -> FloatValue<'ctx> {
    let n = |s: &str| format!("{}_{}", nm, s);
    let f0 = builder
        .build_load(f32t, r.f, &n("rf0"))
        .unwrap()
        .into_float_value();
    let y = builder
        .build_select(r.tick.has, f0, r.tick.tg, &n("y"))
        .unwrap()
        .into_float_value();
    let f1 = builder.build_float_add(f0, r.tick.inc, &n("f1")).unwrap();
    builder.build_store(r.f, f1).unwrap();
    y
}

/// The run end of a pd-mode `line~` on its cells `c` ([`PdLineRun`]), in a block of its own (`<nm>.w`) taken when
/// ticks are left: its tick-end step where `tend` holds (the run ends a tick), then the `value`, `ticksleft` and `f`
/// cells take the run's last values. An idle run's cells are final at its start. The builder ends in the join
/// (`<nm>.wj`).
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_pd_line_run_end<'ctx>(
    ctx: &'ctx Context,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    tend: IntValue<'ctx>,
    c: [PointerValue<'ctx>; 7],
    r: &PdLineRun<'ctx>,
    nm: &str,
) {
    let [tlp, vp, _, _, _, fp, _] = c;
    let bw = ctx.append_basic_block(func, &format!("{}.w", nm));
    let bj = ctx.append_basic_block(func, &format!("{}.wj", nm));
    builder
        .build_conditional_branch(r.tick.has, bw, bj)
        .unwrap();
    builder.position_at_end(bw);
    let (v3, tl2) = pd_line_tick_end(builder, i32t, tend, &r.tick, nm);
    let f = builder
        .build_load(f32t, r.f, &format!("{}_rfe", nm))
        .unwrap();
    builder.build_store(vp, v3).unwrap();
    builder.build_store(tlp, tl2).unwrap();
    builder.build_store(fp, f).unwrap();
    builder.build_unconditional_branch(bj).unwrap();
    builder.position_at_end(bj);
}

/// Apply control updates, every op in hvcc's type and order
/// (HvSignalLine.c:76-81 / 99-104 / 132-137, HvSignalPhasor.c:74-77 / 102-115).
/// `ts` is the sample a print reports: `None` at the loadbang instant (0), else a scheduled dispatch's.
pub(super) fn emit_rt_ops<'ctx>(
    builder: &Builder<'ctx>,
    f32t: inkwell::types::FloatType<'ctx>,
    i32t: inkwell::types::IntType<'ctx>,
    ops: &[RtOp<'ctx>],
    cl: &CtlRt<'ctx>,
    oscs: &[OscInstance<'ctx>],
    ts: Option<IntValue<'ctx>>,
) {
    let zf = f32t.const_float(0.0);
    // `(o->n > 0) ? (o->x + o->m) : o->t` — the current output value.
    let current = |line: usize, nm: &str| {
        let [np, xp, mp, tp] = cl.lines[line].1;
        let n = builder
            .build_load(i32t, np, &format!("{}_n", nm))
            .unwrap()
            .into_int_value();
        let x = builder
            .build_load(f32t, xp, &format!("{}_x", nm))
            .unwrap()
            .into_float_value();
        let m = builder
            .build_load(f32t, mp, &format!("{}_m", nm))
            .unwrap()
            .into_float_value();
        let t = builder
            .build_load(f32t, tp, &format!("{}_t", nm))
            .unwrap()
            .into_float_value();
        let pos = builder
            .build_int_compare(
                IntPredicate::SGT,
                n,
                i32t.const_zero(),
                &format!("{}_pos", nm),
            )
            .unwrap();
        let xm = builder
            .build_float_add(x, m, &format!("{}_xm", nm))
            .unwrap();
        builder
            .build_select(pos, xm, t, &format!("{}_cur", nm))
            .unwrap()
            .into_float_value()
    };
    for op in ops {
        match *op {
            // Rule L: a pd-mode line~ (line_tilde_float / line_tilde_stop, d_ctl.c:164-184;
            // `k` is the ramp's nticks, consumed by the kernel's retarget).
            RtOp::Ramp { line, v, k } if !cl.line_pd.is_empty() => {
                let [_, _, _, tp] = cl.lines[line].1;
                builder.build_store(tp, f32t.const_float(v as f64)).unwrap();
                builder.build_store(cl.line_pd[line][2], cl.k[k]).unwrap();
            }
            RtOp::Jump { line, v } if !cl.line_pd.is_empty() => {
                let [np, xp, _, tp] = cl.lines[line].1;
                let vv = f32t.const_float(v as f64);
                builder.build_store(tp, vv).unwrap();
                builder.build_store(xp, vv).unwrap();
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder
                    .build_store(cl.line_pd[line][2], i32t.const_zero())
                    .unwrap();
            }
            RtOp::Stop { line } if !cl.line_pd.is_empty() => {
                let [np, xp, _, tp] = cl.lines[line].1;
                let x = builder
                    .build_load(f32t, xp, &format!("pdls{}_v", line))
                    .unwrap();
                builder.build_store(tp, x).unwrap();
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder
                    .build_store(cl.line_pd[line][2], i32t.const_zero())
                    .unwrap();
            }
            RtOp::Ramp { line, v, k } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let xn = current(line, &format!("lr{}", line));
                let n = cl.k[k];
                builder.build_store(np, n).unwrap();
                let vv = f32t.const_float(v as f64);
                let d = builder
                    .build_float_sub(vv, xn, &format!("lr{}_d", line))
                    .unwrap();
                let nf = builder
                    .build_signed_int_to_float(n, f32t, &format!("lr{}_nf", line))
                    .unwrap();
                let m = builder
                    .build_float_div(d, nf, &format!("lr{}_slope", line))
                    .unwrap();
                builder.build_store(xp, xn).unwrap();
                builder.build_store(mp, m).unwrap();
                builder.build_store(tp, vv).unwrap();
            }
            RtOp::Jump { line, v } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let vv = f32t.const_float(v as f64);
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder.build_store(xp, vv).unwrap();
                builder.build_store(mp, zf).unwrap();
                builder.build_store(tp, vv).unwrap();
            }
            RtOp::Stop { line } => {
                let [np, xp, mp, tp] = cl.lines[line].1;
                let x = current(line, &format!("ls{}", line));
                builder.build_store(np, i32t.const_zero()).unwrap();
                builder.build_store(xp, x).unwrap();
                builder.build_store(mp, zf).unwrap();
                builder.build_store(tp, x).unwrap();
            }
            RtOp::Freq { kph, k } => {
                builder.build_store(cl.kph[kph].2, cl.k[k]).unwrap();
            }
            RtOp::Phase { slot, u } => {
                builder
                    .build_store(oscs[slot].phase_ptr, i32t.const_int(u as u64, false))
                    .unwrap();
            }
            RtOp::OscFreq { kosc, k, lo } => {
                builder.build_store(cl.kosc[kosc].2, cl.k[k]).unwrap();
                if let Some(lo) = lo {
                    // The phase (words 0, 1) is kept: Pd's osc~ does not reset it.
                    let slp = pd_osc_word(
                        builder,
                        i32t,
                        oscs[cl.kosc[kosc].1].phase_ptr,
                        2,
                        "pdosc_slp",
                    );
                    builder.build_store(slp, cl.k[lo]).unwrap();
                }
            }
            RtOp::Sig { sig, v } => {
                builder
                    .build_store(cl.sigs[sig].1, f32t.const_float(v as f64))
                    .unwrap();
            }
            RtOp::Print {
                f,
                ctxp,
                label,
                atoms,
                n,
            } => {
                // The loadbang instant: hvcc's message timestamp is 0. A scheduled dispatch's print (libpd /
                // pdlang mode only) reports the dispatch's sample.
                builder
                    .build_call(
                        f,
                        &[
                            ctxp.into(),
                            label.into(),
                            ts.unwrap_or(i32t.const_zero()).into(),
                            atoms.into(),
                            i32t.const_int(n as u64, false).into(),
                        ],
                        "",
                    )
                    .unwrap();
            }
        }
    }
}

/// The `pdlang_host_print_str(ctx, ts_samples, s)` import (`void (ptr, i32, ptr)`), declared on first use, so a module
/// without a `print~` has no import. The host defines it, as `pdlang_host_print`; it is never prefixed.
pub(super) fn print_str_hook<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    module
        .get_function("pdlang_host_print_str")
        .unwrap_or_else(|| {
            let llctx = module.get_context();
            let ptrt = llctx.ptr_type(AddressSpace::default());
            let ty = llctx
                .void_type()
                .fn_type(&[ptrt.into(), llctx.i32_type().into(), ptrt.into()], false);
            module.add_function("pdlang_host_print_str", ty, Some(Linkage::External))
        })
}

/// The `pdlang_atom` constant array + label string of one `print`
/// call, as private rodata globals, and the `pdlang_host_print` import (declared
/// on first use, so a module without `print` has no import). The atom layout is
/// C's `struct { uint32_t type; float f; const char *s; }` (type 0 bang, 1 float,
/// 2 symbol); LLVM's data layout pads it exactly as the target's C ABI does.
pub(super) fn print_call_args<'ctx>(
    module: &Module<'ctx>,
    label: &str,
    atoms: &[pdlang_control::control::MAtom],
) -> (
    FunctionValue<'ctx>,
    PointerValue<'ctx>,
    PointerValue<'ctx>,
    u32,
) {
    use pdlang_control::control::MAtom;
    let llctx = module.get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let f = module.get_function("pdlang_host_print").unwrap_or_else(|| {
        let ty = llctx.void_type().fn_type(
            &[
                ptrt.into(),
                ptrt.into(),
                i32t.into(),
                ptrt.into(),
                i32t.into(),
            ],
            false,
        );
        module.add_function("pdlang_host_print", ty, Some(Linkage::External))
    });
    let fresh = |prefix: &str| -> String {
        let mut k = 0usize;
        while module.get_global(&format!("{}{}", prefix, k)).is_some() {
            k += 1;
        }
        format!("{}{}", prefix, k)
    };
    let cstr = |text: &str| -> PointerValue<'ctx> {
        let v = llctx.const_string(text.as_bytes(), true);
        let g = module.add_global(v.get_type(), None, &fresh("pdlang_print_str"));
        g.set_initializer(&v);
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g.set_unnamed_addr(true);
        g.as_pointer_value()
    };
    let lab = cstr(label);
    let st = llctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    let elems: Vec<_> = atoms
        .iter()
        .map(|a| {
            let (ty, fv, sp) = match a {
                MAtom::Bang => (0u64, 0.0f64, ptrt.const_null()),
                MAtom::F(v) => (1, *v as f64, ptrt.const_null()),
                MAtom::Stop => (2, 0.0, cstr("stop")),
                MAtom::Sym(t) => (2, 0.0, cstr(t)),
            };
            st.const_named_struct(&[
                i32t.const_int(ty, false).into(),
                f32t.const_float(fv).into(),
                sp.into(),
            ])
        })
        .collect();
    let arr = st.const_array(&elems);
    let g = module.add_global(arr.get_type(), None, &fresh("pdlang_print_atoms"));
    g.set_initializer(&arr);
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    (f, lab, g.as_pointer_value(), atoms.len() as u32)
}

/// The timed plan's init half (docs/STATE-ABI.md 4m-4q). Allocates the
/// event table, computes every `(hv_uint32_t)(ms * sr / 1000.0)` term once, walks
/// the plan's decision tree (`sum(x) <= sum(y)`, u32) for the run-time `sr`, and
/// stores the chosen leaf's events: timestamp, template, and each `timer` value
/// (`((float) now - (float) start) / ((float) sr / 1000)`, f32, control::timer_value).
/// Leaves the builder in the join block.
#[allow(clippy::too_many_arguments)]
fn build_timed_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    tp: &pdlang_control::control::TimedPlan,
    print_ctx: PointerValue<'ctx>,
    sigctl: Option<&pdlang_control::control::SigCtl>,
    sig_cells: &[(NodeId, PointerValue<'ctx>)],
    sclock: Option<pdlang_control::control::SClock>,
) -> TimedRt<'ctx> {
    use pdlang_control::control::TTree;
    use std::collections::HashMap;
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let cap = tp.capacity().max(1);
    let nf = tp.floats_per_event();
    let next = st.alloc(builder, i32t.into(), "tev_next");
    builder.build_store(next, i32t.const_zero()).unwrap();
    let n = st.alloc(builder, i32t.into(), "tev_n");
    builder.build_store(n, i32t.const_zero()).unwrap();
    let ts = st.alloc_array(builder, i32t, "tev_ts", cap);
    let tpl = st.alloc_array(builder, i32t, "tev_tpl", cap);
    let f = if nf > 0 {
        Some(st.alloc_array(builder, i32t, "tev_f", cap * nf))
    } else {
        None
    };
    // Every distinct term, computed once before the tree (dominates every use).
    let mut terms: Vec<f32> = Vec::new();
    let mut add = |e: &[f32]| {
        for v in e {
            if !terms.iter().any(|t| t.to_bits() == v.to_bits()) {
                terms.push(*v);
            }
        }
    };
    fn walk<'t>(t: &'t TTree, out: &mut Vec<&'t [f32]>) {
        if let TTree::Le { x, y, yes, no } = t {
            out.push(x);
            out.push(y);
            walk(yes, out);
            walk(no, out);
        }
    }
    let mut guards: Vec<&[f32]> = Vec::new();
    walk(&tp.tree, &mut guards);
    for g in &guards {
        add(g);
    }
    for leaf in tp.leaves.iter().chain(tp.deferred.iter()) {
        for ev in leaf {
            add(&ev.ts);
            for (a, b) in &ev.timers {
                add(a);
                if let Some(b) = b {
                    add(b);
                }
            }
        }
    }
    let term_v: HashMap<u32, IntValue<'ctx>> = terms
        .iter()
        .enumerate()
        .map(|(i, ms)| {
            (
                ms.to_bits(),
                // The exact one-sample term of a `snapshot~` output.
                if ms.to_bits() == pdlang_control::control::TS_ONE_SAMPLE.to_bits() {
                    i32t.const_int(1, false)
                } else {
                    ms2samples_ir(builder, sr, *ms, &format!("tev_t{}", i))
                },
            )
        })
        .collect();
    let sum = |e: &[f32], nm: &str| -> IntValue<'ctx> {
        let mut acc = i32t.const_zero();
        for (k, v) in e.iter().enumerate() {
            acc = builder
                .build_int_add(acc, term_v[&v.to_bits()], &format!("{}_{}", nm, k))
                .unwrap();
        }
        acc
    };
    // `(float) hv_getSampleRate / 1000` (`system samplerate` -> `[/ 1000]`).
    let srk = if nf > 0 {
        let srf = builder.build_float_trunc(sr, f32t, "tev_srf").unwrap();
        Some(
            builder
                .build_float_div(srf, f32t.const_float(1000.0), "tev_srk")
                .unwrap(),
        )
    } else {
        None
    };
    let func = builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder in a function");
    let join = llctx.append_basic_block(func, "tev.join");
    #[allow(clippy::too_many_arguments)]
    fn emit<'ctx>(
        t: &TTree,
        tp: &pdlang_control::control::TimedPlan,
        builder: &Builder<'ctx>,
        func: FunctionValue<'ctx>,
        join: inkwell::basic_block::BasicBlock<'ctx>,
        sum: &dyn Fn(&[f32], &str) -> IntValue<'ctx>,
        cells: (PointerValue<'ctx>, PointerValue<'ctx>, PointerValue<'ctx>),
        f: Option<PointerValue<'ctx>>,
        nf: usize,
        srk: Option<FloatValue<'ctx>>,
        dcells: Option<(PointerValue<'ctx>, PointerValue<'ctx>, PointerValue<'ctx>)>,
        pdst: &dyn Fn(bool, usize, usize),
        pdd: &dyn Fn(usize, usize) -> Option<IntValue<'ctx>>,
    ) {
        let llctx = cells.0.get_type().get_context();
        let i32t = llctx.i32_type();
        let f32t = llctx.f32_type();
        let (n, ts, tpl) = cells;
        match t {
            TTree::Leaf(li) => {
                let leaf = &tp.leaves[*li];
                builder
                    .build_store(n, i32t.const_int(leaf.len() as u64, false))
                    .unwrap();
                for (e, ev) in leaf.iter().enumerate() {
                    let ei = i32t.const_int(e as u64, false);
                    // In the pd modes the delivery sample is the start of the tick holding the
                    // event's Pd time (`pdd`); hvcc mode keeps hvcc's sample.
                    let tv = match pdd(*li, e) {
                        Some(v) => v,
                        None => sum(&ev.ts, &format!("tev_l{}_e{}", li, e)),
                    };
                    builder
                        .build_store(ctl_elem(builder, ts, ei, "tev_tsp"), tv)
                        .unwrap();
                    pdst(false, *li, e);
                    builder
                        .build_store(
                            ctl_elem(builder, tpl, ei, "tev_tplp"),
                            i32t.const_int(ev.tpl as u64, false),
                        )
                        .unwrap();
                    for (j, (now, start)) in ev.timers.iter().enumerate() {
                        let nm = format!("tev_l{}_e{}_f{}", li, e, j);
                        let nowv = builder
                            .build_unsigned_int_to_float(sum(now, &nm), f32t, &format!("{}_n", nm))
                            .unwrap();
                        let startv = match start {
                            Some(s) => builder
                                .build_unsigned_int_to_float(
                                    sum(s, &format!("{}_s0", nm)),
                                    f32t,
                                    &format!("{}_s", nm),
                                )
                                .unwrap(),
                            None => f32t.const_float(0.0),
                        };
                        let d = builder
                            .build_float_sub(nowv, startv, &format!("{}_d", nm))
                            .unwrap();
                        let k = srk.expect("timer k");
                        let q = builder.build_float_div(d, k, &format!("{}_q", nm)).unwrap();
                        let nz = builder
                            .build_float_compare(
                                inkwell::FloatPredicate::UNE,
                                k,
                                f32t.const_float(0.0),
                                &format!("{}_nz", nm),
                            )
                            .unwrap();
                        let v = builder
                            .build_select(nz, q, f32t.const_float(0.0), &format!("{}_v", nm))
                            .unwrap();
                        let fi = i32t.const_int((e * nf + j) as u64, false);
                        builder
                            .build_store(ctl_elem(builder, f.expect("tev_f"), fi, "tev_fp"), v)
                            .unwrap();
                    }
                }
                // The leaf's deferred events (send timestamp + template).
                if let Some((dn, dts, dtpl)) = dcells {
                    let dl = &tp.deferred[*li];
                    builder
                        .build_store(dn, i32t.const_int(dl.len() as u64, false))
                        .unwrap();
                    for (e, ev) in dl.iter().enumerate() {
                        let ei = i32t.const_int(e as u64, false);
                        let tv = sum(&ev.ts, &format!("tdv_l{}_e{}", li, e));
                        builder
                            .build_store(ctl_elem(builder, dts, ei, "tdv_tsp"), tv)
                            .unwrap();
                        pdst(true, *li, e);
                        builder
                            .build_store(
                                ctl_elem(builder, dtpl, ei, "tdv_tplp"),
                                i32t.const_int(ev.tpl as u64, false),
                            )
                            .unwrap();
                    }
                }
                builder.build_unconditional_branch(join).unwrap();
            }
            TTree::Le { x, y, yes, no } => {
                let a = sum(x, "tev_gx");
                let b = sum(y, "tev_gy");
                let c = builder
                    .build_int_compare(IntPredicate::ULE, a, b, "tev_le")
                    .unwrap();
                let by = llctx.append_basic_block(func, "tev.le");
                let bn = llctx.append_basic_block(func, "tev.gt");
                builder.build_conditional_branch(c, by, bn).unwrap();
                builder.position_at_end(by);
                emit(
                    yes, tp, builder, func, join, sum, cells, f, nf, srk, dcells, pdst, pdd,
                );
                builder.position_at_end(bn);
                emit(
                    no, tp, builder, func, join, sum, cells, f, nf, srk, dcells, pdst, pdd,
                );
            }
        }
    }
    // The deferred table's cells come after every earlier timed cell, and only
    // when the plan has deferred events (every other plan keeps its layout and IR).
    let def = if tp.deferred.is_empty() {
        None
    } else {
        let dcap = tp
            .deferred
            .iter()
            .map(|l| l.len())
            .max()
            .unwrap_or(0)
            .max(1);
        let dnext = st.alloc(builder, i32t.into(), "tdv_next");
        builder.build_store(dnext, i32t.const_zero()).unwrap();
        let dn = st.alloc(builder, i32t.into(), "tdv_n");
        builder.build_store(dn, i32t.const_zero()).unwrap();
        let dts = st.alloc_array(builder, i32t, "tdv_ts", dcap);
        let dtpl = st.alloc_array(builder, i32t, "tdv_tpl", dcap);
        let prev = st.alloc(builder, i32t.into(), "tdv_prev");
        builder.build_store(prev, i32t.const_zero()).unwrap();
        Some(DeferredRt {
            next: dnext,
            n: dn,
            ts: dts,
            tpl: dtpl,
            pts: None,
            prev,
        })
    };
    let dcells = def.as_ref().map(|d| (d.n, d.ts, d.tpl));
    // Rule P: under -fcompat=libpd (the plan carries Pd times), a print reports Pd's logical time. The
    // events keep hvcc's delivery `ts`; the reported sample of each goes into `tev_pts` / `tdv_pts` (after every
    // earlier timed cell; hvcc mode allocates neither, same layout and IR), computed here from the run-time sr.
    let pdm = tp
        .leaves
        .iter()
        .chain(tp.deferred.iter())
        .flatten()
        .any(|e| e.pd.is_some());
    let pts = pdm.then(|| st.alloc_array(builder, i32t, "tev_pts", cap));
    let dpts = def.as_ref().filter(|_| pdm).map(|_| {
        let dcap = tp
            .deferred
            .iter()
            .map(|l| l.len())
            .max()
            .unwrap_or(0)
            .max(1);
        st.alloc_array(builder, i32t, "tdv_pts", dcap)
    });
    let tpt = pdm.then(|| {
        // pd_tpt: (double)((float)64 / (float)sr) * 14112000 (m_sched.c:21-24), as the queue's 4r TPT.
        let f64t = llctx.f64_type();
        let srf = builder.build_float_trunc(sr, f32t, "tev_psr").unwrap();
        let q = builder
            .build_float_div(f32t.const_float(64.0), srf, "tev_ptick")
            .unwrap();
        let qd = builder.build_float_ext(q, f64t, "tev_ptickd").unwrap();
        builder
            .build_float_mul(
                qd,
                f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS * 1000.0),
                "tev_ptpt",
            )
            .unwrap()
    });
    let pdst = |deferred: bool, li: usize, e: usize| {
        let (Some(tpt), Some(arr)) = (tpt, if deferred { dpts } else { pts }) else {
            return;
        };
        let ev = if deferred {
            &tp.deferred[li][e]
        } else {
            &tp.leaves[li][e]
        };
        let s = ev.pd.expect("a pd-mode plan has every event's Pd time");
        let nm = format!("{}_l{}_e{}_p", if deferred { "tdv" } else { "tev" }, li, e);
        let v = pd_print_ts_ir(module, builder, llctx.f64_type().const_float(s), tpt, &nm);
        let ei = i32t.const_int(e as u64, false);
        builder
            .build_store(ctl_elem(builder, arr, ei, &format!("{}p", nm)), v)
            .unwrap();
    };
    // In the pd modes each event takes effect at the start of the 64-sample tick that
    // holds its Pd time `s` (everything a patch schedules runs at its tick's start, `m_sched.c` `sched_tick`), so
    // `tev_ts` holds that sample instead of hvcc's. libpd mode: Pd's f64 tick ends (`pd_tick_of_ir`); pdlang mode
    // (`sample-clock`): the tick holding `s` on the sample clock (`s * 2^k` units, Pd's binary32 tick,
    // `pd_tick_start_ir`), as the static schedule. hvcc mode: `None` (hvcc's sample, unchanged IR).
    let sctick = sclock
        .filter(|_| pdm)
        .map(|c| (c, pd_sclock_tick_ir(module, builder, sr, c, "tev_sc")));
    let pdd = |li: usize, e: usize| -> Option<IntValue<'ctx>> {
        let tpt = tpt?;
        let s = tp.leaves[li][e]
            .pd
            .expect("a pd-mode plan has every event's Pd time");
        let nm = format!("tev_l{}_e{}_d", li, e);
        Some(match sctick {
            Some((c, tick)) => {
                let u = (s * (1u64 << c.frac_bits) as f64).round().max(0.0) as i64;
                let sv = llctx.i64_type().const_int(u as u64, false);
                pd_tick_start_ir(builder, tick, sv, &|x: &str| format!("{}_{}", nm, x))
            }
            None => pd_tick_of_ir(module, builder, llctx.f64_type().const_float(s), tpt, &nm),
        })
    };
    emit(
        &tp.tree,
        tp,
        builder,
        func,
        join,
        &sum,
        (n, ts, tpl),
        f,
        nf,
        srk,
        dcells,
        &pdst,
        &pdd,
    );
    builder.position_at_end(join);
    // The signal -> control cells, after every earlier timed cell, only when the plan has
    // a signal -> control object.
    let sc = sigctl.map(|scp| {
        let snap: Vec<(PointerValue<'ctx>, PointerValue<'ctx>)> = scp
            .snaps
            .iter()
            .map(|_| {
                let arm = st.alloc(builder, i32t.into(), "snap_arm");
                builder.build_store(arm, i32t.const_zero()).unwrap();
                let v = st.alloc(builder, f32t.into(), "snap_v");
                builder.build_store(v, f32t.const_float(0.0)).unwrap();
                (arm, v)
            })
            .collect();
        let thr = scp.thr.as_ref().map(|t| {
            // sSchmitt_init [T3] / threshold_tilde_new: state 0.
            let state = st.alloc(builder, f32t.into(), "thr_state");
            builder.build_store(state, f32t.const_float(0.0)).unwrap();
            if t.pd {
                // `threshold_tilde_new`: no dead time; `threshold_tilde_set` of the creation arguments (`lo > hi`
                // -> `lo = hi`); `threshold_tilde_dsp`: `x_msecpertick = 1000. * 64 / sr` in double, stored in
                // f32. The tick's first sample sets the looking flag before it is read.
                let cell = |v: FloatValue<'ctx>, nm: &str| -> PointerValue<'ctx> {
                    let p = st.alloc(builder, f32t.into(), nm);
                    builder.build_store(p, v).unwrap();
                    p
                };
                let k = |x: f32| f32t.const_float(x as f64);
                let lo_v = if t.r_val > t.t_val { t.t_val } else { t.r_val };
                let wait = cell(k(0.0), "thr_wait");
                let act = cell(k(0.0), "thr_act");
                let hi = cell(k(t.t_val), "thr_hi");
                let lo = cell(k(lo_v), "thr_lo");
                let hidead = cell(k(t.t_deb), "thr_hidead");
                let lodead = cell(k(t.r_deb), "thr_lodead");
                let f64t = llctx.f64_type();
                let m = builder
                    .build_float_div(f64t.const_float(64000.0), sr, "thr_mspt_d")
                    .unwrap();
                let m = builder.build_float_trunc(m, f32t, "thr_mspt_f").unwrap();
                let mspt = cell(m, "thr_mspt");
                let pend = st.alloc(builder, i32t.into(), "thr_pend");
                builder.build_store(pend, i32t.const_zero()).unwrap();
                let pts = st.alloc(builder, i32t.into(), "thr_pts");
                builder.build_store(pts, i32t.const_zero()).unwrap();
                return ThrRt {
                    state,
                    pend,
                    pts,
                    cells: ThrCells::Pd {
                        wait,
                        act,
                        hi,
                        lo,
                        hidead,
                        lodead,
                        mspt,
                    },
                    outs: t.outs.clone(),
                };
            }
            // sSchmitt_init [T3]: debounceCounter 0.
            let cnt = st.alloc(builder, i32t.into(), "thr_cnt");
            builder.build_store(cnt, i32t.const_zero()).unwrap();
            // `(int) (deb * hv_getSampleRate(_c) / 1000.0f)` [T4 T5]: float * double -> double,
            // / 1000.0 (double), `fptosi` (thr_args bounds it below 2^31 at 192 kHz).
            let deb = |d: f32, nm: &str| -> PointerValue<'ctx> {
                let f64t = llctx.f64_type();
                let dv = builder
                    .build_float_mul(f64t.const_float(d as f64), sr, &format!("{}_m", nm))
                    .unwrap();
                let q = builder
                    .build_float_div(dv, f64t.const_float(1000.0), &format!("{}_q", nm))
                    .unwrap();
                let k = builder
                    .build_float_to_signed_int(q, i32t, &format!("{}_k", nm))
                    .unwrap();
                let p = st.alloc(builder, i32t.into(), nm);
                builder.build_store(p, k).unwrap();
                p
            };
            let tk = deb(t.t_deb, "thr_tk");
            let rk = deb(t.r_deb, "thr_rk");
            // No bang pending at init.
            let pend = st.alloc(builder, i32t.into(), "thr_pend");
            builder.build_store(pend, i32t.const_zero()).unwrap();
            let pts = st.alloc(builder, i32t.into(), "thr_pts");
            builder.build_store(pts, i32t.const_zero()).unwrap();
            ThrRt {
                state,
                pend,
                pts,
                cells: ThrCells::Hv {
                    cnt,
                    tk,
                    rk,
                    t_val: t.t_val,
                    r_val: t.r_val,
                },
                outs: t.outs.clone(),
            }
        });
        SigCtlRt {
            acts: tp.acts.clone(),
            sig_cells: sig_cells.to_vec(),
            snap,
            thr,
            pd_snap: scp.pd,
        }
    });
    let def = def.map(|d| DeferredRt { pts: dpts, ..d });
    TimedRt {
        next,
        n,
        ts,
        tpl,
        pts,
        f,
        nf,
        templates: tp.templates.clone(),
        print_ctx,
        def,
        sc,
    }
}

/// A private NUL-terminated rodata string (same form as print_call_args').
pub(super) fn timed_cstr<'ctx>(module: &Module<'ctx>, text: &str) -> PointerValue<'ctx> {
    let llctx = module.get_context();
    let mut k = 0usize;
    while module.get_global(&format!("pdlang_tev_str{}", k)).is_some() {
        k += 1;
    }
    let v = llctx.const_string(text.as_bytes(), true);
    let g = module.add_global(v.get_type(), None, &format!("pdlang_tev_str{}", k));
    g.set_initializer(&v);
    g.set_constant(true);
    g.set_linkage(Linkage::Private);
    g.set_unnamed_addr(true);
    g.as_pointer_value()
}

/// Per sample, before the sample: deliver every timed event with
/// `ts <= now` in table order (hvcc dispatches every message with `ts < n + 1`
/// before sample n, HV_SIMD_NONE), calling `pdlang_host_print(ctx, label, ts,
/// atoms, n)` with the event's OWN timestamp. An event past the last processed
/// sample is never printed (the host's horizon, like hvcc's).
pub(super) fn emit_timed_delivery<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    t: &TimedRt<'ctx>,
    now_v: IntValue<'ctx>,
) {
    use pdlang_control::control::{MAtom, TAtom};
    let i32t = ctx.i32_type();
    let f32t = ctx.f32_type();
    let ptrt = ctx.ptr_type(AddressSpace::default());
    let bcheck = ctx.append_basic_block(func, "tev.check");
    let bts = ctx.append_basic_block(func, "tev.ts");
    let bgo = ctx.append_basic_block(func, "tev.go");
    let bdone = ctx.append_basic_block(func, "tev.done");
    builder.build_unconditional_branch(bcheck).unwrap();
    builder.position_at_end(bcheck);
    let e = builder
        .build_load(i32t, t.next, "tev.e")
        .unwrap()
        .into_int_value();
    let nv = builder
        .build_load(i32t, t.n, "tev.nv")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, e, nv, "tev.lt")
        .unwrap();
    builder.build_conditional_branch(lt, bts, bdone).unwrap();
    builder.position_at_end(bts);
    let tsv = builder
        .build_load(i32t, ctl_elem(builder, t.ts, e, "tev.tsp"), "tev.tsv")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULE, tsv, now_v, "tev.due")
        .unwrap();
    builder.build_conditional_branch(due, bgo, bdone).unwrap();
    builder.position_at_end(bgo);
    let e1 = builder
        .build_int_add(e, i32t.const_int(1, false), "tev.e1")
        .unwrap();
    builder.build_store(t.next, e1).unwrap();
    // Rule P: pd mode reports Pd's logical time (`tev_pts`); hvcc mode the delivery ts.
    let rts = match t.pts {
        Some(p) => builder
            .build_load(i32t, ctl_elem(builder, p, e, "tev.ptsp"), "tev.pts")
            .unwrap()
            .into_int_value(),
        None => tsv,
    };
    let tp = builder
        .build_load(i32t, ctl_elem(builder, t.tpl, e, "tev.tplp"), "tev.tpl")
        .unwrap()
        .into_int_value();
    let cases: Vec<_> = (0..t.templates.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                ctx.append_basic_block(func, &format!("tev.t{}", k)),
            )
        })
        .collect();
    builder.build_switch(tp, bcheck, &cases).unwrap();
    let st_ty = ctx.struct_type(&[i32t.into(), f32t.into(), ptrt.into()], false);
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        // A signal -> control action instead of a print.
        if let Some(sc) = &t.sc {
            use pdlang_control::control::TAct;
            let act = sc.acts.get(k).cloned().unwrap_or(TAct::Print);
            if act != TAct::Print {
                match act {
                    TAct::Sig { node, v } => {
                        let p = sc
                            .sig_cells
                            .iter()
                            .find(|(n, _)| *n == NodeId::from_untyped(node))
                            .map(|(_, p)| *p)
                            .expect("a timed sig~ has a value cell");
                        builder.build_store(p, f32t.const_float(v as f64)).unwrap();
                    }
                    // hvcc: state, debounceCounter := 0; the pd modes (`threshold_tilde_ft1`): state,
                    // `x_deadwait` := 0.
                    TAct::SchmittState { v } => {
                        let th = sc.thr.as_ref().expect("threshold~ cells");
                        let st = if v != 0.0 { 1.0 } else { 0.0 };
                        builder.build_store(th.state, f32t.const_float(st)).unwrap();
                        match &th.cells {
                            ThrCells::Hv { cnt, .. } => {
                                builder.build_store(*cnt, i32t.const_zero()).unwrap();
                            }
                            ThrCells::Pd { wait, .. } => {
                                builder.build_store(*wait, f32t.const_float(0.0)).unwrap();
                            }
                        }
                    }
                    // libpd / pdlang `set` (`threshold_tilde_set`): the four cells; the running dead
                    // time and the state stay.
                    TAct::SchmittSet {
                        hi,
                        hidead,
                        lo,
                        lodead,
                    } => {
                        let th = sc.thr.as_ref().expect("threshold~ cells");
                        let ThrCells::Pd {
                            hi: hp,
                            lo: lp,
                            hidead: hdp,
                            lodead: ldp,
                            ..
                        } = &th.cells
                        else {
                            unreachable!("a threshold~ set is a pd-mode action")
                        };
                        for (p, v) in [(hp, hi), (hdp, hidead), (lp, lo), (ldp, lodead)] {
                            builder.build_store(*p, f32t.const_float(v as f64)).unwrap();
                        }
                    }
                    TAct::SnapArm(k) => {
                        let (arm, _) = *sc.snap.get(k).expect("snapshot~ cells");
                        builder.build_store(arm, i32t.const_int(1, false)).unwrap();
                    }
                    // libpd / pdlang `set v` (`snapshot_tilde_set`).
                    TAct::SnapSet { k, v } => {
                        let (_, vp) = *sc.snap.get(k).expect("snapshot~ cells");
                        builder.build_store(vp, f32t.const_float(v as f64)).unwrap();
                    }
                    TAct::Print => unreachable!(),
                }
                builder.build_unconditional_branch(bcheck).unwrap();
                continue;
            }
        }
        let (label, atoms) = &t.templates[k];
        let has_timer = atoms
            .iter()
            .any(|a| matches!(a, TAtom::Timer(_) | TAtom::Snap(_)));
        if !has_timer {
            let consts: Vec<MAtom> = atoms
                .iter()
                .map(|a| match a {
                    TAtom::C(m) => m.clone(),
                    TAtom::Timer(_) | TAtom::Snap(_) => unreachable!(),
                })
                .collect();
            let (f, lab, arr, n) = print_call_args(module, label, &consts);
            builder
                .build_call(
                    f,
                    &[
                        t.print_ctx.into(),
                        lab.into(),
                        rts.into(),
                        arr.into(),
                        i32t.const_int(n as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
        } else {
            // A runtime atom array (entry-block alloca), filled per call.
            let (f, lab, _, _) = print_call_args(module, label, &[]);
            let arr_ty = st_ty.array_type(atoms.len() as u32);
            let arr = entry_alloca(builder, arr_ty, &format!("tev.atoms{}", k));
            let mut fj = 0usize;
            for (i, a) in atoms.iter().enumerate() {
                let idx = [i32t.const_zero(), i32t.const_int(i as u64, false)];
                // SAFETY: i < atoms.len(), inside the alloca.
                let ep =
                    unsafe { builder.build_in_bounds_gep(arr_ty, arr, &idx, "tev.ap") }.unwrap();
                let (ty, fv, sp) = match a {
                    TAtom::C(MAtom::Bang) => (0u64, f32t.const_float(0.0), ptrt.const_null()),
                    TAtom::C(MAtom::F(v)) => (1, f32t.const_float(*v as f64), ptrt.const_null()),
                    TAtom::C(MAtom::Stop) => (2, f32t.const_float(0.0), timed_cstr(module, "stop")),
                    TAtom::C(MAtom::Sym(s)) => (2, f32t.const_float(0.0), timed_cstr(module, s)),
                    TAtom::Timer(_) => {
                        let fi = builder
                            .build_int_add(
                                builder
                                    .build_int_mul(e, i32t.const_int(t.nf as u64, false), "tev.fe")
                                    .unwrap(),
                                i32t.const_int(fj as u64, false),
                                "tev.fi",
                            )
                            .unwrap();
                        fj += 1;
                        let v = builder
                            .build_load(
                                f32t,
                                ctl_elem(builder, t.f.expect("tev_f"), fi, "tev.fp"),
                                "tev.fv",
                            )
                            .unwrap()
                            .into_float_value();
                        (1, v, ptrt.const_null())
                    }
                    // The value snapshot~ read (written at the end of its read sample).
                    TAtom::Snap(sk) => {
                        let (_, vp) = *t
                            .sc
                            .as_ref()
                            .and_then(|sc| sc.snap.get(*sk))
                            .expect("snapshot~ cells");
                        let v = builder
                            .build_load(f32t, vp, "tev.snap")
                            .unwrap()
                            .into_float_value();
                        (1, v, ptrt.const_null())
                    }
                };
                let p0 = builder.build_struct_gep(st_ty, ep, 0, "tev.a0").unwrap();
                builder.build_store(p0, i32t.const_int(ty, false)).unwrap();
                let p1 = builder.build_struct_gep(st_ty, ep, 1, "tev.a1").unwrap();
                builder.build_store(p1, fv).unwrap();
                let p2 = builder.build_struct_gep(st_ty, ep, 2, "tev.a2").unwrap();
                builder.build_store(p2, sp).unwrap();
            }
            builder
                .build_call(
                    f,
                    &[
                        t.print_ctx.into(),
                        lab.into(),
                        rts.into(),
                        arr.into(),
                        i32t.const_int(atoms.len() as u64, false).into(),
                    ],
                    "",
                )
                .unwrap();
        }
        builder.build_unconditional_branch(bcheck).unwrap();
    }
    builder.position_at_end(bdone);
}

/// At the FIRST sample of a block (a host process() call / render block), before
/// that sample's timed delivery: every deferred event whose send timestamp is before this
/// block (`ts < now`: it was sent during an earlier block) is printed, in table order, stamped
/// with the previous block's first sample (hvcc: the `list store` `send` went into the input
/// queue stamped `blockStartTimestamp`, drained at the start of the next process() call,
/// HeavyContext.cpp:114-136, Heavy_NAME.cpp:178-187); then `prev = now`.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_deferred_delivery<'ctx>(
    ctx: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    func: FunctionValue<'ctx>,
    t: &TimedRt<'ctx>,
    d: &DeferredRt<'ctx>,
    now_v: IntValue<'ctx>,
    first: IntValue<'ctx>,
) {
    use pdlang_control::control::{MAtom, TAtom};
    let i32t = ctx.i32_type();
    let bfirst = ctx.append_basic_block(func, "tdv.first");
    let bcheck = ctx.append_basic_block(func, "tdv.check");
    let bts = ctx.append_basic_block(func, "tdv.ts");
    let bgo = ctx.append_basic_block(func, "tdv.go");
    let bset = ctx.append_basic_block(func, "tdv.set");
    let bdone = ctx.append_basic_block(func, "tdv.done");
    builder
        .build_conditional_branch(first, bfirst, bdone)
        .unwrap();
    builder.position_at_end(bfirst);
    let prev = builder
        .build_load(i32t, d.prev, "tdv.prev")
        .unwrap()
        .into_int_value();
    builder.build_unconditional_branch(bcheck).unwrap();
    builder.position_at_end(bcheck);
    let e = builder
        .build_load(i32t, d.next, "tdv.e")
        .unwrap()
        .into_int_value();
    let nv = builder
        .build_load(i32t, d.n, "tdv.nv")
        .unwrap()
        .into_int_value();
    let lt = builder
        .build_int_compare(IntPredicate::ULT, e, nv, "tdv.lt")
        .unwrap();
    builder.build_conditional_branch(lt, bts, bset).unwrap();
    builder.position_at_end(bts);
    let tsv = builder
        .build_load(i32t, ctl_elem(builder, d.ts, e, "tdv.tsp"), "tdv.tsv")
        .unwrap()
        .into_int_value();
    let due = builder
        .build_int_compare(IntPredicate::ULT, tsv, now_v, "tdv.due")
        .unwrap();
    builder.build_conditional_branch(due, bgo, bset).unwrap();
    builder.position_at_end(bgo);
    let e1 = builder
        .build_int_add(e, i32t.const_int(1, false), "tdv.e1")
        .unwrap();
    builder.build_store(d.next, e1).unwrap();
    let tp = builder
        .build_load(i32t, ctl_elem(builder, d.tpl, e, "tdv.tplp"), "tdv.tpl")
        .unwrap()
        .into_int_value();
    let cases: Vec<_> = (0..t.templates.len())
        .map(|k| {
            (
                i32t.const_int(k as u64, false),
                ctx.append_basic_block(func, &format!("tdv.t{}", k)),
            )
        })
        .collect();
    builder.build_switch(tp, bcheck, &cases).unwrap();
    for (k, (_, bb)) in cases.iter().enumerate() {
        builder.position_at_end(*bb);
        let (label, atoms) = &t.templates[k];
        // A deferred event's atoms are compile-time constants (the stored list at send time);
        // a timer template is never deferred (it has no `list store` path), so it is skipped.
        // Neither is a snapshot~ template, nor an action (never deferred).
        let action =
            t.sc.as_ref()
                .map(|sc| {
                    sc.acts
                        .get(k)
                        .map(|a| *a != pdlang_control::control::TAct::Print)
                        .unwrap_or(false)
                })
                .unwrap_or(false);
        if action
            || atoms
                .iter()
                .any(|a| matches!(a, TAtom::Timer(_) | TAtom::Snap(_)))
        {
            builder.build_unconditional_branch(bcheck).unwrap();
            continue;
        }
        let consts: Vec<MAtom> = atoms
            .iter()
            .map(|a| match a {
                TAtom::C(m) => m.clone(),
                TAtom::Timer(_) | TAtom::Snap(_) => unreachable!(),
            })
            .collect();
        let (f, lab, arr, n) = print_call_args(module, label, &consts);
        // Rule P: pd mode reports the send's Pd time (`tdv_pts`; Pd's `list store` send is synchronous,
        // `x_list.c:373-397`); hvcc mode the previous block's start.
        let rts = match d.pts {
            Some(p) => builder
                .build_load(i32t, ctl_elem(builder, p, e, "tdv.ptsp"), "tdv.pts")
                .unwrap()
                .into_int_value(),
            None => prev,
        };
        builder
            .build_call(
                f,
                &[
                    t.print_ctx.into(),
                    lab.into(),
                    rts.into(),
                    arr.into(),
                    i32t.const_int(n as u64, false).into(),
                ],
                "",
            )
            .unwrap();
        builder.build_unconditional_branch(bcheck).unwrap();
    }
    builder.position_at_end(bset);
    builder.build_store(d.prev, now_v).unwrap();
    builder.build_unconditional_branch(bdone).unwrap();
    builder.position_at_end(bdone);
}

/// `p + i` for an i32 cell table (render alloca or ctx slot).
pub(super) fn ctl_elem<'ctx>(
    builder: &Builder<'ctx>,
    base: PointerValue<'ctx>,
    idx: IntValue<'ctx>,
    nm: &str,
) -> PointerValue<'ctx> {
    let i32t = idx.get_type().get_context().i32_type();
    // SAFETY: 0 <= idx < ndisp, inside the table (callers check `idx < ndisp`).
    unsafe { builder.build_in_bounds_gep(i32t, base, &[idx], nm) }.unwrap()
}

/// The sample a print of each scheduled dispatch reports (libpd / pdlang mode: hvcc mode refuses such a print), as
/// the queue's prints report a dispatched node's time: libpd mode `control::pd_print_ts` of the dispatch's Pd time
/// (`floor(s * 64 / TPT + PD_PRINT_EPS)`), pdlang mode `control::sclock_sample` of its sample-clock time (`(t + (us
/// >> 7)) / us`, `us` = `control::sclock_us`). Both depend on the rate, so each is computed here at init into an i32
/// cell of its own, one per dispatch that prints; every other dispatch gets `None` (no cell, unchanged IR).
fn dispatch_print_ts<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    cp: &ControlPlan,
    disp_ops: &[Vec<RtOp<'ctx>>],
) -> Vec<Option<PointerValue<'ctx>>> {
    let prints: Vec<bool> = disp_ops
        .iter()
        .map(|ops| ops.iter().any(|op| matches!(op, RtOp::Print { .. })))
        .collect();
    let Some(t) = cp.pd_ticks.as_ref().filter(|_| prints.contains(&true)) else {
        return vec![None; disp_ops.len()];
    };
    let llctx = module.get_context();
    let (i32t, i64t, f32t, f64t) = (
        llctx.i32_type(),
        llctx.i64_type(),
        llctx.f32_type(),
        llctx.f64_type(),
    );
    // Per dispatch: its time, `s` in Pd units (libpd mode) or the sample clock's units (pdlang mode).
    let sc_ts = t.sclock.then(|| cp.sclock_order().0);
    let mut pd_s = vec![0.0f64; disp_ops.len()];
    for (s, d) in t.s.iter().zip(&t.ord) {
        pd_s[*d] = *s;
    }
    let calc: Box<dyn Fn(usize) -> IntValue<'ctx>> = if let Some(ts) = sc_ts {
        let c = pdlang_control::control::sclock_rule();
        let sat = module
            .get_function("llvm.fptoui.sat.i32.f64")
            .unwrap_or_else(|| {
                module.add_function(
                    "llvm.fptoui.sat.i32.f64",
                    i32t.fn_type(&[f64t.into()], false),
                    None,
                )
            });
        let s = builder
            .build_call(sat, &[sr.into()], "ctl_pts_sr")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .expect("i32")
            .into_int_value();
        let s = builder.build_int_z_extend(s, i64t, "ctl_pts_sr64").unwrap();
        let one = i64t.const_int(1, false);
        let lt1 = builder
            .build_int_compare(IntPredicate::ULT, s, one, "ctl_pts_srlt1")
            .unwrap();
        let s = builder
            .build_select(lt1, one, s, "ctl_pts_sr1")
            .unwrap()
            .into_int_value();
        let n = i64t.const_int(
            pdlang_control::control::PD_UNITS_PER_SEC << c.frac_bits,
            false,
        );
        let q = builder.build_int_unsigned_div(n, s, "ctl_pts_usq").unwrap();
        let mx = i64t.const_int(u32::MAX as u64, false);
        let big = builder
            .build_int_compare(IntPredicate::UGT, q, mx, "ctl_pts_usbig")
            .unwrap();
        let us = builder
            .build_select(big, mx, q, "ctl_pts_us")
            .unwrap()
            .into_int_value();
        let eps = builder
            .build_right_shift(us, i64t.const_int(7, false), false, "ctl_pts_eps")
            .unwrap();
        Box::new(move |d: usize| {
            let nm = |x: &str| format!("ctl_pts{}_{}", d, x);
            let t = i64t.const_int(ts[d] as u64, true);
            let x = builder.build_int_add(t, eps, &nm("x")).unwrap();
            let smp = builder.build_int_unsigned_div(x, us, &nm("q")).unwrap();
            builder.build_int_truncate(smp, i32t, &nm("v")).unwrap()
        })
    } else {
        // TPT = (double)((float)64 / (float)sr) * 14112000 (m_sched.c:21-24), as the dispatch table's.
        let srf = builder.build_float_trunc(sr, f32t, "ctl_pts_srf").unwrap();
        let q = builder
            .build_float_div(f32t.const_float(64.0), srf, "ctl_pts_tick")
            .unwrap();
        let qd = builder.build_float_ext(q, f64t, "ctl_pts_tickd").unwrap();
        let tpt = builder
            .build_float_mul(
                qd,
                f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS * 1000.0),
                "ctl_pts_tpt",
            )
            .unwrap();
        Box::new(move |d: usize| {
            let s = f64t.const_float(pd_s[d]);
            pd_print_ts_ir(module, builder, s, tpt, &format!("ctl_pts{}", d))
        })
    };
    prints
        .iter()
        .enumerate()
        .map(|(d, p)| {
            p.then(|| {
                let cell = st.alloc(builder, i32t.into(), &format!("ctl_pts{}", d));
                builder.build_store(cell, calc(d)).unwrap();
                cell
            })
        })
        .collect()
}

/// The most dispatches pdlang mode's static schedule orders by the unrolled selection at init (O(D^2) code); a plan
/// with more (only one with a modelled control `line`, whose bound is the control crate's `MAX_LINE_DISPATCHES`)
/// takes [`sclock_table_init`]. The same 64 as the control crate's bound on a plan without one.
const SCLOCK_UNROLL_MAX: usize = 64;

/// pdlang mode's (`sample-clock`) dispatch order from compile-time tables, for a plan past [`SCLOCK_UNROLL_MAX`]
/// dispatches. The sample-clock times are exact constants, so `ControlPlan::sclock_order` sorts them at compile time
/// in the order the unrolled selection computes; two private constants hold, per rank, the dispatch's time and index.
/// An internal function `pdlang_ctl_sc_init(sts, ord, ti, tf)`, called once here, loops over the ranks and stores in
/// the state's `ord` the index and in `sts` the start of the tick that holds the time on Pd's tick `(ti, tf)`
/// ([`pd_tick_start_ir`], the unrolled path's arithmetic). Code O(1), tables O(D).
fn sclock_table_init<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    cp: &ControlPlan,
    tick: (IntValue<'ctx>, IntValue<'ctx>),
    sts: PointerValue<'ctx>,
    ord: PointerValue<'ctx>,
) {
    let llctx = module.get_context();
    let (i32t, i64t) = (llctx.i32_type(), llctx.i64_type());
    let ptrt = llctx.ptr_type(AddressSpace::default());
    let (ts, order) = cp.sclock_order();
    let nd = order.len() as u32;
    let table = |name: &str, ty: inkwell::types::IntType<'ctx>, v: Vec<u64>| {
        let vals: Vec<IntValue> = v.into_iter().map(|x| ty.const_int(x, false)).collect();
        let g = module.add_global(ty.array_type(nd), None, name);
        g.set_linkage(Linkage::Private);
        g.set_constant(true);
        g.set_initializer(&ty.const_array(&vals));
        g.as_pointer_value()
    };
    let gts = table(
        "ctl_sc_ts",
        i64t,
        order.iter().map(|d| ts[*d] as u64).collect(),
    );
    let gord = table(
        "ctl_sc_ord",
        i32t,
        order.iter().map(|d| *d as u64).collect(),
    );
    let fty = llctx
        .void_type()
        .fn_type(&[ptrt.into(), ptrt.into(), i64t.into(), i64t.into()], false);
    let f = module.add_function("pdlang_ctl_sc_init", fty, Some(Linkage::Private));
    let b = llctx.create_builder();
    let entry = llctx.append_basic_block(f, "entry");
    let body = llctx.append_basic_block(f, "loop");
    let done = llctx.append_basic_block(f, "done");
    b.position_at_end(entry);
    b.build_unconditional_branch(body).unwrap();
    b.position_at_end(body);
    let r = b.build_phi(i32t, "r").unwrap();
    let ri = r.as_basic_value().into_int_value();
    let arg = |k: u32| f.get_nth_param(k).expect("param");
    let (psts, pord) = (arg(0).into_pointer_value(), arg(1).into_pointer_value());
    let ftick = (arg(2).into_int_value(), arg(3).into_int_value());
    // SAFETY: 0 <= r < nd, inside the two constant tables and the state's two tables of nd cells.
    let tp = unsafe { b.build_in_bounds_gep(i64t, gts, &[ri], "tsp") }.unwrap();
    let s = b.build_load(i64t, tp, "ts").unwrap().into_int_value();
    let op = unsafe { b.build_in_bounds_gep(i32t, gord, &[ri], "ordp") }.unwrap();
    let o = b.build_load(i32t, op, "ord").unwrap().into_int_value();
    let smp = pd_tick_start_ir(&b, ftick, s, &|x: &str| format!("sc_{}", x));
    b.build_store(ctl_elem(&b, psts, ri, "sts"), smp).unwrap();
    b.build_store(ctl_elem(&b, pord, ri, "ordc"), o).unwrap();
    let r1 = b.build_int_add(ri, i32t.const_int(1, false), "r1").unwrap();
    let more = b
        .build_int_compare(
            IntPredicate::ULT,
            r1,
            i32t.const_int(nd as u64, false),
            "more",
        )
        .unwrap();
    b.build_conditional_branch(more, body, done).unwrap();
    r.add_incoming(&[(&i32t.const_zero(), entry), (&r1, body)]);
    b.position_at_end(done);
    b.build_return(None).unwrap();
    builder
        .build_call(
            f,
            &[sts.into(), ord.into(), tick.0.into(), tick.1.into()],
            "",
        )
        .unwrap();
}

/// Build the control schedule's cells, sr-dependent constants and dispatch
/// order in the init path (render entry / `pdlang_init`), and apply the
/// loadbang instant (DESIGN-control section 4.2-4.3).
///
/// The dispatch order is hvcc's message queue replayed at init: repeatedly the
/// smallest `(ts, rank(parent), dfs)` among the not-yet-ranked dispatches whose
/// parent is ranked (the root has rank 0). That is exactly the queue's pop
/// order — sorted by timestamp, FIFO by insertion, a child inserted during its
/// parent's dispatch in depth-first order — at the RUNTIME sample rate
/// (`ControlPlan::order_at` is the same algorithm in Rust). Unrolled, O(D^2). libpd mode takes Pd's order from a
/// compile-time table instead (`ControlPlan::pd_ticks`), and so does pdlang mode past [`SCLOCK_UNROLL_MAX`]
/// dispatches ([`sclock_table_init`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn build_ctl_rt<'ctx>(
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    st: &StateAlloc<'ctx>,
    sr: FloatValue<'ctx>,
    two32: FloatValue<'ctx>,
    oscs_order: &[(NodeId, f64)],
    oscs: &[OscInstance<'ctx>],
    cp: &ControlPlan,
    mode: pdlang_front::pdparse::CompatMode,
) -> CtlRt<'ctx> {
    let llctx = sr.get_type().get_context();
    let i32t = llctx.i32_type();
    let f32t = llctx.f32_type();
    let f64t = llctx.f64_type();
    let i1t = llctx.bool_type();
    let zi = i32t.const_zero();
    let zf = f32t.const_float(0.0);
    let now = st.alloc(builder, i32t.into(), "ctl_now");
    builder.build_store(now, zi).unwrap();
    let ev = st.alloc(builder, i32t.into(), "ctl_ev");
    builder.build_store(ev, zi).unwrap();
    let nd = cp.dispatches.len();
    // -fcompat=libpd: the table is Pd's (s, set order), known at compile
    // time, so it is two private constants; the state holds Pd's tick end A (0 at init) and TPT
    // (`(double)((float)64 / (float)sr) * 14112000`, m_sched.c:21-24) in their place.
    // Not in pdlang mode (`sample-clock`), which sorts the sample clock's times at init (below).
    let pd_tbl = cp.pd_ticks.as_ref().filter(|t| nd > 0 && !t.sclock);
    // pdlang mode past `SCLOCK_UNROLL_MAX` dispatches (a long control `line` ramp's grain ticks): the order is sorted
    // at compile time and an init loop fills the state's tables ([`sclock_table_init`]).
    let sc_tbl = cp.pd_ticks.as_ref().is_some_and(|t| t.sclock) && nd > SCLOCK_UNROLL_MAX;
    let mut pd_rt: Option<PdTickRt> = None;
    let (sts, ord) = if let Some(t) = pd_tbl {
        let a = st.alloc_f64(builder, "ctl_pd_a");
        store_f64(builder, a, f64t.const_float(0.0));
        let tpt = st.alloc_f64(builder, "ctl_pd_tpt");
        let srf = builder.build_float_trunc(sr, f32t, "ctl_pd_srf").unwrap();
        let q = builder
            .build_float_div(f32t.const_float(64.0), srf, "ctl_pd_tick")
            .unwrap();
        let qd = builder.build_float_ext(q, f64t, "ctl_pd_tickd").unwrap();
        let tv = builder
            .build_float_mul(
                qd,
                f64t.const_float(pdlang_control::control::PD_UNITS_PER_MS * 1000.0),
                "ctl_pd_tpt.v",
            )
            .unwrap();
        store_f64(builder, tpt, tv);
        pd_rt = Some(PdTickRt { a, tpt });
        let svals: Vec<FloatValue> = t.s.iter().map(|s| f64t.const_float(*s)).collect();
        let gs = module.add_global(f64t.array_type(nd as u32), None, "ctl_pd_sts");
        gs.set_linkage(Linkage::Private);
        gs.set_constant(true);
        gs.set_initializer(&f64t.const_array(&svals));
        let ovals: Vec<IntValue> = t
            .ord
            .iter()
            .map(|d| i32t.const_int(*d as u64, false))
            .collect();
        let go = module.add_global(i32t.array_type(nd as u32), None, "ctl_pd_ord");
        go.set_linkage(Linkage::Private);
        go.set_constant(true);
        go.set_initializer(&i32t.const_array(&ovals));
        (gs.as_pointer_value(), go.as_pointer_value())
    } else if nd == 0 {
        (now, now)
    } else {
        (
            st.alloc_array(builder, i32t, "ctl_sts", nd),
            st.alloc_array(builder, i32t, "ctl_ord", nd),
        )
    };
    let lines: Vec<(NodeId, [PointerValue; 4])> = cp
        .lines
        .iter()
        .enumerate()
        .map(|(li, node)| {
            let c = |nm: &str, ty: BasicTypeEnum<'ctx>| {
                st.alloc(builder, ty, &format!("line{}_{}", li, nm))
            };
            let n = c("n", i32t.into());
            builder.build_store(n, zi).unwrap();
            let x = c("x", f32t.into());
            builder.build_store(x, zf).unwrap();
            let m = c("m", f32t.into());
            builder.build_store(m, zf).unwrap();
            let t = c("t", f32t.into());
            builder.build_store(t, zf).unwrap();
            (NodeId::from_untyped(*node), [n, x, m, t])
        })
        .collect();
    // Rule L: a pd-mode line~'s three more cells, all zero (Pd's
    // line_tilde_new: pd_new zeroes the object).
    let line_pd: Vec<[PointerValue; 3]> = if cp.pd_ticks.is_some() {
        (0..lines.len())
            .map(|li| {
                let bi = st.alloc(builder, f32t.into(), &format!("line{}_pdbi", li));
                builder.build_store(bi, zf).unwrap();
                let f = st.alloc(builder, f32t.into(), &format!("line{}_pdf", li));
                builder.build_store(f, zf).unwrap();
                let r = st.alloc(builder, i32t.into(), &format!("line{}_pdrt", li));
                builder.build_store(r, zi).unwrap();
                [bi, f, r]
            })
            .collect()
    } else {
        Vec::new()
    };
    let slot_of = |node: NodeId| oscs_order.iter().position(|(ni, _)| *ni == node);
    let kph: Vec<(NodeId, usize, PointerValue)> = cp
        .phasors
        .iter()
        .filter(|(_, m)| *m == PhasorMode::Control)
        .filter_map(|(node, _)| slot_of(NodeId::from_untyped(*node)).map(|s| (*node, s)))
        .enumerate()
        .map(|(i, (node, slot))| {
            let p = st.alloc(builder, i32t.into(), &format!("kph{}_inc", i));
            builder.build_store(p, oscs[slot].inc).unwrap();
            (NodeId::from_untyped(node), slot, p)
        })
        .collect();
    // Appended after every static-schedule cell: additive layout: the
    // message-driven osc~ increment cells (initial value = the arg's increment,
    // exactly as the constant osc~), then the sig~ value cells (= the arg).
    let kosc: Vec<(NodeId, usize, PointerValue)> = cp
        .oscs
        .iter()
        // A run-time queue plan's osc~ increments live in the queue's state cells.
        .filter(|_| cp.queue.is_none())
        .filter_map(|node| slot_of(NodeId::from_untyped(*node)).map(|s| (*node, s)))
        // A signal-frequency osc~ (f2sc slot) is evaluated in
        // the graph walk (`Signal::OscSig`); only its phase messages apply here.
        .filter(|(_, s)| oscs[*s].f2sc.is_none())
        .enumerate()
        .map(|(i, (node, slot))| {
            let p = st.alloc(builder, i32t.into(), &format!("kosc{}_inc", i));
            builder.build_store(p, oscs[slot].inc).unwrap();
            (NodeId::from_untyped(node), slot, p)
        })
        .collect();
    let sigs: Vec<(NodeId, PointerValue)> = cp
        .sigs
        .iter()
        // A run-time queue plan's sig~ values live in the queue's state cells.
        .filter(|_| cp.queue.is_none())
        .enumerate()
        .map(|(i, (node, v0))| {
            let p = st.alloc(builder, f32t.into(), &format!("ksig{}_v", i));
            builder
                .build_store(p, f32t.const_float(*v0 as f64))
                .unwrap();
            (NodeId::from_untyped(*node), p)
        })
        .collect();
    let mut k: Vec<IntValue> = Vec::new();
    // `print`'s ctx argument: the ctx pointer (ctx ABI) or NULL (the
    // render ABI has no host context).
    let print_ctx = st
        .ctxp
        .unwrap_or_else(|| llctx.ptr_type(AddressSpace::default()).const_null());
    let pd_line = !line_pd.is_empty();
    let conv = |ops: &[CtlOp], k: &mut Vec<IntValue<'ctx>>| -> Vec<RtOp<'ctx>> {
        let mut out = Vec::new();
        for op in ops {
            match *op {
                CtlOp::Print {
                    ref label,
                    ref atoms,
                } => {
                    let (f, label, atoms, n) = print_call_args(module, label, atoms);
                    out.push(RtOp::Print {
                        f,
                        ctxp: print_ctx,
                        label,
                        atoms,
                        n,
                    });
                }
                CtlOp::LineRamp { node, v, ms } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    if pd_line {
                        // Rule L: line_tilde_float (d_ctl.c:164-178): ms <= 0 is a jump; a
                        // ramp's k is Pd's nticks (the kernel's retarget consumes it).
                        if pdlang_control::control::pd_line_is_ramp(ms) {
                            k.push(pd_nticks_ir(
                                module,
                                builder,
                                sr,
                                ms,
                                &format!("ctlk{}", k.len()),
                            ));
                            out.push(RtOp::Ramp {
                                line,
                                v,
                                k: k.len() - 1,
                            });
                        } else {
                            out.push(RtOp::Jump { line, v });
                        }
                        continue;
                    }
                    k.push(ms2samples_ir(builder, sr, ms, &format!("ctlk{}", k.len())));
                    out.push(RtOp::Ramp {
                        line,
                        v,
                        k: k.len() - 1,
                    });
                }
                CtlOp::LineJump { node, v } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    out.push(RtOp::Jump { line, v });
                }
                CtlOp::LineStop { node } => {
                    let line = cp
                        .lines
                        .iter()
                        .position(|n| *n == node)
                        .expect("line~ cell");
                    out.push(RtOp::Stop { line });
                }
                CtlOp::PhasorFreq { node, f } => {
                    // An unreached phasor~ has no cells: its updates are unobservable.
                    if let Some(i) = kph.iter().position(|x| x.0 == NodeId::from_untyped(node)) {
                        // A pd-mode phasor~ takes Pd's step.
                        k.push(if oscs[kph[i].1].pd {
                            freq_to_inc_pd(
                                module,
                                builder,
                                f32t,
                                i32t,
                                sr,
                                f32t.const_float(f as f64),
                            )
                        } else {
                            freq_to_inc(builder, f64t, i32t, sr, two32, f as f64)
                        });
                        out.push(RtOp::Freq {
                            kph: i,
                            k: k.len() - 1,
                        });
                    } else if let Some(i) =
                        kosc.iter().position(|x| x.0 == NodeId::from_untyped(node))
                    {
                        // osc~'s inner `__phasor_k~f`, the same increment.
                        // A pd-mode osc~ takes Pd's (inc, steplo).
                        let lo = if oscs[kosc[i].1].pd {
                            let (inc, lo) = freq_to_inc_pd_osc(
                                module,
                                builder,
                                f32t,
                                i32t,
                                sr,
                                f32t.const_float(f as f64),
                            );
                            k.push(inc);
                            k.push(lo);
                            Some(k.len() - 1)
                        } else {
                            k.push(freq_to_inc(builder, f64t, i32t, sr, two32, f as f64));
                            None
                        };
                        out.push(RtOp::OscFreq {
                            kosc: i,
                            k: lo.map_or(k.len() - 1, |l| l - 1),
                            lo,
                        });
                    }
                }
                CtlOp::SigSet { node, v } => {
                    if let Some(i) = sigs.iter().position(|x| x.0 == NodeId::from_untyped(node)) {
                        out.push(RtOp::Sig { sig: i, v });
                    }
                }
                CtlOp::PhasorPhase { node, phase } => {
                    if let Some(slot) = slot_of(NodeId::from_untyped(node)) {
                        out.push(RtOp::Phase { slot, u: phase });
                    }
                }
            }
        }
        out
    };
    let root_ops = conv(&cp.root_ops, &mut k);
    // The pd modes' sets of same-shaped dispatches ([`DispGroup`]): their dispatches get no ops (and no
    // init-time constants) here; each set's constants go to its tables.
    let shapes: Vec<Option<(Vec<GroupOp>, Vec<GroupConst>)>> = if cp.pd_ticks.is_some() {
        let gt = GroupTargets {
            lines: cp.lines.iter().map(|&n| NodeId::from_untyped(n)).collect(),
            kph: kph.iter().map(|(n, s, _)| (*n, oscs[*s].pd)).collect(),
            kosc: kosc.iter().map(|(n, s, _)| (*n, oscs[*s].pd)).collect(),
            sigs: sigs.iter().map(|(n, _)| *n).collect(),
            slots: oscs_order.iter().map(|(n, _)| *n).collect(),
        };
        cp.dispatches
            .iter()
            .map(|d| group_shape(&d.ops, &gt))
            .collect()
    } else {
        Vec::new()
    };
    let sets = group_sets(
        &shapes
            .iter()
            .map(|s| s.as_ref().map(|(o, _)| o.as_slice()))
            .collect::<Vec<_>>(),
        disp_group_min(),
    );
    let mut grouped = vec![false; nd];
    let mut of = vec![0u32; nd];
    let mut row = vec![0u32; nd];
    let glist: Vec<DispGroup> = sets
        .into_iter()
        .enumerate()
        .map(|(gi, members)| {
            for (r, d) in members.iter().enumerate() {
                grouped[*d] = true;
                of[*d] = gi as u32 + 1;
                row[*d] = r as u32;
            }
            let shape = |d: usize| shapes[d].as_ref().expect("a grouped dispatch");
            let rows: Vec<&[GroupConst]> = members.iter().map(|d| shape(*d).1.as_slice()).collect();
            DispGroup {
                ops: shape(members[0]).0.clone(),
                cols: group_tables(module, gi, &rows),
                members,
            }
        })
        .collect();
    let grp_sr = glist
        .iter()
        .flat_map(|g| &g.ops)
        .any(|o| {
            matches!(
                o,
                GroupOp::Ramp { .. } | GroupOp::Freq { .. } | GroupOp::OscFreq { .. }
            )
        })
        .then_some(sr);
    let groups = (!glist.is_empty()).then(|| DispGroups {
        groups: glist,
        of: i32_table(module, "ctl_grp_of", &of),
        row: i32_table(module, "ctl_grp_row", &row),
    });
    let disp_ops: Vec<Vec<RtOp>> = cp
        .dispatches
        .iter()
        .zip(&grouped)
        .map(|(d, g)| if *g { Vec::new() } else { conv(&d.ops, &mut k) })
        .collect();
    let disp_pts = dispatch_print_ts(module, builder, st, sr, cp, &disp_ops);
    // Dispatch timestamps: ts(parent) + ms2samples(ms), u32 wrapping (hvcc's
    // `msg_setTimestamp(m, ts + o->delay)`).
    // In pd mode the order and the times are the compile-time table above (none of this).
    // `sample-clock`, [`pdlang_control::control::PdTicks::sclock`]: pdlang mode takes this path
    // with the sample clock's i64 times (`s(parent) + units(max(ms, 0) * per)`, `per = (float)sr / 1000`, the queue's
    // arithmetic, or `s(parent) + units(max(ms, 0))`, exact compile-time constants), the same `(s, parent
    // rank, dfs)` sort, and stores in `sts` the start of the tick that holds each
    // rank's time (Pd's tick rule), delivered by the hvcc-mode
    // compare `sts <= now`.
    let nsort = if pd_rt.is_some() || sc_tbl { 0 } else { nd };
    let sc = cp
        .pd_ticks
        .as_ref()
        .filter(|t| t.sclock)
        .map(|_| pdlang_control::control::sclock_rule());
    let zt = if sc.is_some() {
        llctx.i64_type().const_zero()
    } else {
        zi
    };
    let per = sc
        .filter(|_| nsort > 0)
        .map(|c| pd_sclock_tick_ir(module, builder, sr, c, "ctl_sc"));
    let mut ts: Vec<IntValue> = Vec::new();
    for (i, d) in cp.dispatches.iter().enumerate().take(nsort) {
        let p = d.parent.map(|p| ts[p]).unwrap_or(zt);
        let o = match (sc, per) {
            (Some(c), Some(_)) => llctx.i64_type().const_int(
                pdlang_control::control::sclock_units_u(
                    pdlang_control::control::pd_ms(d.ms),
                    d.unit,
                    c,
                ) as u64,
                false,
            ),
            _ => ms2samples_ir(builder, sr, d.ms, &format!("ctld{}", i)),
        };
        ts.push(
            builder
                .build_int_add(p, o, &format!("ctld{}_ts", i))
                .unwrap(),
        );
    }
    // The queue order (see the doc comment), unrolled.
    let fls = i1t.const_zero();
    let tru = i1t.const_all_ones();
    let mut ranked: Vec<IntValue> = vec![fls; nsort];
    let mut rank: Vec<IntValue> = vec![zi; nsort];
    for r in 0..nsort {
        let nm = |s: &str| format!("ctlsel{}_{}", r, s);
        let mut have = fls;
        let mut b_i = zi;
        let mut b_ts = zt;
        let mut b_pr = zi;
        let mut b_dfs = zi;
        for (di, d) in cp.dispatches.iter().enumerate() {
            let (pr, pok) = match d.parent {
                None => (zi, tru),
                Some(p) => (rank[p], ranked[p]),
            };
            let nr = builder.build_not(ranked[di], &nm("nr")).unwrap();
            let elig = builder.build_and(nr, pok, &nm("elig")).unwrap();
            let dfs = i32t.const_int(d.dfs as u64, false);
            let cmp = |p: IntPredicate, a: IntValue<'ctx>, b: IntValue<'ctx>, s: &str| {
                builder.build_int_compare(p, a, b, &nm(s)).unwrap()
            };
            let ts_lt = cmp(IntPredicate::ULT, ts[di], b_ts, "tslt");
            let ts_eq = cmp(IntPredicate::EQ, ts[di], b_ts, "tseq");
            let pr_lt = cmp(IntPredicate::ULT, pr, b_pr, "prlt");
            let pr_eq = cmp(IntPredicate::EQ, pr, b_pr, "preq");
            let dfs_lt = cmp(IntPredicate::ULT, dfs, b_dfs, "dfslt");
            let t1 = builder.build_and(pr_eq, dfs_lt, &nm("t1")).unwrap();
            let t2 = builder.build_or(pr_lt, t1, &nm("t2")).unwrap();
            let t3 = builder.build_and(ts_eq, t2, &nm("t3")).unwrap();
            let less = builder.build_or(ts_lt, t3, &nm("less")).unwrap();
            let nh = builder.build_not(have, &nm("nh")).unwrap();
            let better = builder.build_or(nh, less, &nm("better")).unwrap();
            let take = builder.build_and(elig, better, &nm("take")).unwrap();
            let sel = |a: IntValue<'ctx>, b: IntValue<'ctx>, s: &str| {
                builder
                    .build_select(take, a, b, &nm(s))
                    .unwrap()
                    .into_int_value()
            };
            b_i = sel(i32t.const_int(di as u64, false), b_i, "bi");
            b_ts = sel(ts[di], b_ts, "bts");
            b_pr = sel(pr, b_pr, "bpr");
            b_dfs = sel(dfs, b_dfs, "bdfs");
            have = builder.build_or(have, take, &nm("have")).unwrap();
        }
        let ri = i32t.const_int(r as u64, false);
        let b_smp = match sc {
            // The rank's sample `(s + eps) >> k`. The start of the tick that holds
            // its time, `(s >> (k + 6)) << 6` (Pd's tick rule on the sample clock: due when `s < A`, A the tick end).
            // The tick `n` that holds `s` on Pd's own tick (`control::SClockTick::holding`): `n = s / (ti +
            // 1)`, plus one when `end(n + 1) = (n + 1) * ti + (((n + 1) * tf) >> 32) <= s`; the sample `n * 64` (i64
            // divisions per rank, at init).
            Some(_) => {
                let tick = per.expect("Pd's tick with a sorted dispatch");
                pd_tick_start_ir(builder, tick, b_ts, &nm)
            }
            None => b_ts,
        };
        builder
            .build_store(ctl_elem(builder, sts, ri, &nm("sts")), b_smp)
            .unwrap();
        builder
            .build_store(ctl_elem(builder, ord, ri, &nm("ord")), b_i)
            .unwrap();
        for di in 0..nd {
            let is = builder
                .build_int_compare(
                    IntPredicate::EQ,
                    b_i,
                    i32t.const_int(di as u64, false),
                    &nm("is"),
                )
                .unwrap();
            ranked[di] = builder.build_or(ranked[di], is, &nm("rk")).unwrap();
            rank[di] = builder
                .build_select(
                    is,
                    i32t.const_int(r as u64 + 1, false),
                    rank[di],
                    &nm("rank"),
                )
                .unwrap()
                .into_int_value();
        }
    }
    if sc_tbl {
        let c = sc.expect("a sample-clock plan");
        let tick = pd_sclock_tick_ir(module, builder, sr, c, "ctl_sc");
        sclock_table_init(module, builder, cp, tick, sts, ord);
    }
    // The timed event table (appended after every earlier cell).
    let timed = cp.timed.as_ref().map(|tp| {
        build_timed_init(
            module,
            builder,
            st,
            sr,
            tp,
            print_ctx,
            cp.sigctl.as_ref(),
            &sigs,
            (mode.rules().clock() == pdlang_front::compat::Clock::SampleClock)
                .then(pdlang_control::control::sclock_rule),
        )
    });
    // The run-time queue block (appended after every earlier cell).
    let queue = cp.queue.as_ref().map(|q| {
        // The increment cells of the pd-mode queue-driven phasor~s.
        let pd_cells: Vec<CellId> = q
            .osc_cells
            .iter()
            .filter(|(node, _)| q.phasor_nodes.contains(node))
            .filter(|(node, _)| {
                slot_of(NodeId::from_untyped(*node))
                    .map(|s| oscs[s].pd)
                    .unwrap_or(false)
            })
            .map(|(_, c)| *c)
            .collect();
        build_queue_init(module, builder, st, sr, q, print_ctx, &pd_cells)
    });
    // The queue-driven osc~ increment cells start at the creation arg's increment
    // (sPhasor_k_init: the constant osc~'s own `inc`).
    let queue = queue.map(|mut qr| {
        if let Some(q) = cp.queue.as_ref() {
            for (node, c) in &q.osc_cells {
                if let Some(slot) = slot_of(NodeId::from_untyped(*node)) {
                    if oscs[slot].f2sc.is_some() {
                        continue;
                    }
                    let w = qr.lay.cw((*c).index());
                    builder
                        .build_store(qwc(builder, qr.base, w, "q.oscinc"), oscs[slot].inc)
                        .unwrap();
                    if q.phasor_nodes.contains(node) {
                        // A queue-driven phasor~ (sPhasor_k_init: the creation arg's increment).
                        qr.phasor_words.push((NodeId::from_untyped(*node), slot, w));
                    } else if q.pd_osc_lo {
                        // libpd mode's low-11-bit step cell starts at the
                        // slot's init steplo (word 2, stored by build.rs before this init).
                        let lo = if oscs[slot].pd {
                            let slp =
                                pd_osc_word(builder, i32t, oscs[slot].phase_ptr, 2, "q.osclo0");
                            builder
                                .build_load(i32t, slp, "q.osclo0.v")
                                .unwrap()
                                .into_int_value()
                        } else {
                            i32t.const_zero()
                        };
                        builder
                            .build_store(qwc(builder, qr.base, w + 1, "q.osclo"), lo)
                            .unwrap();
                        qr.inc_words
                            .push((NodeId::from_untyped(*node), slot, w, Some(w + 1)));
                    } else {
                        qr.inc_words
                            .push((NodeId::from_untyped(*node), slot, w, None));
                    }
                }
            }
            for (node, c) in &q.sig_cells {
                qr.sig_words.push((
                    super::node_key(NodeId::from_untyped(*node)),
                    qr.lay.cw((*c).index()),
                ));
            }
            // An osc~ / phasor~ whose phase the queue sets: its (value, flag) cells (both 0
            // at init). A pd-mode slot's value is the message's float (the queue's `phase_msg`).
            for (node, c) in &q.phase_cells {
                if let Some(slot) = slot_of(NodeId::from_untyped(*node)) {
                    let kind = if !oscs[slot].pd {
                        QPhase::Bits
                    } else if q.phasor_nodes.contains(node) || cp.phasor_mode(*node).is_some() {
                        QPhase::PdPhasor
                    } else if super::pd_osc_1word_node(module, NodeId::from_untyped(*node)) {
                        QPhase::PdOsc1
                    } else {
                        QPhase::PdOsc
                    };
                    qr.phase_words.push((slot, qr.lay.cw((*c).index()), kind));
                }
            }
        }
        qr
    });
    let vlines = match (&queue, cp.queue.as_ref()) {
        (Some(qr), Some(q)) => q
            .vline_cells
            .iter()
            .map(|(n, c, cap)| (NodeId::from_untyped(*n), qr.lay.cw((*c).index()), *cap))
            .collect(),
        _ => Vec::new(),
    };
    let rt = CtlRt {
        now,
        ev,
        sts,
        ord,
        ndisp: nd,
        disp_ops,
        groups,
        grp_sr,
        disp_pts,
        lines,
        line_pd,
        kph,
        kosc,
        sigs,
        line_gates: Vec::new(),
        osc_gates: Vec::new(),
        k,
        timed,
        queue,
        vlines,
        pd: pd_rt,
        mode,
    };
    // The loadbang instant (ts 0): delivered before sample 0.
    emit_rt_ops(builder, f32t, i32t, &root_ops, &rt, oscs, None);
    rt
}

// The timed plan's tick-start delivery in the pd modes.
#[cfg(test)]
#[path = "pdtimed_tests.rs"]
mod pdtimed_tests;

// The ctx's block layout (`StateAlloc`): blocks, offsets, the written-table split.
#[cfg(test)]
#[path = "rt/layout_tests.rs"]
mod layout_tests;

// B2 (docs/DESIGN-memory.md 6): host-placed blocks (`pdlang_init_blocks`), the block table
// (`pdlang_block_info`) and the `pdlang_init` wrapper.
#[cfg(test)]
#[path = "rt/blocks_tests.rs"]
mod blocks_tests;

// The static schedule's dispatch groups: one case per set of same-shaped dispatches, its constants from tables.
#[cfg(test)]
#[path = "rt/linetab_tests.rs"]
mod linetab_tests;
