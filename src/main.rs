//! The `pdlang` binary: a thin entry point into the driver crate.
//!
//! Cycle 187 (M8 O23 step 4): the command-line driver is the workspace crate
//! `crates/pdlang-driver` (lib `pdlang_driver`). This file keeps the `[[bin]]
//! name = "pdlang"` so `target/*/pdlang` is unchanged, and forwards to
//! `pdlang_driver::main_entry`, which carries the whole CLI (the public
//! clang-style driver and the internal `render-emit-*` / `dev` commands).

fn main() -> std::process::ExitCode {
    pdlang_driver::main_entry()
}
