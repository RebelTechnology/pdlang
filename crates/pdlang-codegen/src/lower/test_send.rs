//! Test helper for the ctx ABI's host message input by descriptor index (docs/STATE-ABI.md "Host message input",
//! "By descriptor index"): `pdlang_send(ctx, receiver, delay_ms, atoms, n)` takes the index of an input entry of
//! `pdlang_param_info` (type 0, 2 or 4). [`HostSend`] reads the descriptor once, finds an input entry by name or by
//! hvcc's hash of its name (which the host computes, as `tests/host.c` does: `entry_index`, `hash_index`), and sends
//! floats (type-1 atoms) or a bang (`n == 0`) to it.

use inkwell::execution_engine::{ExecutionEngine, FunctionLookupError, JitFunction};
use std::os::raw::c_char;

/// include/pdlang.h's `pdlang_atom`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Atom {
    /// 0 bang, 1 float, 2 symbol.
    pub(crate) ty: u32,
    pub(crate) f: f32,
    pub(crate) s: *const c_char,
}

impl Atom {
    /// A float atom (type 1).
    pub(crate) fn float(f: f32) -> Self {
        Atom {
            ty: 1,
            f,
            s: std::ptr::null(),
        }
    }
}

/// include/pdlang.h's `pdlang_param_info_t`.
#[repr(C)]
pub(crate) struct Info {
    pub(crate) name: *const c_char,
    pub(crate) ty: i32,
    pub(crate) min: f32,
    pub(crate) max: f32,
    pub(crate) def: f32,
    pub(crate) raw: *const c_char,
    pub(crate) vtype: *const c_char,
}

/// `int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n)`.
pub(crate) type SendFn = unsafe extern "C" fn(*mut u8, i32, f64, *const Atom, i32) -> i32;
/// `int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info)`.
pub(crate) type InfoFn = unsafe extern "C" fn(i32, *mut Info) -> i32;

/// One descriptor entry: name, type, and hvcc's hash of the name (computed here, not read from the descriptor).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) hash: u32,
    pub(crate) ty: i32,
}

impl Entry {
    /// An input entry: a parameter in (0), an event in (2) or a receive in (4).
    pub(crate) fn is_input(&self) -> bool {
        matches!(self.ty, 0 | 2 | 4)
    }
}

/// A JIT-compiled `pdlang_send` and the module's descriptor.
pub(crate) struct HostSend<'ctx> {
    send: JitFunction<'ctx, SendFn>,
    entries: Vec<Entry>,
}

impl<'ctx> HostSend<'ctx> {
    /// Look up `pdlang_send` and `pdlang_param_info` in `ee` and read the descriptor (a static table: no ctx needed).
    pub(crate) fn get(ee: &ExecutionEngine<'ctx>) -> Result<Self, FunctionLookupError> {
        // SAFETY: the ctx ABI's signatures (include/pdlang.h).
        let send = unsafe { ee.get_function::<SendFn>("pdlang_send") }?;
        let info = unsafe { ee.get_function::<InfoFn>("pdlang_param_info") }?;
        // SAFETY: a null info asks for the entry count; each index below it fills `e`, its strings static.
        let n = unsafe { info.call(0, std::ptr::null_mut()) };
        let entries = (0..n)
            .map(|i| {
                let mut e: Info = unsafe { std::mem::zeroed() };
                assert_eq!(unsafe { info.call(i, &mut e) }, n, "pdlang_param_info({i})");
                let name = unsafe { std::ffi::CStr::from_ptr(e.name) }
                    .to_string_lossy()
                    .into_owned();
                Entry {
                    hash: pdlang_control::control::hv_hash_str(&name),
                    name,
                    ty: e.ty,
                }
            })
            .collect();
        Ok(HostSend { send, entries })
    }

    /// The descriptor, by index.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The index of the input entry named `name`.
    pub(crate) fn index_of_name(&self, name: &str) -> Option<i32> {
        self.entries
            .iter()
            .position(|e| e.is_input() && e.name == name)
            .map(|i| i as i32)
    }

    /// The index of the input entry whose hvcc hash is `hash`.
    pub(crate) fn index_of_hash(&self, hash: u32) -> Option<i32> {
        self.entries
            .iter()
            .position(|e| e.is_input() && e.hash == hash)
            .map(|i| i as i32)
    }

    /// Send `floats` (a bang when empty) to the entry at `index` after `delay_ms`; the call's answer (1 queued).
    ///
    /// # Safety
    /// `ctx` is an initialised ctx of this module.
    pub(crate) unsafe fn send(
        &self,
        ctx: *mut u8,
        index: i32,
        delay_ms: f64,
        floats: &[f32],
    ) -> i32 {
        let atoms: Vec<Atom> = floats.iter().map(|&f| Atom::float(f)).collect();
        // SAFETY: the caller's contract; `atoms` holds `atoms.len()` float atoms.
        unsafe {
            self.send
                .call(ctx, index, delay_ms, atoms.as_ptr(), atoms.len() as i32)
        }
    }

    /// [`Self::send`] to the input entry named `name`, which must exist.
    ///
    /// # Safety
    /// As [`Self::send`].
    pub(crate) unsafe fn send_name(
        &self,
        ctx: *mut u8,
        name: &str,
        delay_ms: f64,
        floats: &[f32],
    ) -> i32 {
        let i = self
            .index_of_name(name)
            .unwrap_or_else(|| panic!("no input entry named {name:?} in {:?}", self.entries));
        // SAFETY: the caller's contract.
        unsafe { self.send(ctx, i, delay_ms, floats) }
    }

    /// [`Self::send`] to the input entry whose hash is `hash`, which must exist.
    ///
    /// # Safety
    /// As [`Self::send`].
    pub(crate) unsafe fn send_hash(
        &self,
        ctx: *mut u8,
        hash: u32,
        delay_ms: f64,
        floats: &[f32],
    ) -> i32 {
        let i = self
            .index_of_hash(hash)
            .unwrap_or_else(|| panic!("no input entry of hash {hash:#010x} in {:?}", self.entries));
        // SAFETY: the caller's contract.
        unsafe { self.send(ctx, i, delay_ms, floats) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::build_ctx_module_from_graph_seeded;
    use inkwell::context::Context;
    use pdlang_front::pdparse;
    use std::cell::RefCell;

    thread_local! {
        static SEEN: RefCell<Vec<(String, Vec<f32>)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn print_hook(_c: *mut u8, label: *const c_char, _ts: u32, a: *const Atom, n: i32) {
        // SAFETY: the module passes a NUL-terminated label and n atoms.
        let l = unsafe { std::ffi::CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let atoms = unsafe { std::slice::from_raw_parts(a, n as usize) };
        let v = atoms.iter().filter(|x| x.ty == 1).map(|x| x.f).collect();
        SEEN.with(|s| s.borrow_mut().push((l, v)));
    }

    /// `[s o @hv_param]` imports the host output hook; its messages are not looked at here.
    extern "C" fn send_hook(_c: *mut u8, _send: i32, _ts: u32, _a: *const Atom, _n: i32) {}

    /// `[r a @hv_param] -> [print a]` and `-> [s o @hv_param]` (an output entry), `[r e @hv_event] -> [print e]`.
    const PATCH: &str =
        "#N canvas 0 0 450 300 12;\n#X obj 10 10 r a @hv_param;\n#X obj 10 40 print a;\n\
#X obj 100 10 r e @hv_event;\n#X obj 100 40 print e;\n#X obj 10 70 s o @hv_param;\n\
#X connect 0 0 1 0;\n#X connect 0 0 4 0;\n#X connect 2 0 3 0;\n";

    /// JIT [`PATCH`] in hvcc mode; `f` gets the helper, the ctx and the 64-frame process call.
    fn with_patch(f: impl FnOnce(&HostSend, *mut u8, &dyn Fn())) {
        use inkwell::targets::{InitializationConfig, Target};
        use inkwell::OptimizationLevel;
        Target::initialize_native(&InitializationConfig::default()).expect("native target");
        let ctx = Context::create();
        let p = pdparse::parse_patch_hvcc(PATCH).expect("parses");
        let m = build_ctx_module_from_graph_seeded(&ctx, "t", &p, None).expect("lowers");
        m.verify().expect("verifies");
        let ee = m
            .create_jit_execution_engine(OptimizationLevel::None)
            .expect("jit");
        ee.add_global_mapping(
            &m.get_function("pdlang_host_print").expect("print hook"),
            print_hook as *const () as usize,
        );
        ee.add_global_mapping(
            &m.get_function("pdlang_host_send").expect("send hook"),
            send_hook as *const () as usize,
        );
        type SizeFn = unsafe extern "C" fn() -> i32;
        type InitFn = unsafe extern "C" fn(*mut u8, f64);
        // SAFETY: the ctx ABI's signatures (include/pdlang.h).
        let size = unsafe { ee.get_function::<SizeFn>("pdlang_ctx_size") }.unwrap();
        let init = unsafe { ee.get_function::<InitFn>("pdlang_init") }.unwrap();
        let proc_ = crate::lower::abi::test_proc::PlanarProc::get(&ee).unwrap();
        let hs = HostSend::get(&ee).expect("pdlang_send and pdlang_param_info");
        let sz = unsafe { size.call() } as usize;
        let mut ctxbuf = vec![0u128; sz / 16];
        let cp = ctxbuf.as_mut_ptr() as *mut u8;
        let out = RefCell::new(vec![0f32; 2 * 64]);
        SEEN.with(|s| s.borrow_mut().clear());
        unsafe { init.call(cp, 48000.0) };
        let process = || unsafe { proc_.call(cp, out.borrow_mut().as_mut_ptr(), 64) };
        f(&hs, cp, &process);
    }

    fn seen() -> Vec<(String, Vec<f32>)> {
        SEEN.with(|s| s.borrow().clone())
    }

    #[test]
    fn an_input_entry_is_found_by_name_and_by_hash_and_receives_floats_and_a_bang() {
        with_patch(|hs, cp, process| {
            let a = hs.index_of_name("a").expect("a");
            let e = hs.index_of_name("e").expect("e");
            let ha = pdlang_control::control::hv_hash_str("a");
            assert_eq!(hs.index_of_hash(ha), Some(a));
            assert_eq!(unsafe { hs.send(cp, a, 0.0, &[3.5]) }, 1);
            assert_eq!(unsafe { hs.send_hash(cp, ha, 0.0, &[4.0]) }, 1);
            assert_eq!(unsafe { hs.send_name(cp, "e", 0.0, &[]) }, 1);
            assert_eq!(unsafe { hs.send(cp, e, 0.0, &[]) }, 1);
            process();
            assert_eq!(
                seen(),
                vec![
                    ("a".to_string(), vec![3.5]),
                    ("a".to_string(), vec![4.0]),
                    ("e".to_string(), vec![]),
                    ("e".to_string(), vec![]),
                ]
            );
        });
    }

    #[test]
    fn a_missing_name_or_hash_and_an_output_entry_have_no_input_index() {
        with_patch(|hs, _cp, _process| {
            assert_eq!(hs.index_of_name("nope"), None);
            assert_eq!(
                hs.index_of_hash(pdlang_control::control::hv_hash_str("nope")),
                None
            );
            // `o` is an output entry (type 1): listed, but not an input
            let o = hs.entries().iter().position(|e| e.name == "o").expect("o");
            assert_eq!(hs.entries()[o].ty, 1);
            assert_eq!(hs.index_of_name("o"), None);
            assert_eq!(hs.index_of_hash(hs.entries()[o].hash), None);
        });
    }
}
