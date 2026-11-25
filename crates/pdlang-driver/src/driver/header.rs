//! `-emit-header`: the C header of an object (docs/STATE-ABI.md).
//!
//! The header declares exactly the `pdlang_*` entry points the module DEFINES (the host calls
//! them) and the `pdlang_*` hooks it only DECLARES (the host must define them), read from the
//! module itself, so a patch without host messages has no `pdlang_send_message` in its header
//! and a patch that prints has `pdlang_host_print` (and one with a `print~`, `pdlang_host_print_str`). A `pdlang_*` function with external linkage
//! that this table does not know is an error (the table is the one place a new ABI symbol is
//! documented for C), never a silent omission. The one family outside the table is
//! `-fmath=host`'s maths imports (`pdlang_expf`, ...), declared with their libm prototypes
//! (`pdlang_codegen::compile::hostmath::host_prototype`).
//!
//! The other family is a patch's C externals: the module imports the shim's `pdlang_ext_*` entry
//! points and each class's `<class>_setup`, which the library `externals/build.sh` builds defines
//! (`EXT_IMPORTS`). The header names the classes, their setup symbols and that library in a
//! comment block and declares the imports; a patch without externals gets none of it.

use inkwell::module::{Linkage, Module};
use inkwell::values::{BasicValueEnum, InstructionOpcode};
use pdlang_codegen::compile::hostmath;
use pdlang_control::control::ext_class_names;

/// Which side defines a symbol.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The object defines it; the host calls it.
    Export,
    /// The host defines it; the object calls it.
    Import,
}

/// A type the header must declare before the functions that use it.
const ATOM_TYPE: &str = "\
typedef struct {
  uint32_t type;       /* 0 bang, 1 float, 2 symbol */
  float f;
  const char *s;
} pdlang_atom;
";

const PARAM_TYPE: &str = "\
typedef struct {
  const char *name;    /* the receive / send name as written */
  uint32_t hash;       /* hvcc's hash of the name */
  int32_t type;        /* 0 parameter in, 1 parameter out, 2 event in, 3 event out,
                          4 receive in (a plain receive the host may send to; hvcc lists none;
                          these entries come last, by name) */
  float min, max, def; /* an event or a receive in: 0, 0, 0 */
  const char *raw;     /* the @raw / @owl value (\"\" if none) */
  const char *vtype;   /* the @hv_param type (\"float\" by default) */
} pdlang_param_info_t;
";

/// (symbol, side, C declaration, comment, type it needs)
type Entry = (&'static str, Side, &'static str, &'static str, &'static str);

/// The block table (docs/DESIGN-memory.md 3.1); needed by pdlang_block_info.
const BLOCK_TYPE: &str = "\
enum { PDLANG_ACCESS_SAMPLE = 0,    /* touched every sample */
       PDLANG_ACCESS_CONTROL = 1 }; /* touched per message / per tick */
typedef struct {
  const char *name;    /* for tools, e.g. \"hot\", \"delwrite~ <table>\" */
  uint32_t size;       /* bytes, a multiple of 16 */
  uint32_t align;      /* bytes, 16 */
  int32_t access;      /* PDLANG_ACCESS_* */
  uint32_t per_sample; /* estimated 4-byte accesses per sample (a rank, not a contract) */
  uint32_t offset;     /* the block's byte offset in the back-to-back pdlang_init(ctx) layout */
} pdlang_block_info_t;
";

const TABLE: &[Entry] = &[
    (
        "pdlang_ctx_size",
        Side::Export,
        "int32_t pdlang_ctx_size(void);",
        "Bytes of state to allocate (a multiple of 16). The host allocates it 16-byte aligned and frees it.",
        "",
    ),
    (
        "pdlang_ctx_max_sr",
        Side::Export,
        "int32_t pdlang_ctx_max_sr(void);",
        "Highest sample rate (Hz) the delay lines are sized for; pdlang_init clamps above it.",
        "",
    ),
    (
        "pdlang_init",
        Side::Export,
        "void pdlang_init(void *ctx, double sr);",
        "Initialise the state in ctx for sample rate sr. Call once before any process call.",
        "",
    ),
    (
        "pdlang_init_blocks",
        Side::Export,
        "void pdlang_init_blocks(void *const *blocks, double sr);",
        "Initialise host-placed blocks: blocks[i] is block i's base (its size/align/offset from pdlang_block_info). pdlang_init(ctx) is the single-tier wrapper.",
        "",
    ),
    (
        "pdlang_process",
        Side::Export,
        "void pdlang_process(void *ctx, float *out, int32_t n);",
        "Render one block of n >= 1 frames: out[0..n) is the left channel, out[n..2n) the right.",
        "",
    ),
    (
        "pdlang_num_inputs",
        Side::Export,
        "int32_t pdlang_num_inputs(void);",
        "Number of audio input channels the patch reads (the highest adc~ channel).",
        "",
    ),
    (
        "pdlang_process_in",
        Side::Export,
        "void pdlang_process_in(void *ctx, const float *in, float *out, int32_t n);",
        "Like pdlang_process with input: in[c*n .. c*n+n) is input channel c+1.",
        "",
    ),
    (
        "pdlang_send_message",
        Side::Export,
        "int32_t pdlang_send_message(void *ctx, uint32_t receiver_hash, double delay_ms, const float *atoms, int32_t n);",
        "Queue a message of n floats for a receiver; 1 = queued, 0 = refused.",
        "",
    ),
    (
        "pdlang_param_info",
        Side::Export,
        "int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);",
        "Describe host parameter number index; returns the number of entries.",
        PARAM_TYPE,
    ),
    (
        "pdlang_block_info",
        Side::Export,
        "int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);",
        "Describe ctx block number index (0 = hot); returns the block count. info == NULL returns the count.",
        BLOCK_TYPE,
    ),
    (
        "pdlang_host_print",
        Side::Import,
        "void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);",
        "Called for each [print label] message; ts_samples is the time within the run.",
        ATOM_TYPE,
    ),
    (
        "pdlang_host_print_str",
        Side::Import,
        "void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);",
        "Called for each block a [print~] posts; s is its nine NUL-terminated lines, each ended by a newline, valid only during the call; ts_samples is the tick end.",
        "",
    ),
    (
        "pdlang_host_send",
        Side::Import,
        "void pdlang_host_send(void *ctx, uint32_t send_hash, uint32_t ts_samples, const float *atoms, int32_t n);",
        "Called for each message the patch sends to the host (MIDI out, extern sends).",
        "",
    ),
];

/// The shim entry points a module with C externals imports (docs/STATE-ABI.md "C externals as
/// units"): (symbol, C declaration, comment). The names are never prefixed by `--symbol-prefix`:
/// two modules in one program share one shim. A call hook is declared with the signature the
/// shim defines (`externals/shim/pdshim.c`), without Pd's headers.
const EXT_IMPORTS: &[(&str, &str, &str)] = &[
    (
        "pdlang_ext_start",
        "void pdlang_ext_start(double sr);",
        "Resets the shim for a ctx at sample rate sr (called first by pdlang_init).",
    ),
    (
        "pdlang_ext_set_heap",
        "void pdlang_ext_set_heap(unsigned bytes);",
        "Limits the shim heap to the bytes the patch's control externals need.",
    ),
    (
        "pdlang_ext_setup",
        "int pdlang_ext_setup(void (*setup)(void));",
        "Runs one class's setup function (its <class>_setup symbol).",
    ),
    (
        "pdlang_ext_new_floats",
        "int pdlang_ext_new_floats(const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);",
        "Creates one external box (an instance number) from its float creation arguments.",
    ),
    (
        "pdlang_ext_dsp",
        "int pdlang_ext_dsp(int inst, float *const *vecs, int nvecs);",
        "Hands an instance its signal vectors in the ctx (inputs first, then outputs).",
    ),
    (
        "pdlang_ext_perform",
        "void pdlang_ext_perform(int inst);",
        "Runs an instance's perform routine for one 64-sample tick.",
    ),
    (
        "pdlang_ext_call_f",
        "int pdlang_ext_call_f(void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv);",
        "Calls a method of an instance with a message of floats; outf and post are the module's hooks.",
    ),
    (
        "pdlang_ext_set_systime",
        "void pdlang_ext_set_systime(double units);",
        "Sets the logical time (Pd time units) a clock_delay of the next call reads.",
    ),
    (
        "pdlang_ext_clock_take",
        "double pdlang_ext_clock_take(int inst, int n);",
        "Returns what an instance did to its clock n: -1 untouched, -2 unset, else the delay in Pd time units.",
    ),
    (
        "pdlang_ext_clock_fire_f",
        "int pdlang_ext_clock_fire_f(void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int n);",
        "Runs the callback of an instance's clock n; outf and post are the module's hooks.",
    ),
];

/// The size in bytes of each block, in `pdlang_block_info` order (block 0 first), read from the
/// constants the module's own `pdlang_block_info` stores: the function is a switch on the index
/// whose case blocks (named `b`, `b1`, ... in index order) each store the six struct fields in
/// order, the size second. `None` when the module has no defined `pdlang_block_info` (the render
/// ABI, which has no blocks). `prefix` is the entry-point prefix (`--symbol-prefix`): the defined
/// function is `{prefix}pdlang_block_info`.
fn block_sizes(module: &Module, prefix: &str) -> Option<Vec<u64>> {
    let f = module.get_function(&format!("{}pdlang_block_info", prefix))?;
    if f.count_basic_blocks() == 0 {
        return None;
    }
    let mut sizes = Vec::new();
    for bb in f.get_basic_blocks() {
        let name = bb.get_name().to_string_lossy().to_string();
        let is_case = name
            .strip_prefix('b')
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()));
        if !is_case {
            continue;
        }
        let stored: Vec<u64> =
            std::iter::successors(bb.get_first_instruction(), |i| i.get_next_instruction())
                .filter(|i| i.get_opcode() == InstructionOpcode::Store)
                .filter_map(|i| match i.get_operand(0).and_then(|o| o.value()) {
                    Some(BasicValueEnum::IntValue(v)) => v.get_zero_extended_constant(),
                    _ => None,
                })
                .collect();
        // Stores in field order: name (a pointer, not counted here), size, align, access, per_sample, offset.
        sizes.push(*stored.first()?);
    }
    Some(sizes)
}

/// `PDLANG_<STEM>_H`: the include guard for the patch `stem`.
pub(crate) fn guard(stem: &str) -> String {
    let body: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let lead = if body.starts_with(|c: char| c.is_ascii_digit()) {
        "_"
    } else {
        ""
    };
    format!("PDLANG_{}{}_H", lead, body)
}

/// The C compilers' architecture macros: (arch as a triple's first component, the `#if`
/// condition a C compile for it meets, its name in the `#error`). The thumbv7em row is the
/// hard-float calling convention pdlang's thumbv7em objects use; a soft-float Cortex-M compile
/// (no `__ARM_PCS_VFP`) does not meet it and is named by [`OTHER_ARCHES`].
const ARCHES: &[(&str, &str, &str)] = &[
    ("x86_64", "defined(__x86_64__)", "x86_64"),
    ("aarch64", "defined(__aarch64__)", "aarch64"),
    ("arm64", "defined(__aarch64__)", "aarch64"),
    ("wasm32", "defined(__wasm32__)", "wasm32"),
    (
        "thumbv7em",
        "defined(__ARM_ARCH_7EM__) && defined(__ARM_PCS_VFP)",
        "thumbv7em with the hard-float calling convention",
    ),
];

/// The architectures the `#error` names for a C compile that does not meet the object's
/// condition, tried in order (after them: "another architecture").
const OTHER_ARCHES: &[(&str, &str)] = &[
    ("defined(__x86_64__)", "x86_64"),
    ("defined(__aarch64__)", "aarch64"),
    ("defined(__wasm32__)", "wasm32"),
    (
        "defined(__ARM_ARCH_7EM__) && defined(__ARM_PCS_VFP)",
        "thumbv7em with the hard-float calling convention",
    ),
    (
        "defined(__ARM_ARCH_7EM__)",
        "thumbv7em with the soft-float calling convention (no __ARM_PCS_VFP)",
    ),
    ("defined(__arm__)", "32-bit ARM"),
];

/// `#define PDLANG_TARGET_TRIPLE "<triple>"` and, for an architecture of [`ARCHES`], the check
/// that stops a C compile for another architecture with an `#error` naming both (skipped when
/// the includer defines `PDLANG_NO_TARGET_CHECK`). An object of one target does not link into
/// another's image, and the linker's message for it is far from the cause.
fn target_check(triple: &str) -> String {
    let mut h = format!(
        "/* The target the object was compiled for (--target; no --target is the host). */\n#define PDLANG_TARGET_TRIPLE \"{}\"\n\n",
        triple
    );
    let arch = triple.split('-').next().unwrap_or("");
    let Some((_, cond, _)) = ARCHES.iter().find(|a| a.0 == arch) else {
        return h;
    };
    h.push_str(
        "/* A C compile for another architecture stops here: define PDLANG_NO_TARGET_CHECK to skip the check. */\n",
    );
    h.push_str(&format!(
        "#ifndef PDLANG_NO_TARGET_CHECK\n#if !({})\n",
        cond
    ));
    for (i, (c, name)) in OTHER_ARCHES.iter().filter(|(c, _)| c != cond).enumerate() {
        let kw = if i == 0 { "#if" } else { "#elif" };
        h.push_str(&format!(
            "{} {}\n#error \"pdlang: the object of this header was compiled for {}, but this C compile is for {}\"\n",
            kw, c, triple, name
        ));
    }
    h.push_str(&format!(
        "#else\n#error \"pdlang: the object of this header was compiled for {}, but this C compile is for another architecture\"\n#endif\n#endif\n#endif\n\n",
        triple
    ));
    h
}

/// `decl` with `prefix` inserted before the symbol name `base` (the function name in the C
/// prototype), e.g. `void pdlang_init(void *ctx, double sr);` with base `pdlang_init` and prefix
/// `foo_` becomes `void foo_pdlang_init(void *ctx, double sr);`. An empty prefix returns `decl`
/// unchanged. The base name appears once in an entry's declaration (as the function name), so a
/// plain first-occurrence replace is exact.
fn prefixed_decl(decl: &str, base: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return decl.to_string();
    }
    decl.replacen(base, &format!("{}{}", prefix, base), 1)
}

/// The `externals/build.sh` target of an object compiled for `triple`.
fn ext_build_target(triple: &str) -> &'static str {
    match triple.split('-').next().unwrap_or("") {
        "wasm32" => "wasm32",
        "thumbv7em" => "arm",
        _ => "native",
    }
}

/// The header's block for a patch with C externals: a comment naming each class (from the setup
/// symbols the module imports), its setup symbol and the library to link, then the declarations
/// of what the library defines: the shim's entry points and the setup functions.
fn ext_block(setups: &[String], imports: &[&(&str, &str, &str)], triple: &str) -> String {
    let class_of = |setup: &str| {
        ext_class_names()
            .into_iter()
            .filter_map(pdlang_control::control::ext_class)
            .find(|d| d.setup == setup)
    };
    // A class loaded from `--ext-path`: the user links its own C, unless `externals/build.sh` builds it into
    // libpdlang_ext.a (the cyclone classes of `externals/descriptors/` until they leave the core), which the compiler
    // cannot tell from the descriptor.
    let loaded = |setup: &str| class_of(setup).is_some_and(|d| !d.is_built_in());
    let mut h = String::from("/* C externals. The patch uses these classes:\n");
    for s in setups {
        match class_of(s) {
            Some(d) if !d.is_built_in() => h.push_str(&format!(
                " *   {}  (setup symbol {}; loaded from --ext-path, library {})\n",
                d.name, s, d.library
            )),
            d => h.push_str(&format!(
                " *   {}  (setup symbol {})\n",
                d.map_or("(a class without a descriptor)", |d| d.name.as_str()),
                s
            )),
        }
    }
    h.push_str(&format!(
        " * The object defines neither the shim's entry points nor the classes: link libpdlang_ext.a after it. `sh externals/build.sh {} <outdir>`\n * builds that library for this object's target from the shim and the C of every class pdlang lowers (docs/USER-GUIDE.md, \"C externals\").\n",
        ext_build_target(triple)
    ));
    if setups.iter().any(|s| loaded(s)) {
        h.push_str(" * A class loaded from --ext-path is in that library only when `sh externals/build.sh classes` lists it: otherwise\n * compile its own C (the library named above) with -DPD and -I externals/include, and link it too (docs/USER-GUIDE.md,\n * \"Your own external\").\n");
    }
    h.push_str(" * One ctx with externals can run in a process: the shim keeps one global state (docs/STATE-ABI.md). */\n\n");
    h.push_str("/* libpdlang_ext.a defines these: the object calls them. */\n\n");
    for e in imports {
        h.push_str(&format!("/* {} */\n{}\n\n", e.2, e.1));
    }
    let built_in: Vec<&String> = setups.iter().filter(|s| !loaded(s)).collect();
    if !built_in.is_empty() {
        h.push_str("/* The setup functions of the classes above (libpdlang_ext.a). */\n\n");
        for s in built_in {
            h.push_str(&format!("void {}(void);\n", s));
        }
        h.push('\n');
    }
    let own: Vec<&String> = setups.iter().filter(|s| loaded(s)).collect();
    if !own.is_empty() {
        h.push_str(
            "/* The setup functions of the classes loaded from --ext-path (their own C, or libpdlang_ext.a for a class\n   externals/build.sh builds). */\n\n",
        );
        for s in own {
            h.push_str(&format!("void {}(void);\n", s));
        }
        h.push('\n');
    }
    h
}

/// The header for `module`, compiled from the patch `patch_name` for the target triple `triple`
/// (the driver writes the header before any output stamps the module with its triple). `prefix`
/// is `--symbol-prefix`: the entry points the object DEFINES are `{prefix}pdlang_*` in the module
/// and the header declares them under that name; the host-DEFINED hooks (`pdlang_host_print`,
/// `pdlang_host_print_str`, `pdlang_host_send`) and the `-fmath=host` maths imports keep their base names (the host
/// provides them, shared between coexisting patches).
pub(crate) fn generate(
    module: &Module,
    triple: &str,
    patch_name: &str,
    stem: &str,
    prefix: &str,
) -> Result<String, String> {
    let mut exports: Vec<&Entry> = Vec::new();
    let mut imports: Vec<&Entry> = Vec::new();
    let mut maths: Vec<(String, String)> = Vec::new();
    let mut ext_imports: Vec<&(&str, &str, &str)> = Vec::new();
    let mut ext_setups: Vec<String> = Vec::new();
    for f in module.get_functions() {
        let full = f.get_name().to_string_lossy().to_string();
        // A defined entry point is `{prefix}pdlang_*`; strip the prefix to match the table (which
        // holds the base names). An import (a host hook, a maths import) is never prefixed.
        let name = match full.strip_prefix(prefix) {
            Some(rest) if !prefix.is_empty() && f.count_basic_blocks() > 0 => rest.to_string(),
            _ => full.clone(),
        };
        // A class's setup function, which the module takes the address of and the externals
        // library defines (only a module that imports `pdlang_ext_setup` has such a symbol).
        if name.ends_with("_setup") && !name.starts_with("pdlang_") && f.count_basic_blocks() == 0 {
            ext_setups.push(name);
            continue;
        }
        if !name.starts_with("pdlang_") || name == "pdlang_render" {
            continue;
        }
        let defined = f.count_basic_blocks() > 0;
        let local = matches!(f.get_linkage(), Linkage::Internal | Linkage::Private);
        if local {
            continue;
        }
        if !defined {
            if let Some(e) = EXT_IMPORTS.iter().find(|e| e.0 == name) {
                ext_imports.push(e);
                continue;
            }
        }
        // `-fmath=host`'s maths imports (`pdlang_expf`, ...): their prototypes are libm's. They are
        // never prefixed, so match on the full name.
        if !defined {
            if let Some(p) = hostmath::host_prototype(&name) {
                maths.push((name, p));
                continue;
            }
        }
        match TABLE.iter().find(|e| e.0 == name) {
            Some(e) if (e.1 == Side::Export) == defined => {
                if defined {
                    exports.push(e)
                } else {
                    imports.push(e)
                }
            }
            Some(_) => {
                return Err(format!(
                    "the module {} '{}' but the header table says the other side does",
                    if defined { "defines" } else { "only declares" },
                    name
                ))
            }
            None => {
                return Err(format!(
                    "the module has the entry point '{}' that -emit-header does not know",
                    name
                ))
            }
        }
    }
    let order = |e: &&Entry| TABLE.iter().position(|t| t.0 == e.0).unwrap_or(usize::MAX);
    exports.sort_by_key(order);
    imports.sort_by_key(order);
    maths.sort();
    ext_imports.sort_by_key(|e| EXT_IMPORTS.iter().position(|t| t.0 == e.0));
    ext_setups.sort();
    ext_setups.dedup();

    let g = guard(stem);
    let mut h = String::new();
    h.push_str(&format!(
        "/* C interface of the object compiled from {}.\n * Generated by pdlang {}; the contract is docs/STATE-ABI.md. Do not edit. */\n",
        patch_name,
        env!("CARGO_PKG_VERSION")
    ));
    h.push_str(&format!(
        "#ifndef {g}\n#define {g}\n\n#include <stdint.h>\n\n"
    ));
    h.push_str(&target_check(triple));
    h.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n");
    let mut seen_types: Vec<&str> = Vec::new();
    for e in exports.iter().chain(imports.iter()) {
        if !e.4.is_empty() && !seen_types.contains(&e.4) {
            seen_types.push(e.4);
            h.push_str(e.4);
            h.push('\n');
        }
    }
    if let Some(sizes) = block_sizes(module, prefix) {
        h.push_str(
            "/* The block table at compile time (the same values pdlang_block_info returns), for a host\n * that places the blocks statically. PDLANG_BLOCKS_ABI is 1; a later, additive revision raises it. */\n",
        );
        h.push_str("#define PDLANG_BLOCKS_ABI 1\n");
        h.push_str(&format!("#define PDLANG_NUM_BLOCKS {}\n", sizes.len()));
        for (i, s) in sizes.iter().enumerate() {
            h.push_str(&format!("#define PDLANG_BLOCK_{}_SIZE {}\n", i, s));
        }
        h.push('\n');
    }
    h.push_str("/* The object defines these: the host calls them. */\n\n");
    for e in &exports {
        // The entry point is `{prefix}<base>` in the object; declare it so (the prefix goes right
        // before the symbol name in the C prototype). The host hooks below keep their base names.
        h.push_str(&format!(
            "/* {} */\n{}\n\n",
            e.3,
            prefixed_decl(e.2, e.0, prefix)
        ));
    }
    if !imports.is_empty() {
        h.push_str("/* The host must define these: the object calls them. */\n\n");
        for e in &imports {
            h.push_str(&format!("/* {} */\n{}\n\n", e.3, e.2));
        }
    }
    if !ext_imports.is_empty() {
        h.push_str(&ext_block(&ext_setups, &ext_imports, triple));
    }
    if !maths.is_empty() {
        h.push_str(
            "/* -fmath=host: the host must define these maths functions, each with the result of the\n * libm function of the name without 'pdlang_' (or its own approximation of it). Each is\n * pure: it reads no memory the object can see and writes none. */\n\n",
        );
        for (_, p) in &maths {
            h.push_str(&format!("{};\n", p));
        }
        h.push('\n');
    }
    h.push_str("#ifdef __cplusplus\n}\n#endif\n\n");
    h.push_str(&format!("#endif /* {g} */\n"));
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_is_a_c_identifier() {
        assert_eq!(guard("a02_voice"), "PDLANG_A02_VOICE_H");
        assert_eq!(guard("my-patch.v2"), "PDLANG_MY_PATCH_V2_H");
        assert_eq!(guard("2lfo"), "PDLANG__2LFO_H");
    }

    /// A module that imports the `print~` text hook has it in its header, unprefixed whatever the prefix; one that does
    /// not has no declaration of it.
    #[test]
    fn the_print_tilde_hook_is_declared_when_imported_and_never_prefixed() {
        use inkwell::context::Context;
        use inkwell::AddressSpace;
        let cx = Context::create();
        let m = cx.create_module("print_tilde");
        let ptr = cx.ptr_type(AddressSpace::default());
        let ty = cx
            .void_type()
            .fn_type(&[ptr.into(), cx.i32_type().into(), ptr.into()], false);
        m.add_function("pdlang_host_print_str", ty, Some(Linkage::External));
        for prefix in ["", "foo_"] {
            let h = generate(&m, "x86_64-unknown-linux-gnu", "p.pd", "p", prefix).unwrap();
            assert!(
                h.contains(
                    "void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);"
                ),
                "{:?}: {}",
                prefix,
                h
            );
        }
        let none = cx.create_module("plain");
        let h = generate(&none, "x86_64-unknown-linux-gnu", "p.pd", "p", "").unwrap();
        assert!(!h.contains("pdlang_host_print_str"), "{}", h);
    }

    #[test]
    fn every_table_declaration_names_its_symbol() {
        for (name, _, decl, doc, _) in TABLE {
            assert!(decl.contains(&format!(" {}(", name)) || decl.contains(&format!("*{}(", name)));
            assert!(!doc.is_empty());
        }
    }
}
