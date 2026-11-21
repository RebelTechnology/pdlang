//! `%.4g` of an f32 as an LLVM IR function: the text glibc's `snprintf(buf, n, "%.4g", (double)v)` writes.
//!
//! [`fmt_g4_fn`] defines, on first use, the internal function `i32 pdlang_fmt_g4(ptr dst, float v)`: it stores the
//! characters (no terminating NUL; at most 10, `-1.234e+38`) at `dst` and returns their count. It is integer-only: no
//! `double` or `float` operation, no libm / libc call, no allocation, no global mutable state, no division wider than
//! 32 bits (so no compiler-rt libcall on thumbv7em or wasm32).
//!
//! Method (exact, so ties to even and every subnormal come out as glibc's):
//! 1. `v = m * 2^k` with `m` a 24-bit integer (a subnormal's `m` is shifted up until bit 23 is set).
//! 2. `d` = the decimal exponent, estimated from `floor(log2 v)` as an upper bound (`d` or `d + 1`), then
//!    `Q = v * 10^(3 - d)` is the rational `A / B` with `A = m * 5^a * 2^s`, `B = 5^b * 2^t` (five 32-bit limbs hold
//!    both, at most 2^140). `Q < 10^4`, so its integer part `N` is found by 14 shift-subtract steps. `N < 1000`
//!    means the estimate was one too high: `d` drops by one and `N` is found again.
//! 3. `2 * (A mod B)` against `B` rounds `N` (half to even); `N = 10000` carries into `1000` and `d + 1`.
//! 4. The four digits of `N` lose their trailing zeros and are laid out as `%g` does: positional for `-4 <= d < 4`,
//!    else `d.ddde+XX`.
//!
//! The big-number steps are small internal functions over `[5 x i32]` arrays (multiply by a 32-bit scalar, compare,
//! subtract, shift right by one, multiply by `5^j`, shift left by `n`). The only constant data is the 14-entry table of
//! `5^0 ..= 5^13` (56 bytes).

use inkwell::attributes::AttributeLoc;
use inkwell::builder::Builder;
use inkwell::context::ContextRef;
use inkwell::module::{Linkage, Module};
use inkwell::types::IntType;
use inkwell::values::{FunctionValue, IntValue, PointerValue};
use inkwell::AddressSpace;
use inkwell::IntPredicate as P;

#[cfg(test)]
mod tests;

/// Limbs of the big numbers (32 bits each): 160 bits, the widest value is below 2^140.
const LIMBS: u32 = 5;
/// The name of the formatter.
const NAME: &str = "pdlang_fmt_g4";
/// `5^0 ..= 5^13`: the largest power of five that fits a 32-bit limb is `5^13`.
const POW5: [u32; 14] = [
    1, 5, 25, 125, 625, 3125, 15625, 78125, 390625, 1953125, 9765625, 48828125, 244140625,
    1220703125,
];

/// The formatter, defined in `module` on first use (a module that never calls this holds nothing of it).
// The `print~` lowering calls this; until it lands only the tests do.
#[allow(dead_code)]
pub(super) fn fmt_g4_fn<'ctx>(module: &Module<'ctx>) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function(NAME) {
        return f;
    }
    let cx = module.get_context();
    let i32t = cx.i32_type();
    let ptr = cx.ptr_type(AddressSpace::default());
    let void = cx.void_type();
    let i1t = cx.bool_type();
    // `no-builtins`: the optimiser must not turn the limb zeroing and the copies into `memset` / `memcpy` calls, which
    // thumbv7em would resolve to libc (`__aeabi_memset`) and wasm32 to a symbol the module does not define.
    let nobuiltins = cx.create_string_attribute("no-builtins", "");
    let mk = |name: &str, ty| {
        let f = module.add_function(name, ty, Some(Linkage::Internal));
        f.add_attribute(AttributeLoc::Function, nobuiltins);
        f
    };
    let f_mul = mk(
        "pdlang_fmt_g4_mul",
        void.fn_type(&[ptr.into(), i32t.into()], false),
    );
    let f_ge = mk(
        "pdlang_fmt_g4_ge",
        i1t.fn_type(&[ptr.into(), ptr.into()], false),
    );
    let f_sub = mk(
        "pdlang_fmt_g4_sub",
        void.fn_type(&[ptr.into(), ptr.into()], false),
    );
    let f_shr1 = mk("pdlang_fmt_g4_shr1", void.fn_type(&[ptr.into()], false));
    let f_p5 = mk(
        "pdlang_fmt_g4_p5",
        void.fn_type(&[ptr.into(), i32t.into()], false),
    );
    let f_shl = mk(
        "pdlang_fmt_g4_shl",
        void.fn_type(&[ptr.into(), i32t.into()], false),
    );
    let main = mk(
        NAME,
        i32t.fn_type(&[ptr.into(), cx.f32_type().into()], false),
    );

    let table = module.add_global(
        i32t.array_type(POW5.len() as u32),
        None,
        "pdlang_fmt_g4_pow5",
    );
    table.set_linkage(Linkage::Private);
    table.set_constant(true);
    table.set_alignment(4);
    let vals: Vec<_> = POW5
        .iter()
        .map(|v| i32t.const_int(*v as u64, false))
        .collect();
    table.set_initializer(&i32t.const_array(&vals));

    build_mul(module, f_mul);
    build_ge(module, f_ge);
    build_sub(module, f_sub);
    build_shr1(module, f_shr1);
    build_p5(module, f_p5, f_mul, table.as_pointer_value());
    build_shl(module, f_shl, f_mul);
    build_main(module, main, [f_mul, f_ge, f_sub, f_shr1, f_p5, f_shl]);
    main
}

/// A builder with the small vocabulary the formatter needs.
struct Bx<'ctx> {
    cx: ContextRef<'ctx>,
    b: Builder<'ctx>,
    f: FunctionValue<'ctx>,
    i8t: IntType<'ctx>,
    i32t: IntType<'ctx>,
    i64t: IntType<'ctx>,
}

impl<'ctx> Bx<'ctx> {
    /// A builder at the end of a new entry block of `f`.
    fn new(module: &Module<'ctx>, f: FunctionValue<'ctx>) -> Self {
        let cx = module.get_context();
        let b = cx.create_builder();
        let entry = cx.append_basic_block(f, "entry");
        b.position_at_end(entry);
        Bx {
            i8t: cx.i8_type(),
            i32t: cx.i32_type(),
            i64t: cx.i64_type(),
            cx,
            b,
            f,
        }
    }
    fn c32(&self, v: i64) -> IntValue<'ctx> {
        self.i32t.const_int(v as u64, true)
    }
    fn c8(&self, v: u8) -> IntValue<'ctx> {
        self.i8t.const_int(v as u64, false)
    }
    fn add(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_add(a, b, "").unwrap()
    }
    fn sub(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_sub(a, b, "").unwrap()
    }
    fn mul(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_mul(a, b, "").unwrap()
    }
    fn and(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_and(a, b, "").unwrap()
    }
    fn or(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_or(a, b, "").unwrap()
    }
    fn not(&self, a: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_not(a, "").unwrap()
    }
    fn shl(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_left_shift(a, b, "").unwrap()
    }
    fn lshr(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_right_shift(a, b, false, "").unwrap()
    }
    fn ashr(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_right_shift(a, b, true, "").unwrap()
    }
    fn udiv(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_unsigned_div(a, b, "").unwrap()
    }
    fn urem(&self, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_unsigned_rem(a, b, "").unwrap()
    }
    fn cmp(&self, p: P, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_compare(p, a, b, "").unwrap()
    }
    fn sel(&self, c: IntValue<'ctx>, a: IntValue<'ctx>, b: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_select(c, a, b, "").unwrap().into_int_value()
    }
    fn zext64(&self, a: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_z_extend(a, self.i64t, "").unwrap()
    }
    fn trunc32(&self, a: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_truncate(a, self.i32t, "").unwrap()
    }
    fn trunc8(&self, a: IntValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_int_truncate(a, self.i8t, "").unwrap()
    }
    /// A stack slot of `ty`, allocated in the entry block (so a loop does not grow the stack).
    fn slot(&self, ty: impl inkwell::types::BasicType<'ctx>) -> PointerValue<'ctx> {
        let eb = self.cx.create_builder();
        let entry = self.f.get_first_basic_block().unwrap();
        match entry.get_first_instruction() {
            Some(i) => eb.position_before(&i),
            None => eb.position_at_end(entry),
        }
        eb.build_alloca(ty, "").unwrap()
    }
    fn ld(&self, p: PointerValue<'ctx>) -> IntValue<'ctx> {
        self.b
            .build_load(self.i32t, p, "")
            .unwrap()
            .into_int_value()
    }
    fn ld8(&self, p: PointerValue<'ctx>) -> IntValue<'ctx> {
        self.b.build_load(self.i8t, p, "").unwrap().into_int_value()
    }
    fn st(&self, p: PointerValue<'ctx>, v: IntValue<'ctx>) {
        self.b.build_store(p, v).unwrap();
    }
    /// `&base[i]` of 32-bit elements.
    fn at32(&self, base: PointerValue<'ctx>, i: IntValue<'ctx>) -> PointerValue<'ctx> {
        unsafe { self.b.build_in_bounds_gep(self.i32t, base, &[i], "") }.unwrap()
    }
    /// `&base[i]` of bytes.
    fn at8(&self, base: PointerValue<'ctx>, i: IntValue<'ctx>) -> PointerValue<'ctx> {
        unsafe { self.b.build_in_bounds_gep(self.i8t, base, &[i], "") }.unwrap()
    }
    fn limb(&self, base: PointerValue<'ctx>, i: u32) -> PointerValue<'ctx> {
        self.at32(base, self.c32(i as i64))
    }
    fn param(&self, i: u32) -> BasicValueEnum<'ctx> {
        self.f.get_nth_param(i).unwrap()
    }
    fn block(&self, name: &str) -> inkwell::basic_block::BasicBlock<'ctx> {
        self.cx.append_basic_block(self.f, name)
    }
    /// Branch to `to` unless the current block already ends in a `ret` / `br`.
    fn close(&self, to: inkwell::basic_block::BasicBlock<'ctx>) {
        if self
            .b
            .get_insert_block()
            .unwrap()
            .get_terminator()
            .is_none()
        {
            self.b.build_unconditional_branch(to).unwrap();
        }
    }
    fn if_(&self, c: IntValue<'ctx>, t: impl FnOnce(&Self)) {
        self.if_else(c, t, |_| {});
    }
    fn if_else(&self, c: IntValue<'ctx>, t: impl FnOnce(&Self), e: impl FnOnce(&Self)) {
        let (tb, eb, jb) = (self.block("t"), self.block("e"), self.block("j"));
        self.b.build_conditional_branch(c, tb, eb).unwrap();
        self.b.position_at_end(tb);
        t(self);
        self.close(jb);
        self.b.position_at_end(eb);
        e(self);
        self.close(jb);
        self.b.position_at_end(jb);
    }
    /// `while cond() { body() }`; `cond` runs in the loop head.
    fn while_(&self, cond: impl FnOnce(&Self) -> IntValue<'ctx>, body: impl FnOnce(&Self)) {
        let (hb, bb, xb) = (self.block("h"), self.block("b"), self.block("x"));
        self.b.build_unconditional_branch(hb).unwrap();
        self.b.position_at_end(hb);
        let c = cond(self);
        self.b.build_conditional_branch(c, bb, xb).unwrap();
        self.b.position_at_end(bb);
        body(self);
        self.close(hb);
        self.b.position_at_end(xb);
    }
    /// Call `f` (an internal helper) with `args`.
    fn call(
        &self,
        f: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Option<IntValue<'ctx>> {
        self.b
            .build_call(f, args, "")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .map(|v| v.into_int_value())
    }
}

use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum};

/// `mul(a, s)`: `a *= s` over the limbs (the carry out of the top limb is dropped).
fn build_mul<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let s = g.zext64(g.param(1).into_int_value());
    let mut carry = g.i64t.const_zero();
    for i in 0..LIMBS {
        let p = g.limb(a, i);
        let t = g.add(g.mul(g.zext64(g.ld(p)), s), carry);
        g.st(p, g.trunc32(t));
        carry = g.lshr(t, g.i64t.const_int(32, false));
    }
    g.b.build_return(None).unwrap();
}

/// `ge(a, b)`: `a >= b` as unsigned big numbers.
fn build_ge<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let b = g.param(1).into_pointer_value();
    let mut res = g.cx.bool_type().const_int(1, false);
    for i in 0..LIMBS {
        let (x, y) = (g.ld(g.limb(a, i)), g.ld(g.limb(b, i)));
        let gt = g.cmp(P::UGT, x, y);
        let eq = g.cmp(P::EQ, x, y);
        res = g.or(gt, g.and(eq, res));
    }
    g.b.build_return(Some(&res)).unwrap();
}

/// `sub(a, b)`: `a -= b` (`a >= b`).
fn build_sub<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let b = g.param(1).into_pointer_value();
    let mut borrow = g.i64t.const_zero();
    for i in 0..LIMBS {
        let pa = g.limb(a, i);
        let t = g.sub(
            g.sub(g.zext64(g.ld(pa)), g.zext64(g.ld(g.limb(b, i)))),
            borrow,
        );
        g.st(pa, g.trunc32(t));
        borrow = g.and(
            g.lshr(t, g.i64t.const_int(32, false)),
            g.i64t.const_int(1, false),
        );
    }
    g.b.build_return(None).unwrap();
}

/// `shr1(a)`: `a >>= 1`.
fn build_shr1<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let one = g.c32(1);
    for i in 0..LIMBS {
        let cur = g.lshr(g.ld(g.limb(a, i)), one);
        let hi = if i + 1 < LIMBS {
            g.shl(g.ld(g.limb(a, i + 1)), g.c32(31))
        } else {
            g.c32(0)
        };
        g.st(g.limb(a, i), g.or(cur, hi));
    }
    g.b.build_return(None).unwrap();
}

/// `p5(a, j)`: `a *= 5^j` (`0 <= j`): `5^13` per step, then the table entry of the rest.
fn build_p5<'ctx>(
    module: &Module<'ctx>,
    f: FunctionValue<'ctx>,
    mul: FunctionValue<'ctx>,
    table: PointerValue<'ctx>,
) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let j = g.slot(g.i32t);
    g.st(j, g.param(1).into_int_value());
    g.while_(
        |g| g.cmp(P::UGE, g.ld(j), g.c32(13)),
        |g| {
            g.call(mul, &[a.into(), g.c32(POW5[13] as i64).into()]);
            g.st(j, g.sub(g.ld(j), g.c32(13)));
        },
    );
    let s = g.ld(g.at32(table, g.ld(j)));
    g.call(mul, &[a.into(), s.into()]);
    g.b.build_return(None).unwrap();
}

/// `shl(a, n)`: `a <<= n` (`0 <= n`), by multiplying with `2^min(n, 31)` until `n` is spent.
fn build_shl<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>, mul: FunctionValue<'ctx>) {
    let g = Bx::new(module, f);
    let a = g.param(0).into_pointer_value();
    let n = g.slot(g.i32t);
    g.st(n, g.param(1).into_int_value());
    g.while_(
        |g| g.cmp(P::UGT, g.ld(n), g.c32(0)),
        |g| {
            let nv = g.ld(n);
            let c = g.sel(g.cmp(P::UGT, nv, g.c32(31)), g.c32(31), nv);
            g.call(mul, &[a.into(), g.shl(g.c32(1), c).into()]);
            g.st(n, g.sub(nv, c));
        },
    );
    g.b.build_return(None).unwrap();
}

/// The formatter itself.
fn build_main<'ctx>(module: &Module<'ctx>, f: FunctionValue<'ctx>, h: [FunctionValue<'ctx>; 6]) {
    let [f_mul, f_ge, f_sub, f_shr1, f_p5, f_shl] = h;
    let g = Bx::new(module, f);
    let dst = g.param(0).into_pointer_value();
    let v = g.param(1).into_float_value();
    let bits = g.b.build_bit_cast(v, g.i32t, "").unwrap().into_int_value();
    let pos = g.slot(g.i32t);
    g.st(pos, g.c32(0));
    let put = |g: &Bx<'ctx>, c: IntValue<'ctx>| {
        let p = g.ld(pos);
        g.st(g.at8(dst, p), c);
        g.st(pos, g.add(p, g.c32(1)));
    };
    let putc = |g: &Bx<'ctx>, c: u8| put(g, g.c8(c));
    let finish = |g: &Bx<'ctx>| {
        let n = g.ld(pos);
        g.b.build_return(Some(&n)).unwrap();
    };

    let e = g.and(g.lshr(bits, g.c32(23)), g.c32(255));
    let frac = g.and(bits, g.c32(0x7f_ffff));
    let neg = g.cmp(P::NE, g.lshr(bits, g.c32(31)), g.c32(0));
    g.if_(neg, |g| putc(g, b'-'));
    // inf, nan
    g.if_(g.cmp(P::EQ, e, g.c32(255)), |g| {
        g.if_else(
            g.cmp(P::EQ, frac, g.c32(0)),
            |g| {
                putc(g, b'i');
                putc(g, b'n');
                putc(g, b'f');
            },
            |g| {
                putc(g, b'n');
                putc(g, b'a');
                putc(g, b'n');
            },
        );
        finish(g);
    });
    // zero
    g.if_(
        g.and(g.cmp(P::EQ, e, g.c32(0)), g.cmp(P::EQ, frac, g.c32(0))),
        |g| {
            putc(g, b'0');
            finish(g);
        },
    );

    // v = m * 2^k, bit 23 of m set.
    let m = g.slot(g.i32t);
    let k = g.slot(g.i32t);
    let sub = g.cmp(P::EQ, e, g.c32(0));
    g.st(m, g.sel(sub, frac, g.or(frac, g.c32(0x80_0000))));
    g.st(k, g.sel(sub, g.c32(-149), g.sub(e, g.c32(150))));
    g.while_(
        |g| g.cmp(P::ULT, g.ld(m), g.c32(0x80_0000)),
        |g| {
            g.st(m, g.shl(g.ld(m), g.c32(1)));
            g.st(k, g.sub(g.ld(k), g.c32(1)));
        },
    );
    // d: an upper bound of floor(log10 v) that is at most one too high.
    let e2p1 = g.add(g.ld(k), g.c32(24));
    let d = g.slot(g.i32t);
    g.st(d, g.ashr(g.mul(e2p1, g.c32(78913)), g.c32(18)));

    let arr = g.i32t.array_type(LIMBS);
    let (a, b, t) = (g.slot(arr), g.slot(arr), g.slot(arr));
    let n = g.slot(g.i32t);
    let i = g.slot(g.i32t);
    let (head, done) = (g.block("est"), g.block("estdone"));
    g.b.build_unconditional_branch(head).unwrap();
    g.b.position_at_end(head);
    {
        let p = g.sub(g.c32(3), g.ld(d));
        let s = g.add(g.ld(k), p);
        for l in 0..LIMBS {
            g.st(g.limb(a, l), if l == 0 { g.ld(m) } else { g.c32(0) });
            g.st(g.limb(b, l), g.c32(if l == 0 { 1 } else { 0 }));
        }
        g.if_else(
            g.cmp(P::SGE, p, g.c32(0)),
            |g| {
                g.call(f_p5, &[a.into(), p.into()]);
            },
            |g| {
                g.call(f_p5, &[b.into(), g.sub(g.c32(0), p).into()]);
            },
        );
        g.if_else(
            g.cmp(P::SGE, s, g.c32(0)),
            |g| {
                g.call(f_shl, &[a.into(), s.into()]);
            },
            |g| {
                g.call(f_shl, &[b.into(), g.sub(g.c32(0), s).into()]);
            },
        );
        for l in 0..LIMBS {
            g.st(g.limb(t, l), g.ld(g.limb(b, l)));
        }
        g.call(f_mul, &[t.into(), g.c32(1 << 13).into()]);
        g.st(n, g.c32(0));
        g.st(i, g.c32(13));
        g.while_(
            |g| g.cmp(P::SGE, g.ld(i), g.c32(0)),
            |g| {
                let ge = g.call(f_ge, &[a.into(), t.into()]).unwrap();
                g.if_(ge, |g| {
                    g.call(f_sub, &[a.into(), t.into()]);
                    g.st(n, g.or(g.ld(n), g.shl(g.c32(1), g.ld(i))));
                });
                g.if_(g.cmp(P::SGT, g.ld(i), g.c32(0)), |g| {
                    g.call(f_shr1, &[t.into()]);
                });
                g.st(i, g.sub(g.ld(i), g.c32(1)));
            },
        );
        // The estimate was one too high: Q < 1000.
        let low = g.cmp(P::ULT, g.ld(n), g.c32(1000));
        g.if_(low, |g| g.st(d, g.sub(g.ld(d), g.c32(1))));
        g.b.build_conditional_branch(low, head, done).unwrap();
    }
    g.b.position_at_end(done);
    // Round half to even on 2 * remainder against B.
    g.call(f_mul, &[a.into(), g.c32(2).into()]);
    let cge = g.call(f_ge, &[a.into(), b.into()]).unwrap();
    let cle = g.call(f_ge, &[b.into(), a.into()]).unwrap();
    let odd = g.and(g.ld(n), g.c32(1));
    let odd = g.cmp(P::NE, odd, g.c32(0));
    let up = g.and(cge, g.or(g.not(cle), odd));
    g.st(
        n,
        g.add(g.ld(n), g.b.build_int_z_extend(up, g.i32t, "").unwrap()),
    );
    g.if_(g.cmp(P::EQ, g.ld(n), g.c32(10000)), |g| {
        g.st(n, g.c32(1000));
        g.st(d, g.add(g.ld(d), g.c32(1)));
    });

    // Digits, trailing zeros dropped.
    let dig = g.slot(g.i8t.array_type(4));
    let nv = g.ld(n);
    for (idx, div) in [(0u32, 1000), (1, 100), (2, 10), (3, 1)] {
        let q = g.urem(g.udiv(nv, g.c32(div)), g.c32(10));
        g.st(
            g.at8(dig, g.c32(idx as i64)),
            g.trunc8(g.add(q, g.c32(b'0' as i64))),
        );
    }
    let nd = g.slot(g.i32t);
    g.st(nd, g.c32(4));
    g.while_(
        |g| {
            let nv = g.ld(nd);
            let last = g.ld8(g.at8(dig, g.sub(nv, g.c32(1))));
            g.and(g.cmp(P::UGT, nv, g.c32(1)), g.cmp(P::EQ, last, g.c8(b'0')))
        },
        |g| g.st(nd, g.sub(g.ld(nd), g.c32(1))),
    );
    let digit = |g: &Bx<'ctx>, j: IntValue<'ctx>| g.ld8(g.at8(dig, j));
    let x = g.ld(d);
    let nd_v = g.ld(nd);
    let expo = g.or(g.cmp(P::SLT, x, g.c32(-4)), g.cmp(P::SGE, x, g.c32(4)));
    g.if_else(
        expo,
        |g| {
            put(g, digit(g, g.c32(0)));
            g.if_(g.cmp(P::UGT, nd_v, g.c32(1)), |g| {
                putc(g, b'.');
                g.st(i, g.c32(1));
                g.while_(
                    |g| g.cmp(P::ULT, g.ld(i), nd_v),
                    |g| {
                        put(g, digit(g, g.ld(i)));
                        g.st(i, g.add(g.ld(i), g.c32(1)));
                    },
                );
            });
            putc(g, b'e');
            let xneg = g.cmp(P::SLT, x, g.c32(0));
            put(g, g.sel(xneg, g.c8(b'-'), g.c8(b'+')));
            let ax = g.sel(xneg, g.sub(g.c32(0), x), x);
            let tens = g.udiv(ax, g.c32(10));
            let ones = g.urem(ax, g.c32(10));
            put(g, g.trunc8(g.add(tens, g.c32(b'0' as i64))));
            put(g, g.trunc8(g.add(ones, g.c32(b'0' as i64))));
        },
        |g| {
            g.if_else(
                g.cmp(P::SGE, x, g.c32(0)),
                |g| {
                    g.st(i, g.c32(0));
                    g.while_(
                        |g| g.cmp(P::SLE, g.ld(i), x),
                        |g| {
                            let iv = g.ld(i);
                            let has = g.cmp(P::ULT, iv, nd_v);
                            put(g, g.sel(has, digit(g, iv), g.c8(b'0')));
                            g.st(i, g.add(iv, g.c32(1)));
                        },
                    );
                    let x1 = g.add(x, g.c32(1));
                    g.if_(g.cmp(P::UGT, nd_v, x1), |g| {
                        putc(g, b'.');
                        g.st(i, x1);
                        g.while_(
                            |g| g.cmp(P::ULT, g.ld(i), nd_v),
                            |g| {
                                put(g, digit(g, g.ld(i)));
                                g.st(i, g.add(g.ld(i), g.c32(1)));
                            },
                        );
                    });
                },
                |g| {
                    putc(g, b'0');
                    putc(g, b'.');
                    g.st(i, g.c32(0));
                    g.while_(
                        |g| g.cmp(P::SLT, g.ld(i), g.sub(g.c32(-1), x)),
                        |g| {
                            putc(g, b'0');
                            g.st(i, g.add(g.ld(i), g.c32(1)));
                        },
                    );
                    g.st(i, g.c32(0));
                    g.while_(
                        |g| g.cmp(P::ULT, g.ld(i), nd_v),
                        |g| {
                            put(g, digit(g, g.ld(i)));
                            g.st(i, g.add(g.ld(i), g.c32(1)));
                        },
                    );
                },
            );
        },
    );
    finish(&g);
}
