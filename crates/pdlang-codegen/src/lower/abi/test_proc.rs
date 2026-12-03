//! Test helpers for the ctx ABI's process entry points, which take one buffer pointer per channel
//! (`pdlang_process(ctx, out, n)`: `out[0]` = L, `out[1]` = R). Most tests keep one planar buffer (L in
//! `[0, n)`, R in `[n, 2n)`; input channel c in `[c*n, c*n + n)`): these helpers pass that buffer's
//! channel pointers, so each test's indexing and expected values stay as they are.

use inkwell::execution_engine::{ExecutionEngine, FunctionLookupError, JitFunction};

/// `void pdlang_process(void *ctx, float *const *out, int32_t n)`.
pub(crate) type ProcFn = unsafe extern "C" fn(*mut u8, *const *mut f32, i32);
/// `void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n)`.
pub(crate) type ProcInFn = unsafe extern "C" fn(*mut u8, *const *const f32, *const *mut f32, i32);

/// The channel pointers of a planar buffer of `chans` channels of `n` floats each.
fn planar_ptrs<T>(buf: *mut T, n: i32, chans: usize) -> Vec<*mut T> {
    let n = n.max(0) as usize;
    // `wrapping_add`: the pointers are only formed here; the module reads or writes `n` floats from each.
    (0..chans).map(|c| buf.wrapping_add(c * n)).collect()
}

/// A JIT-compiled `pdlang_process`, called with a planar output buffer.
pub(crate) struct PlanarProc<'ctx>(JitFunction<'ctx, ProcFn>);

impl<'ctx> PlanarProc<'ctx> {
    /// Look up `pdlang_process` in `ee`, the process entry point of a patch WITHOUT audio input: for a patch with
    /// an `adc~` (`pdlang_num_inputs() > 0`) this is `FunctionNotFound`, since its `pdlang_process` only runs
    /// `pdlang_process_in` on silence, so a test that takes whichever entry point the patch has gets
    /// `pdlang_process_in` ([`PlanarProcIn`]). [`Self::get_any`] takes that stub too.
    pub(crate) fn get(ee: &ExecutionEngine<'ctx>) -> Result<Self, FunctionLookupError> {
        type NumFn = unsafe extern "C" fn() -> i32;
        // SAFETY: the ctx ABI's `pdlang_num_inputs` has the signature `NumFn`.
        let nin = unsafe { ee.get_function::<NumFn>("pdlang_num_inputs") }
            .map(|f| unsafe { f.call() })
            .unwrap_or(0);
        if nin > 0 {
            return Err(FunctionLookupError::FunctionNotFound);
        }
        Self::get_any(ee)
    }

    /// Look up `pdlang_process` in `ee`, whatever the patch's input count.
    pub(crate) fn get_any(ee: &ExecutionEngine<'ctx>) -> Result<Self, FunctionLookupError> {
        // SAFETY: the ctx ABI's `pdlang_process` has the signature `ProcFn`.
        unsafe { ee.get_function::<ProcFn>("pdlang_process") }.map(Self)
    }

    /// Render `n` frames into the planar `out` (`2 * n` floats: L then R).
    ///
    /// # Safety
    /// `ctx` is an initialised ctx of this module and `out` holds `2 * n` floats.
    pub(crate) unsafe fn call(&self, ctx: *mut u8, out: *mut f32, n: i32) {
        let ptrs = planar_ptrs(out, n, 2);
        // SAFETY: the caller's contract; `ptrs` holds the two channel pointers.
        unsafe { self.0.call(ctx, ptrs.as_ptr(), n) }
    }
}

/// A JIT-compiled `pdlang_process_in`, called with planar input and output buffers.
pub(crate) struct PlanarProcIn<'ctx>(JitFunction<'ctx, ProcInFn>);

impl<'ctx> PlanarProcIn<'ctx> {
    /// Look up `pdlang_process_in` in `ee`.
    pub(crate) fn get(ee: &ExecutionEngine<'ctx>) -> Result<Self, FunctionLookupError> {
        // SAFETY: the ctx ABI's `pdlang_process_in` has the signature `ProcInFn`.
        unsafe { ee.get_function::<ProcInFn>("pdlang_process_in") }.map(Self)
    }

    /// Render `n` frames: input channel c from `inp[c*n ..]` for c < `nin`, into the planar `out` (L then R).
    ///
    /// # Safety
    /// `ctx` is an initialised ctx of this module, `inp` holds `nin * n` floats, `out` holds `2 * n` floats.
    pub(crate) unsafe fn call(
        &self,
        ctx: *mut u8,
        inp: *const f32,
        nin: usize,
        out: *mut f32,
        n: i32,
    ) {
        let ins: Vec<*const f32> = planar_ptrs(inp.cast_mut(), n, nin)
            .into_iter()
            .map(|p| p.cast_const())
            .collect();
        let outs = planar_ptrs(out, n, 2);
        // SAFETY: the caller's contract; `ins` and `outs` hold the channel pointers.
        unsafe { self.0.call(ctx, ins.as_ptr(), outs.as_ptr(), n) }
    }

    /// Call with explicit channel pointers (an in-place host passes an output buffer as an input).
    ///
    /// # Safety
    /// `ctx` is an initialised ctx of this module; every pointer in `ins` and `outs` holds `n` floats.
    pub(crate) unsafe fn call_chans(
        &self,
        ctx: *mut u8,
        ins: &[*const f32],
        outs: &[*mut f32; 2],
        n: i32,
    ) {
        // SAFETY: the caller's contract.
        unsafe { self.0.call(ctx, ins.as_ptr(), outs.as_ptr(), n) }
    }
}

/// Is `name` in `m` the stub of an entry point the patch does not use (`pdlang_send` without a host receiver,
/// `pdlang_param_info` without host parameters): one block, `ret i32 0`. `None` when `m` lacks `name`, which
/// a ctx module never does.
pub(crate) fn is_zero_stub(m: &inkwell::module::Module<'_>, name: &str) -> Option<bool> {
    use inkwell::values::AnyValue;
    let f = m.get_function(name)?;
    let ir = f.print_to_string().to_string();
    let body: Vec<&str> = ir
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
        .collect();
    // `define ... {`, `entry:`, `ret i32 0`, `}`.
    Some(body.len() == 4 && body[2] == "ret i32 0")
}
