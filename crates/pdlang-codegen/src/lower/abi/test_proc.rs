//! Test helpers for the ctx ABI's process entry points, which take one buffer pointer per channel
//! (`pdlang_process(ctx, out, n)`: `out[0]` = L, `out[1]` = R). Most tests keep one planar buffer (L in
//! `[0, n)`, R in `[n, 2n)`; input channel c in `[c*n, c*n + n)`): these helpers pass that buffer's
//! channel pointers, so each test's indexing and expected values stay as they are.

use inkwell::execution_engine::{ExecutionEngine, FunctionLookupError, JitFunction};

mod jitsym_tests;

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

/// One atom a host hook received (include/pdlang.h's `pdlang_atom`: type 0 bang, 1 float, 2 symbol).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum HostAtom {
    Bang,
    Float(f32),
    Symbol(String),
}

/// One call of a host hook, as the hooks [`map_jit_symbols`] maps record it (include/pdlang.h "The host hooks").
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum HostCall {
    /// `pdlang_host_print(ctx, label, ts, atoms, n)`.
    Print {
        label: String,
        ts: u32,
        atoms: Vec<HostAtom>,
    },
    /// `pdlang_host_print_str(ctx, ts, s)`.
    PrintStr { ts: u32, s: String },
    /// `pdlang_host_send(ctx, send, ts, atoms, n)`: `send` is the send's descriptor index.
    Send {
        send: i32,
        ts: u32,
        atoms: Vec<HostAtom>,
    },
    /// `pdlang_host_gui(ctx, index, ts, atoms, n)`.
    Gui {
        index: i32,
        ts: u32,
        atoms: Vec<HostAtom>,
    },
    /// `pdlang_host_load(ctx, dir, name, ...)`: the recording hook loads nothing and returns non-zero.
    Load { dir: String, name: String },
}

impl HostCall {
    /// A print's `(label, atoms)`, `None` for any other call.
    pub(crate) fn print(&self) -> Option<(&str, &[HostAtom])> {
        match self {
            HostCall::Print { label, atoms, .. } => Some((label, atoms)),
            _ => None,
        }
    }
}

thread_local! {
    /// The host calls the recording hooks took on this thread, oldest first ([`take_host_calls`]).
    static HOST_CALLS: std::cell::RefCell<Vec<HostCall>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The host calls the recording hooks took on this thread since the last call, oldest first. A JIT-compiled module
/// calls its hooks on the thread that calls it, so tests on other threads do not mix in.
pub(crate) fn take_host_calls() -> Vec<HostCall> {
    HOST_CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

fn record(call: HostCall) {
    HOST_CALLS.with(|c| c.borrow_mut().push(call));
}

/// A C string the module passed, `""` for null.
///
/// # Safety
/// `p` is null or a NUL-terminated string.
unsafe fn c_text(p: *const std::os::raw::c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the caller's contract.
    unsafe { std::ffi::CStr::from_ptr(p) }
        .to_string_lossy()
        .into_owned()
}

/// The `n` atoms at `a`.
///
/// # Safety
/// `a` holds `n` `pdlang_atom`s (or `n <= 0`), each symbol a NUL-terminated string.
unsafe fn atoms(a: *const crate::lower::test_send::Atom, n: i32) -> Vec<HostAtom> {
    if n <= 0 || a.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller's contract.
    let raw = unsafe { std::slice::from_raw_parts(a, n as usize) };
    raw.iter()
        .map(|x| match x.ty {
            0 => HostAtom::Bang,
            1 => HostAtom::Float(x.f),
            // SAFETY: a symbol atom's `s` is a NUL-terminated string.
            2 => HostAtom::Symbol(unsafe { c_text(x.s) }),
            t => panic!("host hook: atom of unknown type {t}"),
        })
        .collect()
}

extern "C" fn hook_print(
    _ctx: *mut u8,
    label: *const std::os::raw::c_char,
    ts: u32,
    a: *const crate::lower::test_send::Atom,
    n: i32,
) {
    // SAFETY: include/pdlang.h's `pdlang_host_print` contract.
    let (label, atoms) = unsafe { (c_text(label), atoms(a, n)) };
    record(HostCall::Print { label, ts, atoms });
}

extern "C" fn hook_print_str(_ctx: *mut u8, ts: u32, s: *const std::os::raw::c_char) {
    // SAFETY: include/pdlang.h's `pdlang_host_print_str` contract.
    let s = unsafe { c_text(s) };
    record(HostCall::PrintStr { ts, s });
}

extern "C" fn hook_send(
    _ctx: *mut u8,
    send: i32,
    ts: u32,
    a: *const crate::lower::test_send::Atom,
    n: i32,
) {
    // SAFETY: include/pdlang.h's `pdlang_host_send` contract.
    let atoms = unsafe { atoms(a, n) };
    record(HostCall::Send { send, ts, atoms });
}

extern "C" fn hook_gui(
    _ctx: *mut u8,
    index: i32,
    ts: u32,
    a: *const crate::lower::test_send::Atom,
    n: i32,
) {
    // SAFETY: include/pdlang.h's `pdlang_host_gui` contract.
    let atoms = unsafe { atoms(a, n) };
    record(HostCall::Gui { index, ts, atoms });
}

#[allow(clippy::too_many_arguments)]
extern "C" fn hook_load(
    _ctx: *mut u8,
    dir: *const std::os::raw::c_char,
    name: *const std::os::raw::c_char,
    _skip: u32,
    _max_frames: u32,
    _ntables: i32,
    _tables: *mut u8,
    _result: *mut u8,
) -> i32 {
    // SAFETY: include/pdlang.h's `pdlang_host_load` contract.
    let (dir, name) = unsafe { (c_text(dir), c_text(name)) };
    record(HostCall::Load { dir, name });
    1
}

/// The recording hook of a host-defined hook (include/pdlang.h "The host hooks"), by its import's name.
fn host_hook(name: &str) -> Option<usize> {
    Some(match name {
        "pdlang_host_print" => hook_print as *const () as usize,
        "pdlang_host_print_str" => hook_print_str as *const () as usize,
        "pdlang_host_send" => hook_send as *const () as usize,
        "pdlang_host_gui" => hook_gui as *const () as usize,
        "pdlang_host_load" => hook_load as *const () as usize,
        _ => return None,
    })
}

/// Map every function `m` declares but does not define, so a JIT run calls no unresolved symbol. MCJIT reports no
/// error for a called declaration it cannot resolve: the symbol's address is 0 and the object's other external
/// calls are left unlinked too, so the run SIGSEGVs at its first external call (a `memset` the lowering's
/// `llvm.memset` becomes, in `pdlang_init`), even when the unresolved call is never reached. Each host
/// hook (`pdlang_host_print`, `_print_str`, `_send`, `_gui`, `_load`) gets its recording hook ([`take_host_calls`]),
/// each `-fmath=host` import `pdlang_<f>` libm's `<f>` from this process; an LLVM intrinsic (`llvm.*`) and a symbol
/// this process defines (libm's `ldexpf`, ...) stay as they are. Any other declaration panics, naming it. Returns
/// the names of the hooks mapped. Call it after `create_jit_execution_engine` and before the first function lookup.
pub(crate) fn map_jit_symbols<'ctx>(
    m: &inkwell::module::Module<'ctx>,
    ee: &ExecutionEngine<'ctx>,
) -> Vec<String> {
    // MCJIT resolves the rest in the process's own symbols: make them searchable here too.
    inkwell::support::load_visible_symbols();
    let mut hooks = Vec::new();
    let mut unresolved = Vec::new();
    for f in m.get_functions().filter(|f| f.count_basic_blocks() == 0) {
        let name = f.get_name().to_string_lossy().into_owned();
        if let Some(addr) = host_hook(&name) {
            ee.add_global_mapping(&f, addr);
            hooks.push(name);
        } else if name.starts_with("llvm.")
            || inkwell::support::search_for_address_of_symbol(&name).is_some()
        {
        } else if let Some(addr) = name
            .strip_prefix("pdlang_")
            .and_then(inkwell::support::search_for_address_of_symbol)
        {
            ee.add_global_mapping(&f, addr);
        } else {
            unresolved.push(name);
        }
    }
    assert!(
        unresolved.is_empty(),
        "JIT module declares {unresolved:?}, which is neither a host hook, an LLVM intrinsic nor a symbol of this \
         process: a call of it would jump to address 0"
    );
    hooks
}

/// A JIT engine for `m` with every declaration mapped ([`map_jit_symbols`]).
pub(crate) fn jit_engine<'ctx>(m: &inkwell::module::Module<'ctx>) -> ExecutionEngine<'ctx> {
    let ee = m
        .create_jit_execution_engine(inkwell::OptimizationLevel::None)
        .expect("jit");
    map_jit_symbols(m, &ee);
    ee
}
