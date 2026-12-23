//! `-emit-header`: the C headers of the ctx ABI (docs/STATE-ABI.md).
//!
//! Two headers, both generated from the tables of this file:
//!
//! - The shared header `include/pdlang.h` (`shared`, test code), the same for every object: the types
//!   (`pdlang_atom`, `pdlang_param_info_t`, `pdlang_block_info_t`, `PDLANG_ACCESS_*`), every entry
//!   point of [`TABLE`] an object may define (unprefixed) and every host hook it may call, every
//!   `-fmath=host` maths import in both widths (`pdlang_codegen::compile::hostmath::HOST_MATHS`,
//!   declared with their libm prototypes), and `PDLANG_CTX_ABI`, the version raised on every
//!   incompatible change to anything the file declares. The file is committed; a unit test fails
//!   when it differs from `shared`'s text and says how to rewrite it. A host compiles against it with
//!   `-I <pdlang>/include`, so a changed signature or struct is a compile error in the host rather
//!   than a silent mismatch at the link.
//! - The per-patch header ([`generate`]), which `#include`s `pdlang.h` and declares only what
//!   differs per patch: the target check (`PDLANG_TARGET_TRIPLE`), the block table's sizes
//!   (`PDLANG_BLOCKS_ABI`, `PDLANG_NUM_BLOCKS`, `PDLANG_BLOCK_<i>_SIZE`, and the C externals heap's
//!   `PDLANG_HEAP_SIZE`; a ctx module only), the
//!   C externals block, and under `--symbol-prefix` the prefixed entry points the module defines.
//!   A comment lists the entry points the module DEFINES, the hooks it only DECLARES (the host
//!   must define them) and the maths imports it calls, read from the module itself. A `pdlang_*`
//!   function with external linkage that the tables do not know is an error (the table is the one
//!   place a new ABI symbol is documented for C), never a silent omission.
//!
//! A patch's C externals stay per patch: the module imports the externals runtime's `pdlang_ext_*` entry
//! points (`EXT_IMPORTS`), which the runtime the object carries defines (`libpdlang_extrt.a` for an
//! object built with `-fextrt=external`), and each class's `<class>_setup`, which the class library
//! `externals/build.sh` builds defines; only a patch with externals links a class library. The per-patch header names
//! the classes, their setup symbols and the libraries in a comment block and declares the
//! imports, then the entry points the object defines for the host (`EXT_HOST_ENTRIES`, prefixed: the
//! print hook of `pdlang_init`'s posts and the failure tests, each taking the ctx); a patch without
//! externals gets none of it. The
//! block also names the ctx's block of the runtime's state (`PDLANG_EXT_BLOCK`) and the counts it is
//! laid out for (`PDLANG_EXT_COUNTS`, the module's own `ext.counts` constant). The one heap the boxes
//! allocate from is the host's, given to `pdlang_init_blocks` (`PDLANG_HEAP_SIZE` bytes at least).

use inkwell::module::{Linkage, Module};
use inkwell::values::{AnyValue, BasicValueEnum, InstructionOpcode};
use pdlang_codegen::compile::hostmath;
use pdlang_control::control::ext_class_names;

/// Which side defines a symbol.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The object defines it; the host calls it.
    Export,
    /// Only an object compiled with `-fhost-gui` defines it (no stub elsewhere); the host calls it.
    HostGuiExport,
    /// The host defines it; the object calls it.
    Import,
}

/// A type the header must declare before the functions that use it.
const ATOM_TYPE: &str = "\
typedef struct {       /* one atom of a message */
  uint32_t type;       /* 0 bang, 1 float, 2 symbol */
  float f;             /* a float atom's value; unused for the other types */
  const char *s;       /* a symbol atom's name, NUL-terminated; unused for the other types */
} pdlang_atom;
";

const PARAM_TYPE: &str = "\
/* One entry of the host descriptor (pdlang_param_info): a receive the host may send to or a send that
 * reaches the host. The entry's index is the handle of both calls that address it: pdlang_send takes
 * an input entry's (type 0, 2 or 4), pdlang_host_send passes an output entry's (type 1, 3 or 5). A
 * host finds an index by name, once. Entry order: types 0-3 as hvcc lists them (types 0 and 2 in
 * hvcc's order, then type 1, then type 3), then type 4 by name, then type 5 by name. */
typedef struct {
  const char *name;    /* the receive / send name as written */
  int32_t type;        /* 0 parameter in  (r <name> @hv_param ...)
                          1 parameter out (s <name> @hv_param ...)
                          2 event in      (r <name> @hv_event)
                          3 event out     (s <name> @hv_event)
                          4 receive in    (a plain receive the host may send to)
                          5 send out      (a MIDI output send, or a --host-send name) */
  float min, max, def; /* a parameter's range and default; 0, 0, 0 for every other type */
  const char *raw;     /* the @raw / @owl value (\"\" if none) */
  const char *vtype;   /* a parameter's @hv_param type (\"float\" if not given); \"\" for an
                          @raw / @owl parameter without @hv_param and for every other type */
} pdlang_param_info_t;
";

/// (symbol, side, C declaration, comment, type it needs)
type Entry = (&'static str, Side, &'static str, &'static str, &'static str);

/// The block table (docs/DESIGN-memory.md 3.1); needed by pdlang_block_info.
const BLOCK_TYPE: &str = "\
enum { PDLANG_ACCESS_SAMPLE = 0,    /* the object touches the block every sample */
       PDLANG_ACCESS_CONTROL = 1 }; /* the object touches the block only per message or per tick */
/* One block of the ctx (pdlang_block_info). Block 0 is the hot block, the ctx every other entry point
 * takes; the others follow by descending per_sample, ties smallest first. */
typedef struct {
  const char *name;    /* the block's name, for tools: \"hot\", \"delwrite~ <table>\", ... */
  uint32_t size;       /* the block's size in bytes, a multiple of 16 */
  uint32_t align;      /* the alignment in bytes its base needs: 16 */
  int32_t access;      /* how often the object touches it: PDLANG_ACCESS_SAMPLE or PDLANG_ACCESS_CONTROL */
  uint32_t per_sample; /* estimated 4-byte accesses per sample, to rank blocks for placement; not a contract */
  uint32_t offset;     /* the block's byte offset in the one allocation pdlang_init(ctx, sr) places blocks in */
} pdlang_block_info_t;
";

/// The box table of `-fhost-gui` (docs/STATE-ABI.md "Host GUI table"); needed by pdlang_box_info.
const BOX_TYPE: &str = "\
#define PDLANG_BOX_IN  1u      /* the box takes a user action from the host (pdlang_gui_input, pdlang_box_click) */
#define PDLANG_BOX_OUT 2u      /* the box reports its displayed value to the host (pdlang_host_gui) */
/* One entry of the box table (pdlang_box_info). */
typedef struct {
  const char *id;      /* the box's index path from the root canvas: \"12\" for root box 12, \"7/3\" for
                          box 3 of the canvas whose box is root box 7 */
  const char *cls;     /* the class's canonical name: \"tgl\", \"hsl\", \"msg\", \"floatatom\", ... */
  uint32_t flags;      /* PDLANG_BOX_IN, PDLANG_BOX_OUT or both: what the box does */
} pdlang_box_info_t;
";

const LOAD_TYPE: &str = "\
/* One table a [soundfiler] read writes (pdlang_host_load). */
typedef struct {
  float *data;         /* in: the table's storage in the ctx, or NULL when the host allocates it (a read
                          with -resize or -maxsize, or tables of different lengths); out: the table's points */
  uint32_t capacity;   /* in: the floats data holds (0 when data is NULL); out: the floats data holds */
} pdlang_table_buf;
/* What Pd's [soundfiler] sends from its outlets after a read (pdlang_host_load); the host sets it
 * whether the read succeeds or fails. */
typedef struct {
  uint32_t frames;     /* the left outlet: the frames read */
  float sample_rate;   /* the right outlet's list, first element: the file's sample rate */
  int32_t header_size, channels, bytes_per_sample, big_endian; /* the rest of that list: the header's
                          size in bytes, the channel count, the bytes per sample, 1 big-endian / 0 little */
} pdlang_load_result;
";

/// The C externals heap's statistics (docs/STATE-ABI.md "C externals as units"); needed by pdlang_heap_stats. Its tag
/// is the runtime's `struct pdlang_heap_stats` (`externals/extrt/extrt.c`), the same five fields.
const HEAP_TYPE: &str = "\
/* The C externals heap of one ctx, as pdlang_heap_stats reports it. Every count starts at pdlang_init. */
typedef struct pdlang_heap_stats {
  uint32_t size;       /* bytes of heap the externals allocate from: what the host gave, from its first byte at an
                          address 16 divides, rounded down to a multiple of 16 */
  uint32_t in_use;     /* bytes allocated now */
  uint32_t peak;       /* the most bytes allocated at one time */
  uint32_t failed;     /* allocations the heap could not hold */
  uint32_t dropped;    /* messages dropped, and undone, because an allocation failed */
} pdlang_heap_stats_t;
";

const TABLE: &[Entry] = &[
    (
        "pdlang_ctx_size",
        Side::Export,
        "int32_t pdlang_ctx_size(void);",
        "The size in bytes of the ctx, a multiple of 16: the blocks back to back, then pdlang_heap_size() bytes of heap. The host allocates that many bytes 16-byte aligned, keeps them for as long as it uses the ctx, and frees them.",
        "",
    ),
    (
        "pdlang_ctx_max_sr",
        Side::Export,
        "int32_t pdlang_ctx_max_sr(void);",
        "The highest sample rate in Hz the patch's delay lines hold their full length at, INT32_MAX for a patch without delay lines. Above it pdlang_init shortens each delay line to the buffer it has: the patch runs, every access stays inside the ctx, but its delays are shorter.",
        "",
    ),
    (
        "pdlang_init",
        Side::Export,
        "void pdlang_init(void *ctx, double sr);",
        "Set every byte of state in ctx (pdlang_ctx_size() bytes) to the patch's initial state for sample rate sr in Hz and run its load-time messages (the host hooks may be called): the blocks at their offsets in ctx and a C externals heap of pdlang_heap_size() bytes after them. Call it before any other call that takes ctx; calling it again resets the ctx, the way to change the sample rate.",
        "",
    ),
    (
        "pdlang_init_blocks",
        Side::Export,
        "void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes);",
        "pdlang_init for a ctx whose blocks and C externals heap the host places: blocks[i] is the base of block i, for every block of pdlang_block_info (each its size, at its alignment); heap is heap_bytes bytes at an address 16 divides, which the patch's C externals allocate from until the next pdlang_init, at least pdlang_heap_size() for every box and constant message to fit. A smaller heap is still used: a box whose constructor it cannot hold does nothing, and is posted and counted as a failure (pdlang: the externals heap is <n> bytes, the patch's boxes need at least <m>). A patch without C externals ignores heap and heap_bytes (NULL and 0 are fine). Every other call then takes blocks[0] as its ctx. pdlang_init(ctx, sr) is this call with each block at its offset in ctx and a heap of pdlang_heap_size() bytes after the last; both give the same samples.",
        "",
    ),
    (
        "pdlang_heap_size",
        Side::Export,
        "uint32_t pdlang_heap_size(void);",
        "The least C externals heap, in bytes (a multiple of 16), the patch's C externals need: their constructors and the messages of constant arguments the patch sends them. More lets messages of run-time sizes allocate. 0 for a patch without C externals.",
        "",
    ),
    (
        "pdlang_heap_stats",
        Side::Export,
        "int32_t pdlang_heap_stats(void *ctx, pdlang_heap_stats_t *stats);",
        "Fill *stats with the ctx's C externals heap and return 1; a patch without C externals fills every field with 0 and returns 0. Call it between process calls, from the thread that calls them.",
        HEAP_TYPE,
    ),
    (
        "pdlang_process",
        Side::Export,
        "void pdlang_process(void *ctx, float *const *out, int32_t n);",
        "Render the next n frames (n >= 1, any n, it may change from call to call) into out[0], the left channel's buffer, and out[1], the right's, each n floats: every sample of both is written (an object built with --host-block-multiple=K renders only the first n & -K). A patch with an adc~ reads silence (pdlang_process_in with every input zero).",
        "",
    ),
    (
        "pdlang_num_inputs",
        Side::Export,
        "int32_t pdlang_num_inputs(void);",
        "The number of audio input channels the patch reads (its highest adc~ channel); 0 for a patch without an adc~.",
        "",
    ),
    (
        "pdlang_process_in",
        Side::Export,
        "void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);",
        "pdlang_process with audio input: in[c] is input channel c+1's buffer of n floats, for each c < pdlang_num_inputs(); an in[c] may be the same buffer as an out[k]. A patch without an adc~ ignores in, which may then be NULL.",
        "",
    ),
    (
        "pdlang_send",
        Side::Export,
        "int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);",
        "Queue the message atoms[0..n) for the input entry (type 0, 2 or 4) at pdlang_param_info index receiver, to run delay_ms after the start of the next pdlang_process call, after every message already queued for that time. n == 0 is a bang; otherwise each atom is a float, or, in libpd and pdlang mode built with --host-atoms=all (the default), a float or a symbol (a selector as atom 0; \"symbol\" then the symbol for a symbol message). Returns 1 when queued, 0 when refused (an index of no input entry, a message the receiver does not take, the queue full); a patch without a host receiver refuses every call. Call it between pdlang_process calls.",
        ATOM_TYPE,
    ),
    (
        "pdlang_param_info",
        Side::Export,
        "int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);",
        "Write entry index of the host descriptor to info and return the number of entries. info == NULL only returns the number; an index out of range writes the entry \"invalid parameter index\" (type 0, min, max and def 0, raw and vtype \"\"). The strings live as long as the object. A patch with no entry returns 0 and never writes info. It reads no ctx: callable at any time.",
        PARAM_TYPE,
    ),
    (
        "pdlang_block_info",
        Side::Export,
        "int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);",
        "Write block index of the ctx to info and return the number of blocks. info == NULL only returns the number; an index out of range leaves info untouched. The names live as long as the object. It reads no ctx: callable at any time.",
        BLOCK_TYPE,
    ),
    (
        "pdlang_box_count",
        Side::HostGuiExport,
        "int32_t pdlang_box_count(void);",
        "The number of entries of the box table: one per GUI or message box of the patch, its sub-patches and abstractions included, depth first in file order; 0 for a patch without one.",
        "",
    ),
    (
        "pdlang_box_info",
        Side::HostGuiExport,
        "int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);",
        "Write box table entry index (0 <= index < pdlang_box_count()) to info, unless info is NULL, and return 1; any other index returns 0 and leaves info untouched. The strings live as long as the object.",
        BOX_TYPE,
    ),
    (
        "pdlang_gui_input",
        Side::HostGuiExport,
        "int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n);",
        "Queue a user action on box table entry index, timed as pdlang_send's message: Pd's click (n == 0) or typed value (atoms[0..n)), which sets the box and outputs it. Returns 1 when queued, 0 when refused (an index out of range, a box without a user action or a message box, a count or atom kind the box does not take, the queue full). Call it between pdlang_process calls.",
        ATOM_TYPE,
    ),
    (
        "pdlang_box_click",
        Side::HostGuiExport,
        "int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms);",
        "Queue a click on the message box at box table entry index, timed as pdlang_send's message: Pd's click, the box's contents run with $1 = 0. Returns 1 when queued, 0 when refused (any box but a message box, the queue full). Call it between pdlang_process calls.",
        "",
    ),
    (
        "pdlang_host_print",
        Side::Import,
        "void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);",
        "Called for each message a [print] prints, and each line a C external posts (label \"pdlang_post\", one symbol atom: the line): label is the print's label (\"print\" without one), atoms[0..n) the message, valid only during the call; ts_samples is its time in samples since pdlang_init.",
        ATOM_TYPE,
    ),
    (
        "pdlang_host_print_str",
        Side::Import,
        "void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);",
        "Called for each 64-sample tick a [print~] prints: s is the text Pd's console shows for it, nine lines each ended by a newline, NUL-terminated, valid only during the call; ts_samples is the tick's end in samples since pdlang_init.",
        "",
    ),
    (
        "pdlang_host_send",
        Side::Import,
        "void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);",
        "Called for each message the patch sends to the host (an extern send, a MIDI output send, a --host-send name), before the patch's own receivers of the name get it: send is the index of the send's output entry (type 1, 3 or 5) in pdlang_param_info, atoms[0..n) the message, each atom a float (n == 0 a bang), valid only during the call; ts_samples is its time in samples since pdlang_init.",
        ATOM_TYPE,
    ),
    (
        "pdlang_host_gui",
        Side::Import,
        "void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);",
        "-fhost-gui: called at the end of pdlang_process, in box table order, once for each box whose displayed value changed during the call (on the first call, once for every value box): index is its box table entry, atoms[0..n) the value the box outputs on a bang (a vu: rms then peak), valid only during the call; ts_samples is the time of the last change in samples since pdlang_init.",
        ATOM_TYPE,
    ),
    (
        "pdlang_host_load",
        Side::Import,
        "int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames, int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result);",
        "Called during pdlang_init for each load-time [soundfiler] read, in Pd's load order: the file name in the folder dir (the soundfiler's canvas folder relative to the root patch's, \"\" at the root), skip the -skip frames (0 if absent), max_frames the -maxsize frames (UINT32_MAX if absent), tables[i] the i-th table the read names (channel i). The host writes each table (with data: min(file, capacity) frames, the rest zeroed; with data NULL: it allocates n = min(file, max_frames) floats, writes them and returns data and capacity = n, and owns them until it frees the ctx), posts Pd's lines and sets result as Pd would; it returns 0 when it wrote the tables, non-zero when it changed none.",
        LOAD_TYPE,
    ),
];

/// The runtime entry points a module with C externals imports (docs/STATE-ABI.md "C externals as
/// units"): (symbol, C declaration, comment). The names are never prefixed by `--symbol-prefix`:
/// two modules in one program share one runtime, each passing its own externals block. A call
/// hook is declared with the signature the runtime defines (`externals/extrt/extrt.c`), without
/// Pd's headers.
const EXT_IMPORTS: &[(&str, &str, &str)] = &[
    (
        "pdlang_extrt_abi_4",
        "void pdlang_extrt_abi_4(void);",
        "The runtime's ABI version (does nothing; called first by pdlang_init): a runtime of another version does not define it, so the link fails naming it.",
    ),
    (
        "pdlang_ext_start_block",
        "#ifndef PDLANG_EXT_COUNTS_DEFINED\n#define PDLANG_EXT_COUNTS_DEFINED\nstruct pdlang_ext_counts { unsigned heap_bytes, obj_bytes, classes, methods, inst, lets, sig, clocks, syms, sym_chars, chain_words; };\n#endif\nint pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *ctx, void *heap, size_t heap_bytes);",
        "Starts the externals runtime for the ctx at sample rate sr, its state laid out from the counts n in the ctx's externals block (block PDLANG_EXT_BLOCK, bytes long; called by pdlang_init after pdlang_extrt_abi_4), every box allocating from the one heap of heap_bytes at heap (pdlang_init_blocks' heap). Every later call passes the block.",
    ),
    (
        "pdlang_ext_setup",
        "int pdlang_ext_setup(void *block, void (*setup)(void));",
        "Runs one class's setup function (its <class>_setup symbol).",
    ),
    (
        "pdlang_ext_new_floats",
        "int pdlang_ext_new_floats(void *block, const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);",
        "Creates one external box of class cls from its n float creation arguments args and returns its instance number; in_lets and out_lets are the inlet and outlet kinds the object was compiled against (a box whose kinds differ is inert).",
    ),
    (
        "pdlang_ext_new_atoms",
        "int pdlang_ext_new_atoms(void *block, const char *cls, int n, const double *args, const char *const *syms, const char *in_lets, const char *out_lets);",
        "As pdlang_ext_new_floats, for a box with a symbol creation argument: atom i is the symbol syms[i] (interned in the ctx's symbol table) when that is not NULL, else the float args[i]. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_table",
        "int pdlang_ext_table(void *block, const char *name, const float *cells, int n);",
        "Binds the table name (interned in the ctx's symbol table) to the n saved points cells (the module's constant) as Pd's array of that name, for a class that reads a table it names at creation; called after the setups, before the first new. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_table_live",
        "int pdlang_ext_table_live(void *block, const char *name, const float *cells, int n);",
        "As pdlang_ext_table, for a table the patch writes at run time: cells are the table's own n cells in the ctx, read again at each lookup of its words. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_fft_points",
        "int pdlang_ext_fft_points(void *block, int npoints);",
        "Takes the FFT tables of the boxes' largest transform, npoints points, from the ctx's heap (pdlang_ext_fft_bytes(npoints) bytes, which PDLANG_HEAP_SIZE counts), for a class that calls Pd's FFT; called after the setups, before the first new. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_dsp",
        "int pdlang_ext_dsp(void *block, int inst, float *const *vecs, int nvecs);",
        "Hands an instance its signal vectors in the ctx (inputs first, then outputs).",
    ),
    (
        "pdlang_ext_perform",
        "void pdlang_ext_perform(void *block, int inst);",
        "Runs an instance's perform routine for one 64-sample tick.",
    ),
    (
        "pdlang_ext_perform_f",
        "void pdlang_ext_perform_f(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), int inst);",
        "Runs an instance's perform routine for one tick; outf, the module's hook, gets each message it sends.",
    ),
    (
        "pdlang_ext_call_f",
        "int pdlang_ext_call_f(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv);",
        "Calls a method of an instance with a message of floats; outf and post are the module's hooks.",
    ),
    (
        "pdlang_ext_call_fs",
        "int pdlang_ext_call_fs(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv, const char *const *syms);",
        "As pdlang_ext_call_f, for a message with a symbol atom: atom i is the symbol syms[i] (looked up in the ctx's symbol table at the call) when that is not NULL, else the float argv[i]. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_call_a",
        "int pdlang_ext_call_a(void *block, void *ud, void (*outa)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv, const char *const *syms), void (*post)(void *ud, int level, const char *line), int inst, int method, int argc, const float *argv, const char *const *syms);",
        "As pdlang_ext_call_fs, for a method whose outlet sends messages under selectors of its own: outa, the module's hook, gets each message's selector, its floats (0 at a symbol) and, when an atom is a symbol, syms with its name (NULL at a float; NULL when every atom is a float). A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_ext_shape_drop",
        "void pdlang_ext_shape_drop(void *block, int inst, int outlet);",
        "Called by outf for a message of a float count its outlet's downstream does not take: posts the drop once per instance.",
    ),
    (
        "pdlang_ext_set_systime",
        "void pdlang_ext_set_systime(void *block, double units);",
        "Sets the logical time (Pd time units) a clock_delay of the next call reads.",
    ),
    (
        "pdlang_ext_clock_take",
        "double pdlang_ext_clock_take(void *block, int inst, int n);",
        "Returns what an instance did to its clock n: -1 untouched, -2 unset, else the delay in Pd time units.",
    ),
    (
        "pdlang_ext_clock_fire_f",
        "int pdlang_ext_clock_fire_f(void *block, void *ud, void (*outf)(void *ud, int inst, int outlet, int mode, int argc, const float *argv), void (*post)(void *ud, int level, const char *line), int inst, int n);",
        "Runs the callback of an instance's clock n; outf and post are the module's hooks.",
    ),
    (
        "pdlang_ext_clock_fire_a",
        "int pdlang_ext_clock_fire_a(void *block, void *ud, void (*outa)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv, const char *const *syms), void (*post)(void *ud, int level, const char *line), int inst, int n);",
        "As pdlang_ext_clock_fire_f, for a callback that sends messages with selectors or symbols: outa is the hook of pdlang_ext_call_a. A runtime without this entry fails the link naming it.",
    ),
    (
        "pdlang_extrt_set_print",
        "int pdlang_extrt_set_print(const void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);",
        "Sets the print hook of the ctx (the object's pdlang_ext_set_print calls it).",
    ),
    (
        "pdlang_extrt_failed",
        "int pdlang_extrt_failed(void *block);",
        "The failures of the runtime's state in the block since its start (the object's pdlang_ext_failed calls it).",
    ),
    (
        "pdlang_extrt_inert",
        "int pdlang_extrt_inert(void *block, int inst);",
        "1 when an instance of the state in the block is inert (the object's pdlang_ext_inert calls it).",
    ),
    (
        "pdlang_extrt_heap_stats",
        "int pdlang_extrt_heap_stats(void *block, pdlang_heap_stats_t *stats);",
        "The heap of the runtime's state in the block (the object's pdlang_heap_stats calls it).",
    ),
];

/// The entry points the object of a patch with C externals defines for its host over the runtime's `pdlang_extrt_*`
/// (`lower/unit/ext.rs` `host_entries`): base name, C declaration, comment. Prefixed by `--symbol-prefix`, as every
/// entry point the object defines; the shared header does not declare them, a header of a patch with externals does.
const EXT_HOST_ENTRIES: &[(&str, &str, &str)] = &[
    (
        "pdlang_ext_set_print",
        "int pdlang_ext_set_print(void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);",
        "Sets the hook that gets each runtime post of this ctx made outside a method call (level 1 error, 2 info); NULL drops them. Returns 0 when the runtime holds the hooks of as many other ctxs as it can (EXTRT_PRINT_HOOKS, 16), else 1.",
    ),
    (
        "pdlang_ext_failed",
        "int pdlang_ext_failed(void *ctx);",
        "The failures of this ctx's externals since its pdlang_init began (each posted once); 0 when every external box runs.",
    ),
    (
        "pdlang_ext_inert",
        "int pdlang_ext_inert(void *ctx, int inst);",
        "1 when instance inst of this ctx (the patch's external boxes, numbered from 0 in the order pdlang_init creates them) is inert.",
    ),
];

/// The host's part of the C externals block: the comment on the entries of [`EXT_HOST_ENTRIES`], then their
/// declarations under `prefix` (`--symbol-prefix`).
fn ext_host_block(prefix: &str) -> String {
    let mut h = String::from(
        "/* The object defines these for the host over the runtime's pdlang_extrt_*; it never calls them itself.
 * The externals runtime posts what fails during pdlang_init (a class it cannot create, a let shape that differs from the descriptor,
 * a heap or object pool too small) outside any method call, so only to the hook pdlang_ext_set_print sets for the ctx: call
 * it before pdlang_init (it is kept across pdlang_init, for the ctx's address), or those posts are dropped. After pdlang_init,
 * test pdlang_ext_failed(ctx) and pdlang_ext_inert(ctx, k): an inert instance does nothing and its outputs stay zero. */\n\n",
    );
    for (base, decl, what) in EXT_HOST_ENTRIES {
        h.push_str(&format!(
            "/* {} */\n{}\n\n",
            what,
            prefixed_decl(decl, base, prefix)
        ));
    }
    h
}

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

/// The counts of the runtime's externals block (the values `pdlang_init` passes `pdlang_ext_start_block`), in the
/// field order of `struct pdlang_ext_counts`: the module's own constant `ext.counts` (`lower/unit/ext.rs`
/// `externals_block`), eleven `i32`. `None` without one, or one of another shape.
fn ext_counts(module: &Module) -> Option<[u64; 11]> {
    let BasicValueEnum::ArrayValue(init) = module.get_global("ext.counts")?.get_initializer()?
    else {
        return None;
    };
    // `[11 x i32] [i32 <v>, i32 <v>, ...]`: the initializer's printed form, each element after its `i32`
    let text = init.print_to_string().to_string();
    let body = text.split_once("] [")?.1.strip_suffix(']')?;
    let vals: Vec<u64> = body
        .split(',')
        .map(|e| e.trim().strip_prefix("i32 ")?.parse().ok())
        .collect::<Option<_>>()?;
    vals.try_into().ok()
}

/// Each block's index in the block table and the name `pdlang_block_info` gives it (its name constant
/// `bi.<index>.name`, `lower/abi.rs` `emit_block_info`), in index order.
fn block_names(module: &Module) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = module
        .get_globals()
        .filter_map(|g| {
            let name = g.get_name().to_str().ok()?.to_string();
            let index = name
                .strip_prefix("bi.")?
                .strip_suffix(".name")?
                .parse()
                .ok()?;
            let init = g.get_initializer()?.into_array_value();
            let text = init.as_const_string()?;
            let text = text.strip_suffix(b"\0").unwrap_or(text);
            Some((index, String::from_utf8_lossy(text).into_owned()))
        })
        .collect();
    out.sort();
    out
}

/// The index in the block table of the externals runtime's block, the block named `externals`. `None` without one.
fn ext_block_index(module: &Module) -> Option<usize> {
    block_names(module)
        .into_iter()
        .find_map(|(i, n)| (n == "externals").then_some(i))
}

/// The C externals heap's minimum in bytes, the constant the module's own `{prefix}pdlang_heap_size` returns (`lower/abi.rs`
/// `emit_ctx_process`). `None` without a defined one (the render ABI) or one that returns no constant.
fn heap_size(module: &Module, prefix: &str) -> Option<u64> {
    let f = module.get_function(&format!("{}pdlang_heap_size", prefix))?;
    let ret = f.get_first_basic_block()?.get_terminator()?;
    match ret.get_operand(0)?.value()? {
        BasicValueEnum::IntValue(v) => v.get_zero_extended_constant(),
        _ => None,
    }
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
pub(crate) fn target_check(triple: &str) -> String {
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
/// of what the library defines: the runtime's entry points and the setup functions.
fn ext_block(
    setups: &[String],
    imports: &[&(&str, &str, &str)],
    triple: &str,
    block: Option<(usize, [u64; 11])>,
    prefix: &str,
) -> String {
    let class_of = |setup: &str| {
        ext_class_names()
            .into_iter()
            .filter_map(pdlang_control::control::ext_class)
            .find(|d| d.setup == setup)
    };
    // A class loaded from `--ext-path`: libpdlang_ext.a holds the built-in classes only, so the user links the
    // class's own C (its library's build, or the source compiled by hand).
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
    let t = ext_build_target(triple);
    h.push_str(&format!(
        " * The object carries the externals runtime but not the classes: link the class libraries after it, libpdlang_ext.a for the\n * built-in classes, which `sh externals/build.sh {} <outdir>` builds for this object's target from their C (docs/USER-GUIDE.md,\n * \"C externals\"). An object built with -fextrt=external imports the runtime instead: link libpdlang_extrt.a after the\n * class libraries too (`sh externals/build.sh {} <outdir> --extrt-only`).\n",
        t, t
    ));
    if setups.iter().any(|s| loaded(s)) {
        h.push_str(" * A class loaded from --ext-path is not in libpdlang_ext.a: link its own C too (the library named above, built by that\n * library, or its source compiled with -DPD and -I externals/include; docs/USER-GUIDE.md, \"Your own external\").\n");
    }
    h.push_str(" * Each ctx keeps the runtime's state in its own externals block, so ctxs of this and other patches run in one process,\n * one call at a time per ctx (docs/STATE-ABI.md, lifetime rule 5). */\n\n");
    if let Some((index, counts)) = block {
        h.push_str(&format!(
            "/* The externals runtime's state is block {} of the block table (`externals`, PDLANG_BLOCK_{}_SIZE bytes): the runtime's\n * extrt_block_bytes of these counts (struct pdlang_ext_counts, in its field order), which pdlang_init passes it. */\n#define PDLANG_EXT_BLOCK {}\n#define PDLANG_EXT_COUNTS {{{}}}\n\n",
            index,
            index,
            index,
            counts
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    h.push_str(
        "#include <stddef.h>\n\n/* The externals runtime's entry points the object calls: the runtime it carries defines them (libpdlang_extrt.a for an\n * object built with -fextrt=external). */\n\n",
    );
    for e in imports {
        h.push_str(&format!("/* {} */\n{}\n\n", e.2, e.1));
    }
    h.push_str(&ext_host_block(prefix));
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
            "/* The setup functions of the classes loaded from --ext-path (their own C). */\n\n",
        );
        for s in own {
            h.push_str(&format!("void {}(void);\n", s));
        }
        h.push('\n');
    }
    h
}

/// The version of the ABI the shared header declares (`PDLANG_CTX_ABI`). Raise it on every
/// incompatible change to anything `shared` declares: a signature, a struct's layout, a
/// constant's value or meaning. An addition (a new entry point, a new hook) is compatible.
///
/// The shared header is generated only by the unit test that compares (and, asked to, rewrites)
/// the committed file, so its generator is test code: the driver writes per-patch headers only.
#[cfg(test)]
pub(crate) const CTX_ABI: u32 = 3;

/// The file name of the shared header, which every per-patch header includes.
pub(crate) const SHARED_NAME: &str = "pdlang.h";

/// Every `-fmath=host` import, float then double per libm function, in `HOST_MATHS` order.
#[cfg(test)]
fn all_maths() -> Vec<String> {
    hostmath::HOST_MATHS
        .iter()
        .flat_map(|b| [format!("pdlang_{}f", b), format!("pdlang_{}", b)])
        .filter_map(|n| hostmath::host_prototype(&n))
        .collect()
}

/// The shared header, `include/pdlang.h`: the whole ctx ABI, the same for every object.
#[cfg(test)]
pub(crate) fn shared() -> String {
    let mut h = comment(&[
        "pdlang.h: the C interface every object pdlang compiles shares (the ctx ABI, docs/STATE-ABI.md).",
        "Generated from the tables of crates/pdlang-driver/src/driver/header.rs. Do not edit: after a change",
        "to those tables, rewrite it with",
        "  ci/container.sh run env PDLANG_WRITE_SHARED_HEADER=1 cargo test -p pdlang-driver shared_header",
        "A host compiles with -I <pdlang>/include and includes the header -emit-header writes for its patch,",
        "which includes this file and adds what differs per patch.",
    ]);
    h.pop();
    h.push_str("#ifndef PDLANG_H\n#define PDLANG_H\n\n#include <stdint.h>\n\n");
    let check = format!("  #if PDLANG_CTX_ABI != {}", CTX_ABI);
    let error = format!(
        "  #error \"this host was written for pdlang ctx ABI {}\"",
        CTX_ABI
    );
    h.push_str(&comment(&[
        "The version of the ABI this file declares. It is raised on every incompatible change to anything",
        "the file declares (a signature, a struct's layout, a constant's value or meaning); an addition is",
        "compatible. A host written against one version can stop a build against another:",
        &check,
        &error,
        "  #endif",
    ]));
    h.pop();
    h.push_str(&format!("#define PDLANG_CTX_ABI {}\n\n", CTX_ABI));
    h.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n");
    let mut seen_types: Vec<&str> = Vec::new();
    for e in TABLE {
        if !e.4.is_empty() && !seen_types.contains(&e.4) {
            seen_types.push(e.4);
            h.push_str(e.4);
            h.push('\n');
        }
    }
    h.push_str(&comment(&[
        "The entry points: an object defines these and the host calls them. Every object defines every",
        "one, whatever its patch; one the patch does not use is a stub (each says what it then does), so",
        "a host needs no weak fallbacks. An object compiled with --symbol-prefix=<id> defines",
        "<id>pdlang_* instead, which the patch's own header declares.",
    ]));
    for e in TABLE.iter().filter(|e| e.1 == Side::Export) {
        h.push_str(&format!("/* {} */\n{}\n\n", e.3, e.2));
    }
    h.push_str(SEND_MESSAGE_WRAPPER);
    h.push_str(&comment(&[
        "-fhost-gui (libpd and pdlang mode): only an object compiled with it defines these entry points,",
        "the box table of an editor build (docs/STATE-ABI.md \"Host GUI table\"); other objects have no stub.",
    ]));
    for e in TABLE.iter().filter(|e| e.1 == Side::HostGuiExport) {
        h.push_str(&format!("/* {} */\n{}\n\n", e.3, e.2));
    }
    h.push_str(&comment(&[
        "The host hooks: the object calls these and the host defines the ones its object calls (the",
        "patch's own header lists them; a missing one fails at the link). Never prefixed: coexisting",
        "objects share them.",
    ]));
    for e in TABLE.iter().filter(|e| e.1 == Side::Import) {
        h.push_str(&format!("/* {} */\n{}\n\n", e.3, e.2));
    }
    h.push_str(&comment(&[
        "-fmath=host: an object compiled with it calls these maths functions instead of libm, and the host",
        "defines the ones it calls (the patch's own header lists them), each with the result of the libm",
        "function of the name without 'pdlang_' (or its own approximation of it). Each is pure: it reads",
        "no memory the object can see and writes none. Never prefixed.",
    ]));
    for p in all_maths() {
        h.push_str(&format!("{};\n", p));
    }
    h.push_str("\n#ifdef __cplusplus\n}\n#endif\n\n#endif /* PDLANG_H */\n");
    h
}

/// The shared header's source-compatibility wrapper for a float-only host (docs/DESIGN-host-abi.md section 1): no
/// ABI symbol, a `static inline` function over `pdlang_send` that takes the receiver's descriptor INDEX (as
/// `pdlang_send` does) and up to `PDLANG_SEND_MESSAGE_MAX` floats.
#[cfg(test)]
const SEND_MESSAGE_WRAPPER: &str = "\
/* For a host that sends floats only, kept for source compatibility; not an ABI symbol (no object
 * defines it): queue a message of n floats f[0..n) (0 <= n <= PDLANG_SEND_MESSAGE_MAX) for the input
 * entry at pdlang_param_info index receiver through pdlang_send, and return what it returns (0 for
 * an n out of range). */
#define PDLANG_SEND_MESSAGE_MAX 16
static inline int32_t pdlang_send_message(void *ctx, int32_t receiver, double delay_ms,
                                          const float *f, int32_t n) {
  pdlang_atom a[PDLANG_SEND_MESSAGE_MAX];
  if (n < 0 || n > PDLANG_SEND_MESSAGE_MAX) return 0;
  for (int32_t i = 0; i < n; i++) { a[i].type = 1; a[i].f = f[i]; a[i].s = 0; }
  return pdlang_send(ctx, receiver, delay_ms, a, n);
}

";

/// The entry points every ctx object defines, whatever its patch: every export of [`TABLE`], in its order (a unit
/// test checks them on a patch with no messages, parameters, input or delay line).
#[cfg(test)]
pub(crate) fn always_defined() -> Vec<&'static str> {
    TABLE
        .iter()
        .filter(|e| e.1 == Side::Export)
        .map(|e| e.0)
        .collect()
}

/// A C comment of `lines`, `/* ` before the first, ` * ` before each other, ` */` after the last,
/// then a blank line.
fn comment(lines: &[&str]) -> String {
    let mut s = String::new();
    for (i, l) in lines.iter().enumerate() {
        s.push_str(if i == 0 { "/* " } else { " * " });
        s.push_str(l);
        s.push_str(if i + 1 == lines.len() { " */\n" } else { "\n" });
    }
    s.push('\n');
    s
}

/// A comment listing `names` under `title`, one per line; nothing for no names.
fn name_list(title: &str, names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let mut s = format!("/* {}\n", title);
    for n in names {
        s.push_str(&format!(" *   {}\n", n));
    }
    s.push_str(" */\n\n");
    s
}

/// The per-patch header for `module`, compiled from the patch `patch_name` for the target triple
/// `triple` (the driver writes the header before any output stamps the module with its triple).
/// `prefix` is `--symbol-prefix`: the entry points the object DEFINES are `{prefix}pdlang_*` in
/// the module and the header declares them under that name (with no prefix, `pdlang.h` declares
/// them); the host-DEFINED hooks (`pdlang_host_print`, `pdlang_host_print_str`,
/// `pdlang_host_send`) and the `-fmath=host` maths imports keep their base names (the host
/// provides them, shared between coexisting patches) and are declared by `pdlang.h`.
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
        // library defines (only a module that imports `pdlang_ext_setup` has such a symbol): `<class>_setup`, or
        // `setup_<class>` with Pd's hex escapes for a class name that is not an identifier (`setup_comb0x2efilt_tilde`).
        if (name.ends_with("_setup") || name.starts_with("setup_"))
            && !name.starts_with("pdlang_")
            && f.count_basic_blocks() == 0
        {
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
        // the host entries of a patch with externals: the externals block declares them
        if defined && EXT_HOST_ENTRIES.iter().any(|e| e.0 == name) {
            continue;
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
            Some(e) if (e.1 != Side::Import) == defined => {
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
    h.push_str(&format!("#ifndef {g}\n#define {g}\n\n"));
    h.push_str(&comment(&[
        "The ctx ABI every object shares: its types, entry points and host hooks, and PDLANG_CTX_ABI",
        "(compile with -I <pdlang>/include).",
    ]));
    h.pop();
    h.push_str(&format!("#include \"{SHARED_NAME}\"\n\n"));
    h.push_str(&target_check(triple));
    if let Some(sizes) = block_sizes(module, prefix) {
        h.push_str(
            "/* The block table at compile time, for a host that places the blocks statically: PDLANG_NUM_BLOCKS\n * blocks, block i PDLANG_BLOCK_<i>_SIZE bytes (the sizes pdlang_block_info returns), and PDLANG_HEAP_SIZE\n * bytes, the least heap pdlang_init_blocks takes (the value of pdlang_heap_size, 0 for a patch whose\n * boxes allocate nothing). PDLANG_BLOCKS_ABI is the version of these macros and of pdlang_init_blocks, raised when\n * either changes. */\n",
        );
        h.push_str("#define PDLANG_BLOCKS_ABI 2\n");
        h.push_str(&format!("#define PDLANG_NUM_BLOCKS {}\n", sizes.len()));
        for (i, s) in sizes.iter().enumerate() {
            h.push_str(&format!("#define PDLANG_BLOCK_{}_SIZE {}\n", i, s));
        }
        h.push_str(&format!(
            "#define PDLANG_HEAP_SIZE {}\n",
            heap_size(module, prefix).unwrap_or(0)
        ));
        h.push('\n');
    }
    let defined: Vec<String> = exports
        .iter()
        .map(|e| format!("{}{}", prefix, e.0))
        .collect();
    let title = if prefix.is_empty() {
        "The object defines these entry points of pdlang.h: the host calls them.".to_string()
    } else {
        format!(
            "The object defines these entry points (--symbol-prefix={}), declared below: the host calls them.",
            prefix
        )
    };
    h.push_str(&name_list(&title, &defined));
    let hooks: Vec<String> = imports.iter().map(|e| e.0.to_string()).collect();
    h.push_str(&name_list(
        "The host must define these hooks of pdlang.h: the object calls them.",
        &hooks,
    ));
    let math_names: Vec<String> = maths.iter().map(|m| m.0.clone()).collect();
    h.push_str(&name_list(
        "-fmath=host: the host must define these maths functions of pdlang.h: the object calls them.",
        &math_names,
    ));
    if !prefix.is_empty() || !ext_imports.is_empty() {
        h.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n");
        if !prefix.is_empty() {
            for e in &exports {
                // The entry point is `{prefix}<base>` in the object; declare it so (the prefix goes
                // right before the symbol name in the C prototype).
                h.push_str(&format!(
                    "/* {} */\n{}\n\n",
                    e.3,
                    prefixed_decl(e.2, e.0, prefix)
                ));
            }
        }
        if !ext_imports.is_empty() {
            let block = ext_block_index(module).zip(ext_counts(module));
            h.push_str(&ext_block(&ext_setups, &ext_imports, triple, block, prefix));
        }
        h.push_str("#ifdef __cplusplus\n}\n#endif\n\n");
    }
    h.push_str(&format!("#endif /* {g} */\n"));
    Ok(h)
}

/// An error when `path`, the per-patch header's destination, is named like the shared header it
/// includes: `#include "pdlang.h"` would then find the per-patch header itself (a quoted include
/// searches the including file's folder first) and never the shared one.
pub(crate) fn check_destination(path: &str) -> Result<(), String> {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string());
    if name.as_deref() == Some(SHARED_NAME) {
        return Err(format!(
            "cannot write the header '{}': it has the name of the shared header it includes; name it with '-emit-header=<file>'",
            path
        ));
    }
    Ok(())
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
                    "hooks of pdlang.h: the object calls them.\n *   pdlang_host_print_str\n */"
                ),
                "{:?}: {}",
                prefix,
                h
            );
            assert!(!h.contains("foo_pdlang_host_print_str"), "{}", h);
        }
        let none = cx.create_module("plain");
        let h = generate(&none, "x86_64-unknown-linux-gnu", "p.pd", "p", "").unwrap();
        assert!(!h.contains("pdlang_host_print_str"), "{}", h);
        // The shared header declares it.
        assert!(shared().contains(
            "void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);"
        ));
    }

    /// A module with a host-loaded `soundfiler read` imports `pdlang_host_load`: its header lists the hook and its two
    /// structs, unprefixed whatever the prefix; a module without one has neither.
    #[test]
    fn the_host_load_hook_is_declared_when_imported_and_never_prefixed() {
        use inkwell::context::Context;
        use inkwell::AddressSpace;
        let cx = Context::create();
        let m = cx.create_module("load");
        let ptr = cx.ptr_type(AddressSpace::default());
        let i32t = cx.i32_type();
        let ty = i32t.fn_type(
            &[
                ptr.into(),
                ptr.into(),
                ptr.into(),
                i32t.into(),
                i32t.into(),
                i32t.into(),
                ptr.into(),
                ptr.into(),
            ],
            false,
        );
        m.add_function("pdlang_host_load", ty, Some(Linkage::External));
        for prefix in ["", "foo_"] {
            let h = generate(&m, "x86_64-unknown-linux-gnu", "p.pd", "p", prefix).unwrap();
            assert!(
                h.contains("hooks of pdlang.h: the object calls them.\n *   pdlang_host_load\n */"),
                "{:?}: {}",
                prefix,
                h
            );
            assert!(!h.contains("foo_pdlang_host_load"), "{}", h);
        }
        let none = cx.create_module("plain");
        let h = generate(&none, "x86_64-unknown-linux-gnu", "p.pd", "p", "").unwrap();
        assert!(!h.contains("pdlang_host_load"), "{}", h);
        let s = shared();
        assert!(
            s.contains("int32_t pdlang_host_load(void *ctx, const char *dir, const char *name,")
        );
        assert!(s.contains("} pdlang_table_buf;") && s.contains("} pdlang_load_result;"));
    }

    /// `include/pdlang.h` is the text [`shared`] generates. With `PDLANG_WRITE_SHARED_HEADER` set the test
    /// writes the file first (the way to regenerate it after a change to the tables).
    #[test]
    fn the_committed_shared_header_is_the_generated_one() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../include")
            .join(SHARED_NAME);
        let want = shared();
        if std::env::var_os("PDLANG_WRITE_SHARED_HEADER").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            have == want,
            "include/pdlang.h differs from the tables of header.rs: rewrite it with\n  \
             ci/container.sh run env PDLANG_WRITE_SHARED_HEADER=1 cargo test -p pdlang-driver shared_header\n\
             and raise CTX_ABI if the change is incompatible (a signature, a struct, a constant)"
        );
    }

    /// The shared header declares every table entry, every type, every maths import in both widths and the ABI
    /// version, inside one `extern "C"` block.
    #[test]
    fn the_shared_header_declares_the_whole_abi() {
        let h = shared();
        for (name, _, decl, _, ty) in TABLE {
            assert!(h.contains(decl), "{}", name);
            assert!(h.contains(ty), "{}", name);
        }
        assert!(h.contains("float pdlang_expf(float);\ndouble pdlang_exp(double);\n"));
        assert!(h.contains("double pdlang_atan2(double, double);\n"));
        assert_eq!(all_maths().len(), 2 * hostmath::HOST_MATHS.len());
        assert!(h.contains(&format!("\n#define PDLANG_CTX_ABI {}\n", CTX_ABI)));
        assert_eq!(h.matches("extern \"C\" {").count(), 1);
        assert!(
            h.find("extern \"C\" {").unwrap() < h.find("typedef struct").unwrap()
                && h.rfind("double pdlang_erfc(double);").unwrap() < h.rfind("\n}\n").unwrap()
        );
        assert!(
            !h.contains("pdlang_ext_"),
            "the externals runtime stays per patch"
        );
    }

    /// `pdlang_send_message` is no ABI symbol: the table lacks it, and the shared header defines it only as the
    /// `static inline` wrapper over `pdlang_send` (docs/DESIGN-host-abi.md section 1), after `pdlang_send`'s
    /// declaration, with its float bound.
    #[test]
    fn send_message_is_a_static_inline_wrapper_over_pdlang_send() {
        assert!(TABLE.iter().all(|e| e.0 != "pdlang_send_message"));
        let h = shared();
        assert_eq!(h.matches("pdlang_send_message(").count(), 1, "{}", h);
        let at = h
            .find("static inline int32_t pdlang_send_message(void *ctx, int32_t receiver,")
            .expect("the wrapper");
        assert!(
            h.find("int32_t pdlang_send(void *ctx, int32_t receiver,")
                .unwrap()
                < at
        );
        assert!(h.contains("\n#define PDLANG_SEND_MESSAGE_MAX 16\n"));
        let body = &h[at..at + h[at..].find("\n}\n").unwrap()];
        assert!(body.contains("pdlang_atom a[PDLANG_SEND_MESSAGE_MAX];"));
        assert!(body.contains("if (n < 0 || n > PDLANG_SEND_MESSAGE_MAX) return 0;"));
        assert!(body.contains("a[i].type = 1; a[i].f = f[i];"));
        assert!(body.contains("return pdlang_send(ctx, receiver, delay_ms, a, n);"));
    }

    /// A per-patch header named like the shared header would include itself.
    #[test]
    fn a_header_named_like_the_shared_one_is_refused() {
        for bad in ["pdlang.h", "out/pdlang.h", "/abs/dir/pdlang.h"] {
            let e = check_destination(bad).unwrap_err();
            assert!(
                e.contains("-emit-header=<file>") && e.contains(bad),
                "{}",
                e
            );
        }
        for ok in ["tone.h", "pdlang.hh", "my_pdlang.h", "pdlang.h/tone.h"] {
            assert!(check_destination(ok).is_ok(), "{}", ok);
        }
    }

    #[test]
    fn every_table_declaration_names_its_symbol() {
        for (name, _, decl, doc, _) in TABLE {
            assert!(decl.contains(&format!(" {}(", name)) || decl.contains(&format!("*{}(", name)));
            assert!(!doc.is_empty());
        }
    }
}
