/* pdlang.h: the C interface every object pdlang compiles shares (the ctx ABI, docs/STATE-ABI.md).
 * Generated from the tables of crates/pdlang-driver/src/driver/header.rs. Do not edit: after a change
 * to those tables, rewrite it with
 *   ci/container.sh run env PDLANG_WRITE_SHARED_HEADER=1 cargo test -p pdlang-driver shared_header
 * A host compiles with -I <pdlang>/include and includes the header -emit-header writes for its patch,
 * which includes this file and adds what differs per patch. */
#ifndef PDLANG_H
#define PDLANG_H

#include <stdint.h>

/* The version of the ABI this file declares. It is raised on every incompatible change to anything
 * the file declares (a signature, a struct's layout, a constant's value or meaning); an addition is
 * compatible. A host written against one version can stop a build against another:
 *   #if PDLANG_CTX_ABI != 3
 *   #error "this host was written for pdlang ctx ABI 3"
 *   #endif */
#define PDLANG_CTX_ABI 3

#ifdef __cplusplus
extern "C" {
#endif

/* The C externals heap of one ctx, as pdlang_heap_stats reports it. Every count starts at pdlang_init. */
typedef struct pdlang_heap_stats {
  uint32_t size;       /* bytes of heap the externals allocate from: what the host gave, from its first byte at an
                          address 16 divides, rounded down to a multiple of 16 */
  uint32_t in_use;     /* bytes allocated now */
  uint32_t peak;       /* the most bytes allocated at one time */
  uint32_t failed;     /* allocations the heap could not hold */
  uint32_t dropped;    /* messages dropped, and undone, because an allocation failed */
} pdlang_heap_stats_t;

typedef struct {       /* one atom of a message */
  uint32_t type;       /* 0 bang, 1 float, 2 symbol */
  float f;             /* a float atom's value; unused for the other types */
  const char *s;       /* a symbol atom's name, NUL-terminated; unused for the other types */
} pdlang_atom;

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
  const char *raw;     /* the @raw / @owl value ("" if none) */
  const char *vtype;   /* a parameter's @hv_param type ("float" if not given); "" for an
                          @raw / @owl parameter without @hv_param and for every other type */
} pdlang_param_info_t;

enum { PDLANG_ACCESS_SAMPLE = 0,    /* the object touches the block every sample */
       PDLANG_ACCESS_CONTROL = 1 }; /* the object touches the block only per message or per tick */
/* One block of the ctx (pdlang_block_info). Block 0 is the hot block, the ctx every other entry point
 * takes; the others follow by descending per_sample, ties smallest first. */
typedef struct {
  const char *name;    /* the block's name, for tools: "hot", "delwrite~ <table>", ... */
  uint32_t size;       /* the block's size in bytes, a multiple of 16 */
  uint32_t align;      /* the alignment in bytes its base needs: 16 */
  int32_t access;      /* how often the object touches it: PDLANG_ACCESS_SAMPLE or PDLANG_ACCESS_CONTROL */
  uint32_t per_sample; /* estimated 4-byte accesses per sample, to rank blocks for placement; not a contract */
  uint32_t offset;     /* the block's byte offset in the one allocation pdlang_init(ctx, sr) places blocks in */
} pdlang_block_info_t;

#define PDLANG_BOX_IN  1u      /* the box takes a user action from the host (pdlang_gui_input, pdlang_box_click) */
#define PDLANG_BOX_OUT 2u      /* the box reports its displayed value to the host (pdlang_host_gui) */
/* One entry of the box table (pdlang_box_info). */
typedef struct {
  const char *id;      /* the box's index path from the root canvas: "12" for root box 12, "7/3" for
                          box 3 of the canvas whose box is root box 7 */
  const char *cls;     /* the class's canonical name: "tgl", "hsl", "msg", "floatatom", ... */
  uint32_t flags;      /* PDLANG_BOX_IN, PDLANG_BOX_OUT or both: what the box does */
} pdlang_box_info_t;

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

/* The entry points: an object defines these and the host calls them. Every object defines every
 * one, whatever its patch; one the patch does not use is a stub (each says what it then does), so
 * a host needs no weak fallbacks. An object compiled with --symbol-prefix=<id> defines
 * <id>pdlang_* instead, which the patch's own header declares. */

/* The size in bytes of the ctx, a multiple of 16: the blocks back to back, then pdlang_heap_size() bytes of heap. The host allocates that many bytes 16-byte aligned, keeps them for as long as it uses the ctx, and frees them. */
int32_t pdlang_ctx_size(void);

/* The highest sample rate in Hz the patch's delay lines hold their full length at, INT32_MAX for a patch without delay lines. Above it pdlang_init shortens each delay line to the buffer it has: the patch runs, every access stays inside the ctx, but its delays are shorter. */
int32_t pdlang_ctx_max_sr(void);

/* Set every byte of state in ctx (pdlang_ctx_size() bytes) to the patch's initial state for sample rate sr in Hz and run its load-time messages (the host hooks may be called): the blocks at their offsets in ctx and a C externals heap of pdlang_heap_size() bytes after them. Call it before any other call that takes ctx; calling it again resets the ctx, the way to change the sample rate. */
void pdlang_init(void *ctx, double sr);

/* pdlang_init for a ctx whose blocks and C externals heap the host places: blocks[i] is the base of block i, for every block of pdlang_block_info (each its size, at its alignment); heap is heap_bytes bytes at an address 16 divides, which the patch's C externals allocate from until the next pdlang_init, at least pdlang_heap_size() for every box and constant message to fit. A smaller heap is still used: a box whose constructor it cannot hold does nothing, and is posted and counted as a failure (pdlang: the externals heap is <n> bytes, the patch's boxes need at least <m>). A patch without C externals ignores heap and heap_bytes (NULL and 0 are fine). Every other call then takes blocks[0] as its ctx. pdlang_init(ctx, sr) is this call with each block at its offset in ctx and a heap of pdlang_heap_size() bytes after the last; both give the same samples. */
void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes);

/* The least C externals heap, in bytes (a multiple of 16), the patch's C externals need: their constructors and the messages of constant arguments the patch sends them. More lets messages of run-time sizes allocate. 0 for a patch without C externals. */
uint32_t pdlang_heap_size(void);

/* Fill *stats with the ctx's C externals heap and return 1; a patch without C externals fills every field with 0 and returns 0. Call it between process calls, from the thread that calls them. */
int32_t pdlang_heap_stats(void *ctx, pdlang_heap_stats_t *stats);

/* Render the next n frames (n >= 1, any n, it may change from call to call) into out[0], the left channel's buffer, and out[1], the right's, each n floats: every sample of both is written (an object built with --host-block-multiple=K renders only the first n & -K). A patch with an adc~ reads silence (pdlang_process_in with every input zero). */
void pdlang_process(void *ctx, float *const *out, int32_t n);

/* The number of audio input channels the patch reads (its highest adc~ channel); 0 for a patch without an adc~. */
int32_t pdlang_num_inputs(void);

/* pdlang_process with audio input: in[c] is input channel c+1's buffer of n floats, for each c < pdlang_num_inputs(); an in[c] may be the same buffer as an out[k]. A patch without an adc~ ignores in, which may then be NULL. */
void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);

/* Queue the message atoms[0..n) for the input entry (type 0, 2 or 4) at pdlang_param_info index receiver, to run delay_ms after the start of the next pdlang_process call, after every message already queued for that time. n == 0 is a bang; otherwise each atom is a float, or, in libpd and pdlang mode built with --host-atoms=all (the default), a float or a symbol (a selector as atom 0; "symbol" then the symbol for a symbol message). Returns 1 when queued, 0 when refused (an index of no input entry, a message the receiver does not take, the queue full); a patch without a host receiver refuses every call. Call it between pdlang_process calls. */
int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);

/* Write entry index of the host descriptor to info and return the number of entries. info == NULL only returns the number; an index out of range writes the entry "invalid parameter index" (type 0, min, max and def 0, raw and vtype ""). The strings live as long as the object. A patch with no entry returns 0 and never writes info. It reads no ctx: callable at any time. */
int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);

/* Write block index of the ctx to info and return the number of blocks. info == NULL only returns the number; an index out of range leaves info untouched. The names live as long as the object. It reads no ctx: callable at any time. */
int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);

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

/* -fhost-gui (libpd and pdlang mode): only an object compiled with it defines these entry points,
 * the box table of an editor build (docs/STATE-ABI.md "Host GUI table"); other objects have no stub. */

/* The number of entries of the box table: one per GUI or message box of the patch, its sub-patches and abstractions included, depth first in file order; 0 for a patch without one. */
int32_t pdlang_box_count(void);

/* Write box table entry index (0 <= index < pdlang_box_count()) to info, unless info is NULL, and return 1; any other index returns 0 and leaves info untouched. The strings live as long as the object. */
int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);

/* Queue a user action on box table entry index, timed as pdlang_send's message: Pd's click (n == 0) or typed value (atoms[0..n)), which sets the box and outputs it. Returns 1 when queued, 0 when refused (an index out of range, a box without a user action or a message box, a count or atom kind the box does not take, the queue full). Call it between pdlang_process calls. */
int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n);

/* Queue a click on the message box at box table entry index, timed as pdlang_send's message: Pd's click, the box's contents run with $1 = 0. Returns 1 when queued, 0 when refused (any box but a message box, the queue full). Call it between pdlang_process calls. */
int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms);

/* The host hooks: the object calls these and the host defines the ones its object calls (the
 * patch's own header lists them; a missing one fails at the link). Never prefixed: coexisting
 * objects share them. */

/* Called for each message a [print] prints, and each line a C external posts (label "pdlang_post", one symbol atom: the line): label is the print's label ("print" without one), atoms[0..n) the message, valid only during the call; ts_samples is its time in samples since pdlang_init. */
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* Called for each 64-sample tick a [print~] prints: s is the text Pd's console shows for it, nine lines each ended by a newline, NUL-terminated, valid only during the call; ts_samples is the tick's end in samples since pdlang_init. */
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);

/* Called for each message the patch sends to the host (an extern send, a MIDI output send, a --host-send name), before the patch's own receivers of the name get it: send is the index of the send's output entry (type 1, 3 or 5) in pdlang_param_info, atoms[0..n) the message, each atom a float (n == 0 a bang), valid only during the call; ts_samples is its time in samples since pdlang_init. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* -fhost-gui: called at the end of pdlang_process, in box table order, once for each box whose displayed value changed during the call (on the first call, once for every value box): index is its box table entry, atoms[0..n) the value the box outputs on a bang (a vu: rms then peak), valid only during the call; ts_samples is the time of the last change in samples since pdlang_init. */
void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* Called during pdlang_init for each load-time [soundfiler] read, in Pd's load order: the file name in the folder dir (the soundfiler's canvas folder relative to the root patch's, "" at the root), skip the -skip frames (0 if absent), max_frames the -maxsize frames (UINT32_MAX if absent), tables[i] the i-th table the read names (channel i). The host writes each table (with data: min(file, capacity) frames, the rest zeroed; with data NULL: it allocates n = min(file, max_frames) floats, writes them and returns data and capacity = n, and owns them until it frees the ctx), posts Pd's lines and sets result as Pd would; it returns 0 when it wrote the tables, non-zero when it changed none. */
int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames, int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result);

/* -fmath=host: an object compiled with it calls these maths functions instead of libm, and the host
 * defines the ones it calls (the patch's own header lists them), each with the result of the libm
 * function of the name without 'pdlang_' (or its own approximation of it). Each is pure: it reads
 * no memory the object can see and writes none. Never prefixed. */

float pdlang_expf(float);
double pdlang_exp(double);
float pdlang_exp2f(float);
double pdlang_exp2(double);
float pdlang_expm1f(float);
double pdlang_expm1(double);
float pdlang_logf(float);
double pdlang_log(double);
float pdlang_log2f(float);
double pdlang_log2(double);
float pdlang_log10f(float);
double pdlang_log10(double);
float pdlang_log1pf(float);
double pdlang_log1p(double);
float pdlang_powf(float, float);
double pdlang_pow(double, double);
float pdlang_sinf(float);
double pdlang_sin(double);
float pdlang_cosf(float);
double pdlang_cos(double);
float pdlang_tanf(float);
double pdlang_tan(double);
float pdlang_asinf(float);
double pdlang_asin(double);
float pdlang_acosf(float);
double pdlang_acos(double);
float pdlang_atanf(float);
double pdlang_atan(double);
float pdlang_atan2f(float, float);
double pdlang_atan2(double, double);
float pdlang_sinhf(float);
double pdlang_sinh(double);
float pdlang_coshf(float);
double pdlang_cosh(double);
float pdlang_tanhf(float);
double pdlang_tanh(double);
float pdlang_asinhf(float);
double pdlang_asinh(double);
float pdlang_acoshf(float);
double pdlang_acosh(double);
float pdlang_atanhf(float);
double pdlang_atanh(double);
float pdlang_cbrtf(float);
double pdlang_cbrt(double);
float pdlang_erff(float);
double pdlang_erf(double);
float pdlang_erfcf(float);
double pdlang_erfc(double);

#ifdef __cplusplus
}
#endif

#endif /* PDLANG_H */
