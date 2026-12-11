//! The C externals runtime, `externals/extrt/extrt.c`, as LLVM bitcode per target, compiled by `build.rs` when
//! pdlang is built (with the clang of the LLVM pdlang links). The code generator links it into the module of a
//! patch that imports `pdlang_ext_*` before emitting the object (`pdlang_codegen::compile::write_object`), unless the
//! driver's `-fextrt=external` asks for an object that imports it. A target whose runtime could not be built (no
//! clang, no sysroot) has `None`: its objects carry no runtime, as `-fextrt=external`'s, and a host links the
//! runtime's library.

mod generated {
    include!(concat!(env!("OUT_DIR"), "/extrt_consts.inc"));
}

/// The runtime's entry-point ABI version, extrt.c's `EXTRT_ABI`: the runtime defines `pdlang_extrt_abi_<ABI>`, and
/// its definitions go in the COMDAT groups `pdlang_extrt_<ABI>.<name>`.
pub const ABI: u32 = generated::ABI;

/// The triple the native runtime was compiled for: the one pdlang itself is built for (Cargo's `TARGET`).
pub const NATIVE_TRIPLE: &str = generated::NATIVE_TRIPLE;

/// The native runtime (`None` on a Mach-O target, or with no clang).
pub const NATIVE: Option<&[u8]> = generated::NATIVE;

/// The wasm32-wasip1 runtime (`None` with no clang or no wasi-sdk sysroot).
pub const WASM32: Option<&[u8]> = generated::WASM32;

/// The thumbv7em-none-eabihf runtime, Cortex-M4F (`None` with no clang or no newlib headers).
pub const THUMBV7EM: Option<&[u8]> = generated::THUMBV7EM;

/// The `-D` / `-W` words of `externals/build.sh`'s device runtime that the thumbv7em bitcode was built with.
pub const THUMBV7EM_DEVICE_FLAGS: &[&str] = generated::THUMBV7EM_DEVICE_FLAGS;

/// The runtime for an LLVM target triple: wasm32's for a `wasm32-*` triple, thumbv7em's for a `thumbv7em-*` one,
/// the native one for [`NATIVE_TRIPLE`]; `None` for any other triple or a target without a runtime.
pub fn for_triple(triple: &str) -> Option<&'static [u8]> {
    if triple.starts_with("wasm32-") {
        WASM32
    } else if triple.starts_with("thumbv7em-") {
        THUMBV7EM
    } else if triple == NATIVE_TRIPLE {
        NATIVE
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_is_extrt_c_s() {
        let src = include_str!("../../../externals/extrt/extrt.c");
        assert!(src.contains(&format!("#define EXTRT_ABI {}\n", ABI)));
    }

    #[test]
    fn triples_pick_their_runtime() {
        assert_eq!(for_triple("wasm32-unknown-unknown"), WASM32);
        assert_eq!(for_triple("thumbv7em-none-unknown-eabihf"), THUMBV7EM);
        assert_eq!(for_triple(NATIVE_TRIPLE), NATIVE);
        assert_eq!(for_triple("x86_64-apple-macosx"), None);
    }

    /// Each runtime built is bitcode (its wrapper-less magic `BC\xC0\xDE`), and the device build took build.sh's
    /// stdio-free formatter.
    #[test]
    fn runtimes_are_bitcode() {
        for bc in [NATIVE, WASM32, THUMBV7EM].into_iter().flatten() {
            assert_eq!(&bc[..4], b"BC\xC0\xDE");
        }
        assert!(THUMBV7EM_DEVICE_FLAGS.contains(&"-DEXTRT_NO_STDIO"));
    }
}
