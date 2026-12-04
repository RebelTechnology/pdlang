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
 *   #if PDLANG_CTX_ABI != 2
 *   #error "this host was written for pdlang ctx ABI 2"
 *   #endif */
#define PDLANG_CTX_ABI 2

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
  uint32_t type;       /* 0 bang, 1 float, 2 symbol */
  float f;
  const char *s;
} pdlang_atom;

typedef struct {
  const char *name;    /* the receive / send name as written */
  uint32_t hash;       /* hvcc's hash of the name */
  int32_t type;        /* 0 parameter in, 1 parameter out, 2 event in, 3 event out,
                          4 receive in (a plain receive the host may send to), 5 send out (a MIDI
                          output send); hvcc lists neither: these entries come after its, the
                          type-4 entries by name, then the type-5 entries by name */
  float min, max, def; /* an event, a receive in or a send out: 0, 0, 0 */
  const char *raw;     /* the @raw / @owl value ("" if none) */
  const char *vtype;   /* the @hv_param type ("float" by default) */
} pdlang_param_info_t;

enum { PDLANG_ACCESS_SAMPLE = 0,    /* touched every sample */
       PDLANG_ACCESS_CONTROL = 1 }; /* touched per message / per tick */
typedef struct {
  const char *name;    /* for tools, e.g. "hot", "delwrite~ <table>" */
  uint32_t size;       /* bytes, a multiple of 16 */
  uint32_t align;      /* bytes, 16 */
  int32_t access;      /* PDLANG_ACCESS_* */
  uint32_t per_sample; /* estimated 4-byte accesses per sample (a rank, not a contract) */
  uint32_t offset;     /* the block's byte offset in the back-to-back pdlang_init(ctx) layout */
} pdlang_block_info_t;

#define PDLANG_BOX_IN  1u      /* the box takes a user action from the host */
#define PDLANG_BOX_OUT 2u      /* the box reports its displayed value to the host */
typedef struct {
  const char *id;      /* the box's index path from the root canvas: "12", "7/3" */
  const char *cls;     /* the class's canonical name: "tgl", "hsl", "msg", "floatatom", ... */
  uint32_t flags;      /* PDLANG_BOX_IN | PDLANG_BOX_OUT */
} pdlang_box_info_t;

typedef struct {
  float *data;         /* in: the table's own block (no -resize), or NULL (-resize: the host allocates)
                          out: where the points are */
  uint32_t capacity;   /* in: floats in data (0 when data is NULL); out: floats in data */
} pdlang_table_buf;
typedef struct {       /* what Pd's soundfiler outlets send; the host fills it on success and on failure */
  uint32_t frames;     /* the frames outlet */
  float sample_rate;   /* the info list: rate, header bytes, channels, bytes per sample, 1 = b / 0 = l */
  int32_t header_size, channels, bytes_per_sample, big_endian;
} pdlang_load_result;

/* The entry points: an object defines these and the host calls them. Every object defines every
 * one, whatever its patch; one the patch does not use is a stub (each says what it then does), so
 * a host needs no weak fallbacks. An object compiled with --symbol-prefix=<id> defines
 * <id>pdlang_* instead, which the patch's own header declares. */

/* Bytes of state to allocate (a multiple of 16). The host allocates it 16-byte aligned and frees it. */
int32_t pdlang_ctx_size(void);

/* Highest sample rate (Hz) the delay lines are sized for; pdlang_init clamps above it. INT32_MAX in a patch without delay lines (no buffer bounds the rate). */
int32_t pdlang_ctx_max_sr(void);

/* Initialise the state in ctx for sample rate sr. Call once before any process call. */
void pdlang_init(void *ctx, double sr);

/* Initialise host-placed blocks: blocks[i] is block i's base (its size/align/offset from pdlang_block_info). pdlang_init(ctx) is the single-tier wrapper. */
void pdlang_init_blocks(void *const *blocks, double sr);

/* Render one block of n >= 1 frames: out[0] is the left channel's buffer, out[1] the right's, each n floats. A patch with an adc~ reads silence (pdlang_process_in with every input zero). */
void pdlang_process(void *ctx, float *const *out, int32_t n);

/* Number of audio input channels the patch reads (the highest adc~ channel); 0 without an adc~. */
int32_t pdlang_num_inputs(void);

/* Like pdlang_process with input: in[c] is input channel c+1's buffer of n floats for c < pdlang_num_inputs(); in[c] may equal an out[k]. A patch without an adc~ ignores in (pdlang_process). */
void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);

/* Queue a message for the input entry at pdlang_param_info index receiver: n float atoms, or a bang (n == 0); libpd / pdlang mode at --host-atoms=all (the default) also symbol S and selectors (atom 0 a symbol); 1 = queued, 0 = refused. A patch without a host receiver refuses every call. */
int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);

/* Describe host parameter number index; returns the number of entries. A patch without host parameters has 0 entries and never writes info. */
int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);

/* Describe ctx block number index (0 = hot); returns the block count. info == NULL returns the count. */
int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);

/* Source compatibility for a float-only host, no ABI symbol: queue a message of n floats
 * (0 <= n <= PDLANG_SEND_MESSAGE_MAX) for the input entry at pdlang_param_info index receiver
 * through pdlang_send; 1 = queued, 0 = refused. */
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

/* The number of entries of the box table: the patch's GUI and message boxes. */
int32_t pdlang_box_count(void);

/* Describe box table entry index (0 <= index < pdlang_box_count()): fills info (when not NULL) and returns 1; any other index returns 0 and leaves info untouched. */
int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);

/* Queue a user action on box table entry index (Pd's click or typed value: set and output it, delivered as pdlang_send's message): n atoms, none for a click; 1 = queued, 0 = refused (a box without a user action, a kind or count it does not take, a full pool; docs/STATE-ABI.md, Host GUI input and display). */
int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n);

/* Queue a click on the message box at box table entry index (Pd's click: the box runs with $1 = 0); 1 = queued, 0 = refused (any box but a message box, a full pool). */
int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms);

/* The host hooks: the object calls these and the host defines the ones its object calls (the
 * patch's own header lists them; a missing one fails at the link). Never prefixed: coexisting
 * objects share them. */

/* Called for each [print label] message; ts_samples is the time within the run. */
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* Called for each block a [print~] posts; s is its nine NUL-terminated lines, each ended by a newline, valid only during the call; ts_samples is the tick end. */
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s);

/* Called for each message the patch sends to the host (MIDI out, extern sends); send is the index of the send's pdlang_param_info entry (type 1, 3 or 5), each atom a float, a bang n == 0. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* -fhost-gui: called at the end of pdlang_process, in box table order, once for each box whose displayed value changed during the call (every value box on the first call); atoms is the value (a vu: rms, peak), valid only during the call; ts_samples is the time of the last change. */
void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* Called during pdlang_init for each load-time [soundfiler] read, in Pd's load order (dir: the canvas folder, "" at the root; skip: -skip; max_frames: -maxsize, UINT32_MAX if absent). Writes each table (a block: min(file, capacity) frames, the rest zeroed; NULL: allocates n = min(file, max_frames) floats and returns data and capacity = n), posts Pd's lines and sets result as Pd would; returns 0 if the tables were written, non-zero if nothing changed (docs/STATE-ABI.md "Sound files"). */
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
