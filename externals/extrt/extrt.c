/* extrt.c: the part of Pd's m_pd.h API (Pd 0.56-5, vendored unmodified in externals/include/m_pd.h) that a compiled
 * external calls, implemented over fixed pools. There is no malloc: every table lives in the runtime's state, one block
 * laid out from counts (`struct extrt` and its tables below) in a block the patch gives (pdlang_ext_start_block), and
 * a class setup's allocations in the setup pool `K`; getbytes / resizebytes / freebytes, and an external's own
 * malloc / calloc / realloc / free (renamed to `pdlang_ext_malloc` ... when it is compiled), are served from the ctx's
 * one fixed heap, which the patch gives the start. Functions Pd's m_pd.h declares that a class must not use here (GUI, files, threads, named state but the tables
 * the patch registers (`pdlang_ext_table`), stdio but `fprintf`, which posts the line: `pdlang_ext_eprintf`, the wall
 * clock but `time`, which reads 0: `pdlang_ext_time`) are deliberately not defined, so a class that calls one fails to
 * resolve it and the descriptor generator names that symbol as its refusal cause.
 *
 * Plain C99: string.h, stdarg.h, setjmp.h, time.h (time_t only), vsnprintf, math.h only. With -DEXTRT_NO_STDIO (the Cortex-M build) the one
 * stdio call, vsnprintf in `vsay`, is replaced by the formatter below, so the library references no libc stdio.
 * Host entry points are `pdlang_ext_*`, those a compiled patch calls, each given the patch's externals block, and
 * `pdlang_extrt_*`, which the module's own `pdlang_ext_set_print`, `pdlang_ext_failed` and `pdlang_ext_inert` (the host's,
 * which take its ctx) call; the header `-emit-header` writes for a patch with externals declares them.
 * Compile with -DEXTRT_DESCRIBE to add `pdlang_ext_describe`, the introspection the descriptor generator reads.
 *
 * Ported from Pd: the class slots and their default rules (src/m_class.c:298-390), the typed-argument marshalling of
 * pd_typedmess (:1001-1198, in argument order so it is correct for ABIs that pass floats and pointers in one sequence),
 * inlet / outlet records (src/m_obj.c:58-90,547-570), class_domainsignalin (:819-841), the clock list (src/m_sched.c:60-125). */
#include "m_pd.h"
#include "m_imp.h"
#include "g_canvas.h"
#include <math.h>
#include <stdarg.h>
#include <string.h>
#include <setjmp.h>
#include <time.h>

#undef class_addbang
#undef class_addsymbol
#undef class_addlist
#undef class_addanything

/* The entry-point ABI version (`pdlang_extrt_abi_<EXTRT_ABI>` below); another value builds a runtime a compiled patch
 * of this version does not link with. */
#ifndef EXTRT_ABI
#define EXTRT_ABI 4
#endif
/* The print hooks of the ctxs (pdlang_extrt_set_print): at most this many ctxs of a process have one. */
#ifndef EXTRT_PRINT_HOOKS
#define EXTRT_PRINT_HOOKS 16
#endif
/* The setup pool: what a class's setup function allocates (a table its source caches in a static, ELSE's sine and fade
 * tables) lives as long as the process, as in Pd, where a setup runs once. It is `K` below, kept by every start, and
 * MAX_KEEP blocks at most: the runtime's one static store besides the builtin symbols, the host's hooks and the state
 * before a start (`extrt_refused`). */
#ifndef EXTRT_KEEP_BYTES
#define EXTRT_KEEP_BYTES (1 << 20)
#endif
#ifndef MAX_KEEP
#define MAX_KEEP 32
#endif
/* The state's tables are sized by the counts a start is given (`struct pdlang_ext_counts` below): a compiled patch passes
 * those of its own boxes, from their descriptors, and the symbol table, its characters and the perform chain words of one
 * instance, which no descriptor bounds, at its target's values (`ExtClass::extrt_counts`,
 * crates/pdlang-control/src/control/ext.rs). The library itself holds no state of its own.
 *
 * The introspection build (-DEXTRT_DESCRIBE: the descriptor generator's driver, externals/ext_pool_check.sh's measure,
 * externals/test_extrt_objects.c) keeps a static state that `pdlang_ext_reset` lays out for the sizes below (8 MiB of heap,
 * which holds ELSE's filterdelay~'s 4 MiB, 1 MiB of object pool, which holds ELSE's pink~'s 163,936 B; 32 classes, 128
 * instances and 256 inlets and 256 outlets, the compiler's caps, ext_boxes in crates/pdlang-control/src/control/ext_q.rs),
 * each settable with -D: a tool measures one class there without knowing its counts first. */
#ifdef EXTRT_DESCRIBE
#ifndef EXTRT_HEAP_BYTES
#define EXTRT_HEAP_BYTES (1 << 23)
#endif
#ifndef EXTRT_OBJ_BYTES
#define EXTRT_OBJ_BYTES (1 << 20)
#endif
#ifndef MAX_CLASSES
#define MAX_CLASSES 32
#endif
#ifndef MAX_METHODS
#define MAX_METHODS 64
#endif
#ifndef MAX_SYMS
#define MAX_SYMS 256
#endif
#ifndef SYM_CHARS
#define SYM_CHARS 4096
#endif
#ifndef MAX_INST
#define MAX_INST 128
#endif
#ifndef MAX_LETS
#define MAX_LETS 256
#endif
#ifndef MAX_SIG
#define MAX_SIG 16
#endif
#ifndef MAX_CLOCKS
#define MAX_CLOCKS 16
#endif
#ifndef CHAIN_WORDS
#define CHAIN_WORDS 160
#endif
#endif
#define NPRINT 1000
#define TIMEUNITPERMSEC (32. * 441.)

enum { M_SETUP, M_INIT, M_METHOD, M_PERFORM };

typedef void (*pdlang_ext_print_fn)(void *ud, int level, const char *line);
typedef void (*pdlang_ext_out_fn)(void *ud, int inst, int outlet, int mode, t_symbol *sel, int argc, t_atom *argv);
/* the outlet hook of pdlang_ext_call_f: a message of floats only, so the caller names no t_atom layout */
typedef void (*pdlang_ext_outf_fn)(void *ud, int inst, int outlet, int mode, int argc, const float *argv);
/* the outlet hook of pdlang_ext_call_a: each message's selector (Pd's `bang`, `float`, `symbol`, `list` or an
 * `anything`'s own), its atoms as floats (0 at a symbol) and, only when an atom is a symbol, `syms` with the name at a
 * symbol and NULL at a float (NULL when every atom is a float) */
typedef void (*pdlang_ext_outa_fn)(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv,
    const char *const *syms);

/* ---- Pd's builtin symbols (gensym returns these for their names) -------------------------------------------- */
t_symbol s_pointer = {"pointer", 0, 0}, s_float = {"float", 0, 0}, s_symbol = {"symbol", 0, 0}, s_bang = {"bang", 0, 0},
    s_list = {"list", 0, 0}, s_anything = {"anything", 0, 0}, s_signal = {"signal", 0, 0}, s__N = {"#N", 0, 0},
    s__X = {"#X", 0, 0}, s_x = {"x", 0, 0}, s_y = {"y", 0, 0}, s_ = {"", 0, 0};
int pd_compatibilitylevel = 100000;

static t_symbol *const builtin[] = {&s_pointer, &s_float, &s_symbol, &s_bang, &s_list, &s_anything, &s_signal, &s__N,
    &s__X, &s_x, &s_y, &s_};

/* ---- records ------------------------------------------------------------------------------------------------ */
struct meth { t_symbol *sel; t_method fn; unsigned char args[MAXPDARG + 1]; };
struct _class {
    t_symbol *name; t_newmethod newm; t_method freem; size_t size; int flags;
    unsigned char newargs[MAXPDARG + 1];
    int sigin;                       /* c_floatsignalin: > 0 the field's offset, -1 a "signal" method, 0 none */
    int firstin, patchable;
    t_method slot[5];                /* bang, float, symbol, list, anything; 0 = Pd's default rule */
    int nmeth;                       /* the entries of its method table (class_meths), at most the count `methods` */
};
enum { S_BANG, S_FLOAT, S_SYMBOL, S_LIST, S_ANY };
/* `scalar` is the last float a signal inlet received (`has_scalar`): the constant signal Pd reads at an unconnected signal inlet */
struct _inlet { struct _inlet *next; t_object *owner; t_pd *dest; t_symbol *from, *to; t_float *fp; t_symbol **sp; t_float scalar; int has_scalar; };
struct _outlet { struct _outlet *next; t_object *owner; t_symbol *sym; int inst, index; };
/* `touched`: the external set or unset the clock since the host last read it (pdlang_ext_clock_take) */
struct _clock { t_pd *owner; t_method fn; double settime, unit; int inst, used, touched; };

/* A heap: a first-fit free list kept inside the free chunks of `limit` bytes at `base` (a multiple of 16, at an address
 * 16 divides); offsets are in 16-byte units. A state has one, `S.h`, which every instance allocates from: in a patch's
 * state the memory the start is given, in the introspection build the state's own heap table. */
struct xheap {
    unsigned char *base;
    size_t limit, used;
    unsigned free_head; /* offset of the first free chunk + 1, 0 = none */
};

/* An instance record. Its signals, fills, chain and inlet kinds are its rows of the state's tables of those names
 * (inst_sig, inst_fill, inst_chain, inst_conn): `sig` and `fill` hold the count `sig` entries per instance, `chain` the
 * count `chain_words`, `conn` the count `lets` + 2. A `fill` entry is the inlet whose scalar fills that signal input
 * before each perform (a `k` in the caller's `in_lets`), or 0; `conn` the inlet kinds the caller compiled against
 * (`in_lets` of pdlang_ext_new, empty when it passed none): an `s` is an inlet with a signal connection, what
 * linetraverser_next reports. */
typedef struct {
    t_class *cls; t_pd *obj; int live, inert, posted_full, nsigin, nsigout, nsig, chain_n;
    t_sample *const *vecs;
    /* the main signal inlet is a `k`: filled before each perform from its CLASS_MAINSIGNALIN field (zeros without one) */
    int fill_main;
    int n_alloc_perform, n_emit_perform, n_clocks, posted_shape;
    const char *refusal;
} inst_t;

/* The record that makes a method call atomic (run_method): a copy of the object struct, the heap pieces the call took
 * (blocks it allocated, regions a block grew into in place), the frees it made, deferred to its return (a whole block, or
 * the tail an in-place shrink gives back), and the runtime's header words it rewrote (a malloc block's size and mark).
 * On a dropped call the words and the struct are put back and the pieces freed, so the object keeps its old blocks.
 * `lost` names why a call is not undone: more than ATOMIC_BLOCKS of one kind, a struct past ATOMIC_COPY bytes, a call
 * that needed the blocks it freed (its frees were made at once and the allocation tried again), or a method of the same
 * instance run inside it; a lost record holds no deferred frees. It lives on the C stack of run_method, as its frame does:
 * one per method call in progress, 480 bytes on thumbv7em and wasm32 and 672 on x86_64. */
#define ATOMIC_BLOCKS 8
#define ATOMIC_COPY 256u
enum { LOST_NONE, LOST_RECORD, LOST_SIZE, LOST_REUSE, LOST_NESTED };
struct piece { unsigned char *p; unsigned units; };
struct atomic {
    int lost, ntaken, nfreed, nwords;
    struct piece taken[ATOMIC_BLOCKS], freed[ATOMIC_BLOCKS];
    struct { size_t *at; size_t was; } words[ATOMIC_BLOCKS];
    size_t size;
    unsigned char copy[ATOMIC_COPY] __attribute__((aligned(16)));
};
/* `rec`: the atomic record of a method call (M_METHOD), 0 for every other frame */
struct frame { jmp_buf jb; int mode, inst; struct frame *prev; struct atomic *rec; };

#define UNIT 16u

/* The sizes of a state's tables: the heap and the object pool in bytes (in a patch's state the heap is not a table of
 * the block but the memory the start is given, and `heap_bytes` the least of it the patch's boxes need, which the start
 * holds that memory to); then the class table, the methods of one class,
 * the instance table, the inlet table and the outlet table (each `lets` records), the signal lets of one instance and
 * the clock table, the eight a compiled patch derives from its boxes' descriptors; then the three no descriptor bounds:
 * the symbol table, its characters and the perform chain words of one instance. The header -emit-header writes for a
 * patch with externals gives its counts as `PDLANG_EXT_COUNTS`. */
struct pdlang_ext_counts {
    unsigned heap_bytes, obj_bytes, classes, methods, inst, lets, sig, clocks, syms, sym_chars, chain_words;
};

/* The runtime's per-ctx state: this header, then its tables, in one block laid out from the counts `n` (extrt_layout).
 * Every access goes through `extrt_cur`, the current state (`S` below is `*extrt_cur`): the runtime finds its state
 * through that pointer, never by the name of the storage that holds it. Each entry point a patch calls sets it from the
 * block it is given (state_of: `magic` tells a started block from one refused or never started) and puts the caller's
 * back on return. `key` is the ctx the state belongs to, whose print hook gets the posts made outside a method call. */
struct extrt {
    unsigned magic;
    struct pdlang_ext_counts n;
    const void *key;
    t_float sr; int blk;
    /* the hooks of the running pdlang_ext_call_f (nested calls restore the caller's); pdlang_ext_call_a's atom hook is
     * extrt_couta, below, outside the header so that the block a patch's counts need is the same with it */
    pdlang_ext_print_fn cprint; pdlang_ext_outf_fn cout; void *callud;
    double systime;
    /* the heap every instance allocates from, the measurements the introspection build reports (heap_hi an offset in
     * S.h; heap_fail counts every pool's refusals), and the two counts pdlang_extrt_heap_stats reports: the heap's
     * refused allocations and the method calls one dropped */
    struct xheap h;
    size_t heap_hi, heap_peak_used;
    int heap_calls, heap_fail;
    unsigned heap_refused, heap_dropped;
    size_t obj_top;
    int nsyms, nchars, nclasses, ninst, ninlets, noutlets, nclocks;
    struct frame *frame;
    int failed;
    /* the FFT tables (pdlang_ext_fft_points), a block of the heap; 0 before that call, or the static `fft_posted` once
     * a transform past no tables has posted */
    struct fft_area *fft;
    /* the tables, in the block after this header in this order (extrt_layout): the heap (the introspection build's,
     * which has no pointer here: pdlang_ext_reset gives its static table to the start; none in a patch's state) and
     * the object pool, the
     * clocks, the classes and their methods (class k's are `meths` from k * n.methods), the instances and their
     * rows (inst_t), the symbols, the inlets and outlets; then the two tables of characters, which need no alignment
     * and so start right after the outlets, and have no pointer here: the symbols' characters (state_symchars) and
     * the instances' inlet kinds (inst_conn) */
    unsigned char *objpool;
    struct _clock *clocks;
    t_class *classes; struct meth *meths;
    inst_t *insts; t_signal *sigs; t_inlet **fills; t_int *chains;
    t_symbol *syms;
    struct _inlet *inlets; struct _outlet *outlets;
};

/* The alignment of a table's type, as C lays out a member of it after a char */
#define ALIGN_PROBE(name, T) struct align_##name { char c; T t; }
#define ALIGN_OF(name) offsetof(struct align_##name, t)
ALIGN_PROBE(clock, struct _clock); ALIGN_PROBE(class, t_class); ALIGN_PROBE(meth, struct meth); ALIGN_PROBE(inst, inst_t);
ALIGN_PROBE(signal, t_signal); ALIGN_PROBE(fill, t_inlet *); ALIGN_PROBE(word, t_int); ALIGN_PROBE(sym, t_symbol);
ALIGN_PROBE(inlet, struct _inlet); ALIGN_PROBE(outlet, struct _outlet);

/* The next table, `count` x `times` records of `size` bytes, at the first offset from *off that `align` divides: its
 * offset, with *off moved past it. 0 (and *off 0, so every later table is 0) when the block passes a size_t. */
static size_t lay(size_t *off, size_t align, size_t count, size_t times, size_t size)
{
    size_t at = (*off + align - 1) / align * align, n;
    if (!*off || at < *off || (times && count > (size_t)-1 / times)) return *off = 0;
    n = count * times;
    if (n && size > ((size_t)-1 - at) / n) return *off = 0;
    *off = at + n * size;
    return at;
}

/* The layout of a state of counts `n`: the header, then each table at the first offset its type's alignment divides, the
 * heap and the object pool at a multiple of 16 (UNIT), in the order of struct extrt_static below; the block's size is a
 * multiple of 16. Only the introspection build lays out a heap: a patch's heap is the memory its start is given, so its
 * block holds none and `heap_bytes` sizes no table. A block is placed at an address 16 divides. With `s`, the header's
 * table pointers are set for a block
 * at `s`. Returns the block's size in bytes, 0 when it passes a size_t. The compiler sizes a patch's `externals` block
 * with a mirror of this function and of the records' sizes per target (`ExtrtCounts::block_bytes`,
 * crates/pdlang-control/src/control/ext.rs): a change to the layout or to a record changes it too, and `make -C tests
 * extlib` compares the two on native, wasm32 and thumbv7em. */
static size_t extrt_layout(const struct pdlang_ext_counts *n, struct extrt *s)
{
    size_t off = sizeof(struct extrt);
#ifdef EXTRT_DESCRIBE
    lay(&off, UNIT, n->heap_bytes, 1, 1);
#endif
    size_t obj = lay(&off, UNIT, n->obj_bytes, 1, 1);
    size_t clocks = lay(&off, ALIGN_OF(clock), n->clocks, 1, sizeof(struct _clock));
    size_t classes = lay(&off, ALIGN_OF(class), n->classes, 1, sizeof(t_class));
    size_t meths = lay(&off, ALIGN_OF(meth), n->classes, n->methods, sizeof(struct meth));
    size_t insts = lay(&off, ALIGN_OF(inst), n->inst, 1, sizeof(inst_t));
    size_t sigs = lay(&off, ALIGN_OF(signal), n->inst, n->sig, sizeof(t_signal));
    size_t fills = lay(&off, ALIGN_OF(fill), n->inst, n->sig, sizeof(t_inlet *));
    size_t chains = lay(&off, ALIGN_OF(word), n->inst, n->chain_words, sizeof(t_int));
    size_t syms = lay(&off, ALIGN_OF(sym), n->syms, 1, sizeof(t_symbol));
    size_t inlets = lay(&off, ALIGN_OF(inlet), n->lets, 1, sizeof(struct _inlet));
    size_t outlets = lay(&off, ALIGN_OF(outlet), n->lets, 1, sizeof(struct _outlet));
    lay(&off, 1, n->sym_chars, 1, 1);
    lay(&off, 1, n->inst, (size_t)n->lets + 2, 1);
    lay(&off, UNIT, 0, 1, 1);
    if (s && off) {
        unsigned char *b = (unsigned char *)s;
        s->objpool = b + obj; s->clocks = (struct _clock *)(b + clocks);
        s->classes = (t_class *)(b + classes); s->meths = (struct meth *)(b + meths);
        s->insts = (inst_t *)(b + insts); s->sigs = (t_signal *)(b + sigs); s->fills = (t_inlet **)(b + fills);
        s->chains = (t_int *)(b + chains); s->syms = (t_symbol *)(b + syms);
        s->inlets = (struct _inlet *)(b + inlets); s->outlets = (struct _outlet *)(b + outlets);
    }
    return off;
}
/* The bytes of a block that holds a state of counts `n` (pdlang_ext_start_block); 0 when no size_t does. */
size_t extrt_block_bytes(const struct pdlang_ext_counts *n) { return n ? extrt_layout(n, 0) : 0; }

#ifdef EXTRT_DESCRIBE
/* The introspection build's static state, which pdlang_ext_reset lays out for the counts of the -D sizes above. Its
 * members are the header and the tables in extrt_layout's order, so C lays it out as extrt_layout does: pdlang_ext_reset
 * refuses it, as any block too small, if the two ever differ. */
static const struct pdlang_ext_counts extrt_defaults = {EXTRT_HEAP_BYTES, EXTRT_OBJ_BYTES, MAX_CLASSES, MAX_METHODS,
    MAX_INST, MAX_LETS, MAX_SIG, MAX_CLOCKS, MAX_SYMS, SYM_CHARS, CHAIN_WORDS};
static struct extrt_static {
    struct extrt hdr;
    unsigned char heap[EXTRT_HEAP_BYTES] __attribute__((aligned(16)));
    unsigned char objpool[EXTRT_OBJ_BYTES] __attribute__((aligned(16)));
    struct _clock clocks[MAX_CLOCKS];
    t_class classes[MAX_CLASSES]; struct meth meths[MAX_CLASSES * MAX_METHODS];
    inst_t insts[MAX_INST]; t_signal sigs[MAX_INST * MAX_SIG]; t_inlet *fills[MAX_INST * MAX_SIG];
    t_int chains[MAX_INST * CHAIN_WORDS];
    t_symbol syms[MAX_SYMS];
    struct _inlet inlets[MAX_LETS]; struct _outlet outlets[MAX_LETS];
    char symchars[SYM_CHARS]; char conns[MAX_INST * (MAX_LETS + 2)];
} extrt_state;
#endif
/* The state before the first start and of a refused or never started block (pdlang_ext_start_block, state_of): no
 * tables (every count 0), and every call that would run an external's code inert; after a refusal its `failed` is 1. */
static struct extrt extrt_refused;
/* The current state. Thread-local on a native target, so two threads may each run a ctx of their own; wasm32 and
 * Cortex-M have one thread and a plain pointer. */
#if defined(__wasm__) || (defined(__arm__) && !defined(__unix__) && !defined(__APPLE__))
#define EXTRT_TLS
#else
#define EXTRT_TLS __thread
#endif
static EXTRT_TLS struct extrt *extrt_cur = &extrt_refused;
/* The atom hook of the running pdlang_ext_call_a, 0 outside one: each entry that runs an external's code sets its own
 * (the float entries 0) and restores the caller's, so at most one of it and the state's `cout` is set while a call
 * runs. */
static EXTRT_TLS pdlang_ext_outa_fn extrt_couta;
#define S (*extrt_cur)
#define REFUSED (extrt_cur == &extrt_refused)
/* `magic` of a state a start laid out; any other value (a refused start writes 0) is the refused state */
#define EXTRT_MAGIC 0x65787472u

/* The state of `block`, a patch's externals block: the current state for NULL, the refused state for a block not
 * at an address 16 divides or that no start laid out. */
static struct extrt *state_of(void *block)
{
    struct extrt *s = (struct extrt *)block;
    if (!s) return extrt_cur;
    return ((size_t)s & 15u) || s->magic != EXTRT_MAGIC ? &extrt_refused : s;
}
/* The block parameter of each entry point a compiled patch calls (its externals block, NULL the current state),
 * and the entry's own: ENTER makes the block's state current, LEAVE puts the caller's back. The introspection build
 * has one static state and no patch, so its entry points take no block and run on the current state. */
#ifdef EXTRT_DESCRIBE
#define BLOCK_ARG
#define BLOCK 0
#else
#define BLOCK_ARG void *block,
#define BLOCK block
#endif
#define ENTER struct extrt *const extrt_caller = extrt_cur; extrt_cur = state_of(BLOCK)
#define LEAVE (extrt_cur = extrt_caller)

/* A class's method table and an instance's rows of the per-instance tables */
static struct meth *class_meths(const t_class *c) { return S.meths + (size_t)(c - S.classes) * S.n.methods; }
static t_signal *inst_sig(const inst_t *in) { return S.sigs + (size_t)(in - S.insts) * S.n.sig; }
static t_inlet **inst_fill(const inst_t *in) { return S.fills + (size_t)(in - S.insts) * S.n.sig; }
static t_int *inst_chain(const inst_t *in) { return S.chains + (size_t)(in - S.insts) * S.n.chain_words; }
static char *state_symchars(void) { return (char *)(S.outlets + S.n.lets); }
static char *inst_conn(const inst_t *in) { return state_symchars() + S.n.sym_chars + (size_t)(in - S.insts) * ((size_t)S.n.lets + 2); }

/* The process-wide hooks (pdlang_ext_hooks, the descriptor generator's and the runtime tests'): `print` with `pud`,
 * `out` with `ud`. Every start, on any block, keeps them. */
static struct { pdlang_ext_print_fn print; void *pud; pdlang_ext_out_fn out; void *ud; } H;

/* The print hook of each ctx (pdlang_extrt_set_print), by the ctx's address: kept outside every state, so a host sets
 * it before pdlang_init, which zeroes the state, and the hook gets that init's posts. */
static struct { const void *key; pdlang_ext_print_fn print; void *ud; } P[EXTRT_PRINT_HOOKS];
static int nprint;

/* The setup pool (EXTRT_KEEP_BYTES), outside `S` so that a start keeps it. A compiled patch runs every class's setup
 * again at each start, and a setup that finds its table already made (its source's static still set) allocates nothing: the table is
 * still here. A setup that allocates again gets the block it got the first time (the same setup function, the same
 * place in its sequence of allocations, the same size), zeroed, so repeated starts do not fill the pool. A block of the
 * pool is never freed. */
static struct keep {
    struct { void (*setup)(void); unsigned seq; size_t off, n; } rec[MAX_KEEP];
    int nrec;
    size_t top;
    void (*setup)(void); unsigned seq;   /* the running setup and the allocations it has made */
    unsigned char pool[EXTRT_KEEP_BYTES] __attribute__((aligned(16)));
} K;

/* ---- the formatter of a build without libc stdio (-DEXTRT_NO_STDIO) ------------------------------------------------------
 * `extrt_vformat` is vsnprintf for what a post needs: `%d %i %u %x %X %c %s %%` with the `l` and `z` length modifiers, a
 * width (a number or `*`), the `-` and `0` flags, a precision (`%.3s`, and the decimals of a double), and `%f %e %g` of a
 * double, `inf` and `nan` as glibc prints them (`-nan` for a NaN with its sign bit set). Anything else is copied as written
 * (`%` and the character). The output is always terminated and never past `n`; a precision of a double above FMT_PREC_MAX is
 * FMT_PREC_MAX, and an integer's precision is ignored.
 * A double is converted exactly (the digits are those of glibc, which rounds the true binary value half to even): the value
 * m * 2^e2 * 10^k is a big integer built with 16-bit limbs, so that every product and quotient stays in 32-bit arithmetic
 * (no libgcc division). */
#ifdef EXTRT_NO_STDIO
#define FMT_LIMBS 80      /* 1280 bits: the largest double (1081 bits with the half bit) scaled by 10^FMT_PREC_MAX */
#define FMT_PREC_MAX 40
#define FMT_DIGITS 360    /* the 309 integer digits of the largest double and FMT_PREC_MAX decimals, with the digit pairs' slack */

typedef char fmt_long_is_size_t[sizeof(size_t) == sizeof(unsigned long) ? 1 : -1];
typedef unsigned short fmt_limb;
typedef struct { fmt_limb w[FMT_LIMBS]; int n; } fmt_big; /* n limbs in use, least significant first, none zero at the top */

static void big_trim(fmt_big *b) { while (b->n > 0 && !b->w[b->n - 1]) b->n--; }
static void big_mul(fmt_big *b, unsigned m) /* m < 65536 */
{
    unsigned c = 0;
    int i;
    for (i = 0; i < b->n; i++) { c += (unsigned)b->w[i] * m; b->w[i] = (fmt_limb)c; c >>= 16; }
    if (c && b->n < FMT_LIMBS) b->w[b->n++] = (fmt_limb)c;
}
static unsigned big_div(fmt_big *b, unsigned d) /* d < 65536; returns the remainder */
{
    unsigned r = 0;
    int i;
    for (i = b->n - 1; i >= 0; i--) { r = (r << 16) | b->w[i]; b->w[i] = (fmt_limb)(r / d); r %= d; }
    big_trim(b);
    return r;
}
static void big_shl(fmt_big *b, int s)
{
    int ws = s / 16, bs = s % 16, i;
    unsigned c = 0;
    if (!b->n) return;
    if (b->n + ws + 1 > FMT_LIMBS) { b->n = 0; return; } /* not reached for a double and a precision up to FMT_PREC_MAX */
    if (bs) {
        for (i = 0; i < b->n; i++) { unsigned v = ((unsigned)b->w[i] << bs) | c; b->w[i] = (fmt_limb)v; c = v >> 16; }
        if (c) b->w[b->n++] = (fmt_limb)c;
    }
    if (ws) {
        memmove(b->w + ws, b->w, (size_t)b->n * sizeof *b->w);
        memset(b->w, 0, (size_t)ws * sizeof *b->w);
        b->n += ws;
    }
}
static int big_shr(fmt_big *b, int s) /* 1 when a one bit was shifted out */
{
    int ws = s / 16, bs = s % 16, i, lost = 0;
    if (ws >= b->n) { lost = b->n != 0; b->n = 0; return lost; }
    for (i = 0; i < ws; i++) lost |= b->w[i] != 0;
    if (bs) lost |= (b->w[ws] & ((1u << bs) - 1)) != 0;
    for (i = 0; i + ws < b->n; i++) {
        unsigned v = (unsigned)b->w[i + ws] >> bs;
        if (i + ws + 1 < b->n) v |= ((unsigned)b->w[i + ws + 1] << (16 - bs)) & 0xffffu;
        b->w[i] = (fmt_limb)v;
    }
    b->n -= ws;
    big_trim(b);
    return lost;
}
static void big_inc(fmt_big *b)
{
    int i = 0;
    while (i < b->n && b->w[i] == 0xffff) b->w[i++] = 0;
    if (i < b->n) b->w[i]++;
    else if (b->n < FMT_LIMBS) { b->w[b->n++] = 1; }
}

/* *b = round-half-even(m * 2^e2 * 10^k), the 53-bit m in four limbs. The value is built as twice itself, floor(2 x 10^k): its
 * low bit is the half, and `exact` says that nothing below it was lost, which tells a tie from a value above the half. */
static void scale_round(fmt_big *b, const fmt_limb *m, int e2, int k)
{
    static const unsigned pow5[6] = {1, 5, 25, 125, 625, 3125};
    int i, exact = 1, sh, j, half;
    memset(b, 0, sizeof *b);
    for (i = 0; i < 4; i++) b->w[i] = m[i];
    b->n = 4;
    big_trim(b);
    if (!b->n) return;
    for (j = k; j > 0; j -= 6) big_mul(b, j >= 6 ? 15625u : pow5[j]);
    sh = e2 + k + 1;
    if (sh >= 0) big_shl(b, sh); else exact = !big_shr(b, -sh);
    for (j = -k; j > 0; j -= 6)
        if (big_div(b, j >= 6 ? 15625u : pow5[j])) exact = 0;
    half = b->n && (b->w[0] & 1);
    big_shr(b, 1);
    if (half && (!exact || (b->n && (b->w[0] & 1)))) big_inc(b);
}

/* the decimal digits of *b (destroyed) into out, "0" for zero; returns their count. out holds FMT_DIGITS characters. */
static int big_dec(fmt_big *b, char *out)
{
    int len = 0, i;
    while (b->n && len + 4 <= FMT_DIGITS) {
        unsigned r = big_div(b, 10000);
        for (i = 0; i < 4; i++) { out[len++] = (char)('0' + r % 10); r /= 10; }
    }
    while (len > 1 && out[len - 1] == '0') len--;
    if (!len) out[len++] = '0';
    for (i = 0; i < len / 2; i++) { char c = out[i]; out[i] = out[len - 1 - i]; out[len - 1 - i] = c; }
    return len;
}

/* The digits of |x| in t, rounded for `mode`: 'f' the integer round(|x| 10^p), p decimals; 'e' the p+1 significant digits, with
 * the decimal exponent in *d10. Returns the digit count. x is finite; `w` holds its two 32-bit words, low first. */
static int dbl_digits(const unsigned w[2], int mode, int p, char *t, int *d10)
{
    fmt_big b;
    fmt_limb m[4];
    unsigned hi = w[1] & 0xfffffu, ex = (w[1] >> 20) & 0x7ffu;
    int e2, len, est, tries, bits = 0;
    if (ex) hi |= 0x100000u;
    m[0] = (fmt_limb)w[0]; m[1] = (fmt_limb)(w[0] >> 16); m[2] = (fmt_limb)hi; m[3] = (fmt_limb)(hi >> 16);
    e2 = (ex ? (int)ex : 1) - 1075;
    if (mode == 'f') { scale_round(&b, m, e2, p); return big_dec(&b, t); }
    if (!(w[0] | hi)) { memset(t, '0', (size_t)p + 1); *d10 = 0; return p + 1; }
    for (len = 3; len >= 0 && !m[len]; len--) ;
    for (est = m[len]; est; est >>= 1) bits++;
    bits += 16 * len;
    est = ((bits - 1 + e2) * 78913) >> 18; /* floor(log10 2^top): the decimal exponent, at most one too low */
    for (tries = 0; tries < 4; tries++) {
        scale_round(&b, m, e2, p - est);
        len = big_dec(&b, t);
        if (len == p + 1) break;
        est += len > p + 1 ? 1 : -1;
    }
    *d10 = est;
    return len;
}

struct fmt_out { char *b; size_t n, len; };
static void fo_put(struct fmt_out *o, char c) { if (o->len + 1 < o->n) o->b[o->len] = c; o->len++; }
static void fo_fill(struct fmt_out *o, char c, int n) { while (n-- > 0) fo_put(o, c); }
static void fo_str(struct fmt_out *o, const char *s, int n) { while (n-- > 0) fo_put(o, *s++); }
/* the sign, then the body, in a field of `width`: padded with spaces on the left, or on the right (`left`), or with zeros after the sign */
static void fo_field(struct fmt_out *o, const char *sign, const char *body, int blen, int width, int left, int zero)
{
    int sl = (int)strlen(sign), pad = width > sl + blen ? width - sl - blen : 0;
    if (!left && !zero) fo_fill(o, ' ', pad);
    fo_str(o, sign, sl);
    if (!left && zero) fo_fill(o, '0', pad);
    fo_str(o, body, blen);
    if (left) fo_fill(o, ' ', pad);
}

/* the body of %f / %e / %g of |x| into t (no sign); returns its length */
static int fmt_double(char *t, const unsigned w[2], int conv, int prec)
{
    int len, d10 = 0, p = prec < 0 ? 6 : prec > FMT_PREC_MAX ? FMT_PREC_MAX : prec, nd, x;
    unsigned a;
    if (conv == 'g') {
        if (!p) p = 1;
        len = dbl_digits(w, 'e', p - 1, t, &d10);
        if (d10 < -4 || d10 >= p) { /* the exponent style, the mantissa's trailing zeros dropped */
            for (nd = p; nd > 1 && t[nd - 1] == '0'; nd--) ;
            conv = 'e'; p = nd - 1; len = nd;
        } else { /* fixed: the digits of `p` significant places, the fraction's trailing zeros dropped */
            if (d10 >= 0) {
                for (nd = p; nd > d10 + 1 && t[nd - 1] == '0'; nd--) ;
                if (nd > d10 + 1) { memmove(t + d10 + 2, t + d10 + 1, (size_t)(nd - d10 - 1)); t[d10 + 1] = '.'; return nd + 1; }
                return d10 + 1;
            }
            for (nd = p; nd > 1 && t[nd - 1] == '0'; nd--) ;
            memmove(t + 1 - d10, t, (size_t)nd);
            t[0] = '0'; t[1] = '.';
            memset(t + 2, '0', (size_t)(-d10 - 1));
            return 1 - d10 + nd;
        }
    } else len = dbl_digits(w, conv, p, t, &d10);
    if (conv == 'f') {
        if (len <= p) { memmove(t + p + 1 - len, t, (size_t)len); memset(t, '0', (size_t)(p + 1 - len)); len = p + 1; }
        if (p) { memmove(t + len - p + 1, t + len - p, (size_t)p); t[len - p] = '.'; len++; }
        return len;
    }
    if (p) { memmove(t + 2, t + 1, (size_t)p); t[1] = '.'; len = p + 2; } else len = 1;
    t[len++] = 'e';
    t[len++] = d10 < 0 ? '-' : '+';
    x = d10 < 0 ? -d10 : d10;
    a = (unsigned)x;
    if (a >= 100) t[len++] = (char)('0' + a / 100);
    t[len++] = (char)('0' + a / 10 % 10);
    t[len++] = (char)('0' + a % 10);
    return len;
}

static void extrt_vformat(char *buf, size_t n, const char *fmt, va_list ap)
{
    struct fmt_out o;
    o.b = buf; o.n = n; o.len = 0;
    for (; *fmt; fmt++) {
        int left = 0, zero = 0, width = 0, prec = -1, lng = 0, blen;
        char tmp[FMT_DIGITS + 8], sign[2];
        const char *spec = fmt, *body = tmp;
        if (*fmt != '%') { fo_put(&o, *fmt); continue; }
        for (fmt++; *fmt == '-' || *fmt == '0'; fmt++) { if (*fmt == '-') left = 1; else zero = 1; }
        if (*fmt == '*') { width = va_arg(ap, int); fmt++; if (width < 0) { left = 1; width = -width; } }
        else for (; *fmt >= '0' && *fmt <= '9'; fmt++) width = width > 9999 ? width : width * 10 + (*fmt - '0');
        if (*fmt == '.') {
            fmt++; prec = 0;
            if (*fmt == '*') { prec = va_arg(ap, int); fmt++; }
            else for (; *fmt >= '0' && *fmt <= '9'; fmt++) prec = prec > 9999 ? prec : prec * 10 + (*fmt - '0');
        }
        if (width > NPRINT) width = NPRINT;
        if (*fmt == 'l' || *fmt == 'z') { lng = 1; fmt++; }
        sign[0] = sign[1] = 0;
        switch (*fmt) {
        case 'd': case 'i': case 'u': case 'x': case 'X': {
            unsigned long v;
            int base = *fmt == 'x' || *fmt == 'X' ? 16 : 10, neg = 0;
            const char *digits = *fmt == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
            if (*fmt == 'd' || *fmt == 'i') {
                long s = lng ? va_arg(ap, long) : (long)va_arg(ap, int);
                neg = s < 0;
                v = neg ? 0ul - (unsigned long)s : (unsigned long)s;
            } else v = lng ? va_arg(ap, unsigned long) : (unsigned long)va_arg(ap, unsigned);
            blen = 0;
            do { tmp[sizeof tmp - 1 - blen++] = digits[v % (unsigned long)base]; v /= (unsigned long)base; } while (v);
            body = tmp + sizeof tmp - blen;
            if (neg) sign[0] = '-';
            fo_field(&o, sign, body, blen, width, left, zero);
            break;
        }
        case 'c': tmp[0] = (char)va_arg(ap, int); fo_field(&o, "", tmp, 1, width, left, 0); break;
        case 's': {
            const char *s = va_arg(ap, const char *);
            if (!s) s = "(null)";
            for (blen = 0; s[blen] && (prec < 0 || blen < prec); blen++) ;
            fo_field(&o, "", s, blen, width, left, 0);
            break;
        }
        case '%': fo_put(&o, '%'); break;
        case 'f': case 'e': case 'g': {
            double x = va_arg(ap, double);
            unsigned wd[2], one = 1;
            memcpy(wd, &x, sizeof wd);
            if (!*(unsigned char *)&one) { unsigned s = wd[0]; wd[0] = wd[1]; wd[1] = s; } /* big-endian words: low first */
            if (wd[1] >> 31) sign[0] = '-';
            if (((wd[1] >> 20) & 0x7ff) == 0x7ff) {
                body = (wd[1] & 0xfffff) | wd[0] ? "nan" : "inf";
                fo_field(&o, sign, body, 3, width, left, 0);
            } else {
                wd[1] &= 0x7fffffffu;
                blen = fmt_double(tmp, wd, *fmt, prec);
                fo_field(&o, sign, tmp, blen, width, left, zero);
            }
            break;
        }
        default: /* not a conversion of ours (or the end of the format): copied as written */
            if (!*fmt) { fmt--; }
            fo_str(&o, spec, (int)(fmt - spec) + 1);
            break;
        }
    }
    if (n) buf[o.len < n ? o.len : n - 1] = 0;
}
#endif

static void say(int level, const char *fmt, ...) __attribute__((format(printf, 2, 3)));
/* the line `prefix` then the formatted message: Pd's print hook gets a pd_error line as `error: <message>`
 * (src/s_print.c doerror) */
static void vsay_as(int level, const char *prefix, const char *fmt, va_list ap)
{
    char buf[NPRINT];
    size_t k = 0;
    while (prefix[k] && k + 1 < sizeof buf) { buf[k] = prefix[k]; k++; }
#ifdef EXTRT_NO_STDIO
    extrt_vformat(buf + k, sizeof buf - k, fmt, ap);
#else
    vsnprintf(buf + k, sizeof buf - k, fmt, ap);
#endif
    /* a post while a class's setup runs goes to the process-wide hook only: Pd runs a library's setups before a patch
     * is loaded, so no patch's trace holds one (and libpd, set up with its print hook still dropping posts, prints
     * none). A post inside a pdlang_ext_call_f goes to that call's hook (the module's, which knows its ctx); any other
     * post (the rest of pdlang_init's: a class it cannot create, a let shape, a pool too small, a constructor's own) to
     * the print hook of the state's ctx, else the process-wide one, if set */
    if (S.frame && S.frame->mode == M_SETUP) { if (H.print) H.print(H.pud, level, buf); }
    else if (S.cprint) S.cprint(S.callud, level, buf);
    else {
        int i;
        for (i = 0; i < nprint && (!S.key || P[i].key != S.key); i++) {}
        if (i < nprint) { if (P[i].print) P[i].print(P[i].ud, level, buf); }
        else if (H.print) H.print(H.pud, level, buf);
    }
}
static void vsay(int level, const char *fmt, va_list ap) { vsay_as(level, "", fmt, ap); }
static void say(int level, const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(level, fmt, ap); va_end(ap); }

void post(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(2, fmt, ap); va_end(ap); }
void pd_post(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(2, fmt, ap); va_end(ap); }
void pd_error(const void *x, const char *fmt, ...)
{
    va_list ap; (void)x; va_start(ap, fmt); vsay_as(1, "error: ", fmt, ap); va_end(ap);
}
/* Pd's bug() is pd_error(0, "consistency check failed: %s", ...) */
void bug(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay_as(1, "error: consistency check failed: ", fmt, ap); va_end(ap); }
void logpost(const void *x, int level, const char *fmt, ...) { va_list ap; (void)x; va_start(ap, fmt); vsay(level, fmt, ap); va_end(ap); }

/* ---- frames: the call site of every entry point, so a refused allocation can abandon the call -------------------- */
static void heap_release(void *p, size_t n);
static void rec_flush(struct atomic *r)
{
    int i;
    for (i = 0; i < r->nfreed; i++) heap_release(r->freed[i].p, (size_t)r->freed[i].units * UNIT);
    r->nfreed = 0;
}
/* the record of the running method call, 0 outside one or once it is lost */
static struct atomic *frame_rec(void) { return S.frame && S.frame->rec && !S.frame->rec->lost ? S.frame->rec : 0; }
/* the call is no longer undone: its deferred frees are made now, as a call that is never undone makes them */
static void rec_lose(struct atomic *r, int why)
{
    if (r->lost) return;
    r->lost = why;
    rec_flush(r);
}
static void rec_take(unsigned char *p, unsigned units)
{
    struct atomic *r = frame_rec();
    if (!r) return;
    if (r->ntaken == ATOMIC_BLOCKS) { rec_lose(r, LOST_RECORD); return; }
    r->taken[r->ntaken].p = p; r->taken[r->ntaken++].units = units;
}
/* 1 when the free of `units` at `p` is deferred to the call's return */
static int rec_free(unsigned char *p, unsigned units)
{
    struct atomic *r = frame_rec();
    if (!r) return 0;
    if (r->nfreed == ATOMIC_BLOCKS) { rec_lose(r, LOST_RECORD); return 0; }
    r->freed[r->nfreed].p = p; r->freed[r->nfreed++].units = units;
    return 1;
}
/* the runtime is about to rewrite the header word `at` */
static void rec_word(size_t *at)
{
    struct atomic *r = frame_rec();
    if (!r) return;
    if (r->nwords == ATOMIC_BLOCKS) { rec_lose(r, LOST_RECORD); return; }
    r->words[r->nwords].at = at; r->words[r->nwords++].was = *at;
}
/* undo a dropped call: the header words and the struct as they were, the pieces it took freed, its frees not made */
static void rec_undo(struct atomic *r, t_pd *obj)
{
    int i;
    for (i = r->nwords; i-- > 0;) *r->words[i].at = r->words[i].was;
    for (i = r->ntaken; i-- > 0;) heap_release(r->taken[i].p, (size_t)r->taken[i].units * UNIT);
    r->nfreed = 0;
    memcpy(obj, r->copy, r->size);
}

/* A call of instance `inst` was left and not undone: its struct or blocks may hold a change half made (a pointer not
 * yet set), which a later call or perform would read, so the instance is inert from now on (no call or perform of its
 * code runs, its outputs are zero), counted in pdlang_extrt_failed(). */
static void lose_inst(int inst)
{
    if (inst < 0 || inst >= S.ninst || S.insts[inst].inert) return;
    S.insts[inst].inert = 1;
    S.failed++;
}

static int run_frame(int mode, int inst, void (*fn)(void *), void *arg)
{
    struct frame f;
    f.mode = mode; f.inst = inst; f.prev = S.frame; f.rec = 0;
    S.frame = &f;
    if (setjmp(f.jb) == 0) { fn(arg); S.frame = f.prev; return 1; }
    S.frame = f.prev;
    return 0;
}
/* A method call of instance `inst`, made atomic (struct atomic): it runs to its end, or is dropped and undone. */
static int run_method(int inst, void (*fn)(void *), void *arg)
{
    struct frame f, *o;
    struct atomic r;
    t_pd *obj = inst >= 0 && inst < S.ninst ? S.insts[inst].obj : 0;
    if (!obj) return run_frame(M_METHOD, inst, fn, arg);
    f.mode = M_METHOD; f.inst = inst; f.prev = S.frame; f.rec = &r;
    r.lost = LOST_NONE; r.ntaken = r.nfreed = r.nwords = 0;
    r.size = S.insts[inst].cls->size;
    if (r.size > ATOMIC_COPY) r.lost = LOST_SIZE; else memcpy(r.copy, obj, r.size);
    /* an outer call of the same instance would put back a struct this call changes */
    for (o = S.frame; o; o = o->prev)
        if (o->rec && o->inst == inst) rec_lose(o->rec, LOST_NESTED);
    S.frame = &f;
    if (setjmp(f.jb) == 0) { fn(arg); S.frame = f.prev; rec_flush(&r); return 1; }
    S.frame = f.prev;
    if (!r.lost) rec_undo(&r, obj);
    else lose_inst(inst);
    return 0;
}
static inst_t *frame_inst(void) { return S.frame && S.frame->inst >= 0 ? &S.insts[S.frame->inst] : 0; }
/* 1 when the current frame's call, if it is left now, cannot be undone: a method call whose record is lost, or the
 * perform routine, which has no record (its struct may be half way through a change its next call reads) */
static int frame_lost(void)
{
    return S.frame && S.frame->inst >= 0 &&
        (S.frame->mode == M_PERFORM || (S.frame->mode == M_METHOD && S.frame->rec && S.frame->rec->lost));
}
static const char *const INERT_NOTE = "; the instance is inert from now on";

/* A refused allocation: post once per instance, then leave the external's call. A method call is undone (run_method):
 * the instance keeps the struct and the blocks it had before the call. A call that cannot be undone (frame_lost) leaves
 * the instance inert (lose_inst), and its post, made even after an earlier one of the instance, says so and why. */
static void *pool_fail(const char *pool, size_t n, const char *what)
{
    static const char *const lost[] = {"", " (not undone: the call passed the runtime's record of 8 blocks)",
        " (not undone: the object passes 256 bytes)", " (not undone: the call needed the blocks it freed)",
        " (not undone: a call of the same object ran inside it)"};
    inst_t *in = frame_inst();
    int gone = frame_lost();
    S.heap_fail++;
    if (!S.frame) return 0;
    if (in && (!in->posted_full || gone)) {
        in->posted_full = 1;
        say(2, "pdlang: %s %s full (%lu bytes requested), %s%s%s", in->cls ? in->cls->name->s_name : "?", pool,
            (unsigned long)n, what, S.frame->rec ? lost[S.frame->rec->lost] : "", gone ? INERT_NOTE : "");
    }
    longjmp(S.frame->jb, 1);
    return 0;
}
/* a refused heap allocation: counted for pdlang_extrt_heap_stats, with the method call it drops */
static void *alloc_fail(size_t n, const char *what)
{
    S.heap_refused++;
    if (S.frame && S.frame->mode == M_METHOD) S.heap_dropped++;
    return pool_fail("heap", n, what);
}

/* ---- the heap ---------------------------------------------------------------------------------------------- */
struct chunk { unsigned units, next; }; /* next: offset + 1 of the next free chunk in address order, 0 = end */
static struct chunk *chunk_at(const struct xheap *h, unsigned off) { return (struct chunk *)(h->base + (size_t)off * UNIT); }

/* `h` an empty heap of `bytes` (rounded down to 16) at `base`; below 16 bytes, a heap that holds nothing */
static void heap_init(struct xheap *h, unsigned char *base, size_t bytes)
{
    h->base = base;
    h->limit = bytes & ~(size_t)(UNIT - 1);
    h->used = 0;
    h->free_head = 0;
    if (h->limit >= UNIT) {
        chunk_at(h, 0)->units = (unsigned)(h->limit / UNIT);
        chunk_at(h, 0)->next = 0;
        h->free_head = 1;
    }
}
/* the heap S.h: `bytes` at `base`, used from its first address 16 divides (see heap_init), and the measurements reset */
static void heap_reset(unsigned char *base, size_t bytes)
{
    size_t skip = base ? (UNIT - ((size_t)base & (UNIT - 1))) & (UNIT - 1) : 0;
    if (!base || bytes < skip) bytes = skip = 0;
    heap_init(&S.h, base ? base + skip : 0, bytes - skip);
    S.heap_hi = S.heap_peak_used = 0;
    S.heap_calls = S.heap_fail = 0;
    S.heap_refused = S.heap_dropped = 0;
}
static int heap_has(const struct xheap *h, const void *p)
{
    return h->limit && (const unsigned char *)p >= h->base && (const unsigned char *)p < h->base + h->limit;
}
/* The heap that holds `p`, the state's one heap; 0 when it does not. */
static struct xheap *heap_of(const void *p) { return heap_has(&S.h, p) ? &S.h : 0; }

static int in_keep(const void *p) { return (const unsigned char *)p >= K.pool && (const unsigned char *)p < K.pool + EXTRT_KEEP_BYTES; }
/* an allocation of a class's setup, from the setup pool */
static void *keep_alloc(size_t n)
{
    unsigned seq = K.seq++;
    size_t bytes = (n + UNIT - 1) / UNIT * UNIT;
    int i;
    for (i = 0; i < K.nrec; i++)
        if (K.rec[i].setup == K.setup && K.rec[i].seq == seq && K.rec[i].n == n) {
            memset(K.pool + K.rec[i].off, 0, bytes);
            return K.pool + K.rec[i].off;
        }
    if (K.nrec == MAX_KEEP || bytes > EXTRT_KEEP_BYTES - K.top) {
        say(1, "pdlang: a class setup allocates %lu bytes, which the setup pool (%lu bytes, %d blocks) does not hold",
            (unsigned long)n, (unsigned long)EXTRT_KEEP_BYTES, MAX_KEEP);
        S.heap_fail++;
        if (S.frame) longjmp(S.frame->jb, 1);
        return 0;
    }
    K.rec[K.nrec].setup = K.setup; K.rec[K.nrec].seq = seq; K.rec[K.nrec].off = K.top; K.rec[K.nrec].n = n;
    K.nrec++;
    K.top += bytes;
    memset(K.pool + K.rec[K.nrec - 1].off, 0, bytes);
    return K.pool + K.rec[K.nrec - 1].off;
}

static void *heap_alloc(size_t n, int may_fail)
{
    unsigned want, prev = 0, cur;
    size_t bytes;
    inst_t *in = frame_inst();
    struct xheap *h = &S.h;
    if (n < 1) n = 1;
    if (S.frame && S.frame->mode == M_SETUP) return keep_alloc(n);
    S.heap_calls++;
    if (n > h->limit) return may_fail ? 0 : alloc_fail(n, S.frame && S.frame->mode == M_METHOD ? "message dropped" : "call abandoned");
    want = (unsigned)((n + UNIT - 1) / UNIT);
again:
    for (prev = 0, cur = h->free_head; cur; prev = cur, cur = chunk_at(h, cur - 1)->next) {
        struct chunk *c = chunk_at(h, cur - 1);
        if (c->units < want) continue;
        {
            unsigned off = cur - 1, rest = c->units - want, nxt = c->next, repl;
            if (rest) {
                chunk_at(h, off + want)->units = rest; chunk_at(h, off + want)->next = nxt;
                repl = off + want + 1;
            } else repl = nxt;
            if (prev) chunk_at(h, prev - 1)->next = repl; else h->free_head = repl;
            bytes = (size_t)want * UNIT;
            memset(h->base + (size_t)off * UNIT, 0, bytes);
            h->used += bytes;
            if (h->used > S.heap_peak_used) S.heap_peak_used = h->used;
            if ((size_t)off * UNIT + bytes > S.heap_hi) S.heap_hi = (size_t)off * UNIT + bytes;
            if (in && S.frame && S.frame->mode == M_PERFORM) in->n_alloc_perform++;
            rec_take(h->base + (size_t)off * UNIT, want);
            return h->base + (size_t)off * UNIT;
        }
    }
    {   /* a method call's deferred frees may hold the room: make them, the call no longer undone, and look again */
        struct atomic *r = frame_rec();
        if (r && r->nfreed) { rec_lose(r, LOST_REUSE); goto again; }
    }
    if (may_fail) return 0;
    return alloc_fail(n, S.frame && S.frame->mode == M_METHOD ? "message dropped" :
        S.frame && S.frame->mode == M_PERFORM ? "tick skipped" : "call abandoned");
}

/* return `n` bytes at `p` to the heap that holds them, now */
static void heap_release(void *p, size_t n)
{
    unsigned off, units, prev = 0, cur;
    struct xheap *h;
    if (!p || in_keep(p) || !(h = heap_of(p))) return;
    if (n < 1) n = 1;
    units = (unsigned)((n + UNIT - 1) / UNIT);
    off = (unsigned)(((unsigned char *)p - h->base) / UNIT);
    h->used -= (size_t)units * UNIT;
    for (cur = h->free_head; cur && cur - 1 < off; prev = cur, cur = chunk_at(h, cur - 1)->next)
        ;
    chunk_at(h, off)->units = units; chunk_at(h, off)->next = cur;
    if (prev) chunk_at(h, prev - 1)->next = off + 1; else h->free_head = off + 1;
    if (cur && off + units == cur - 1) { /* merge with the following chunk */
        chunk_at(h, off)->units += chunk_at(h, cur - 1)->units; chunk_at(h, off)->next = chunk_at(h, cur - 1)->next;
    }
    if (prev && prev - 1 + chunk_at(h, prev - 1)->units == off) { /* merge with the preceding chunk */
        chunk_at(h, prev - 1)->units += chunk_at(h, off)->units; chunk_at(h, prev - 1)->next = chunk_at(h, off)->next;
    }
}
/* a free: inside a method call, deferred to its return (struct atomic) */
static void heap_free(void *p, size_t n)
{
    if (!p || in_keep(p) || !heap_of(p)) return;
    if (n < 1) n = 1;
    if (!rec_free((unsigned char *)p, (unsigned)((n + UNIT - 1) / UNIT))) heap_release(p, n);
}

void *getbytes(size_t n) { return heap_alloc(n, 0); }
void *getzbytes(size_t n) { return heap_alloc(n, 0); }
void freebytes(void *p, size_t n) { heap_free(p, n); }
/* Resize the block `p` of `oldn` bytes to `newn` in place: a size in the same 16-byte units keeps the block, a smaller one
 * gives its tail back (a free, so inside a method call deferred to its return), a larger one grows into the free chunk
 * right after it when that is big enough (the new bytes are zero, as every allocation is). A class that adds one element
 * at a time (choice's templates) then holds as many as the heap does, not the half that holding the old block and the
 * new one together would leave, and a smaller size never needs a second block. */
static int heap_try_resize(void *p, size_t oldn, size_t newn)
{
    unsigned off, ou, nu, prev = 0, cur, need, rest, nxt, repl;
    struct chunk *c;
    struct xheap *h;
    if (!p || in_keep(p) || oldn < 1 || !(h = heap_of(p))) return 0;
    off =(unsigned)(((unsigned char *)p - h->base) / UNIT);
    ou = (unsigned)((oldn + UNIT - 1) / UNIT);
    nu = newn < 1 ? 1 : (unsigned)((newn + UNIT - 1) / UNIT);
    if (nu == ou) return 1;
    if (nu < ou) { heap_free(h->base + (size_t)(off + nu) * UNIT, (size_t)(ou - nu) * UNIT); return 1; }
    for (cur = h->free_head; cur && cur - 1 < off + ou; prev = cur, cur = chunk_at(h, cur - 1)->next)
        ;
    if (!cur || cur - 1 != off + ou) return 0;
    c = chunk_at(h, cur - 1);
    need = nu - ou;
    if (c->units < need) return 0;
    rest = c->units - need; nxt = c->next;
    if (rest) {
        chunk_at(h, off + nu)->units = rest; chunk_at(h, off + nu)->next = nxt;
        repl = off + nu + 1;
    } else repl = nxt;
    if (prev) chunk_at(h, prev - 1)->next = repl; else h->free_head = repl;
    memset(h->base + (size_t)(off + ou) * UNIT, 0, (size_t)need * UNIT);
    h->used += (size_t)need * UNIT;
    if (h->used > S.heap_peak_used) S.heap_peak_used = h->used;
    if ((size_t)(off + nu) * UNIT > S.heap_hi) S.heap_hi = (size_t)(off + nu) * UNIT;
    rec_take(h->base + (size_t)(off + ou) * UNIT, need);
    return 1;
}
void *resizebytes(void *x, size_t oldn, size_t newn)
{
    void *y;
    if (heap_try_resize(x, oldn, newn)) return x;
    y = heap_alloc(newn, 0);
    if (x) { memcpy(y, x, oldn < newn ? oldn : newn); heap_free(x, oldn); }
    return y;
}

/* ---- libc's allocator, for an external's own C ---------------------------------------------------------------------
 * externals/build.sh and the descriptor generator compile a class's source with `-Dmalloc=pdlang_ext_malloc` (and free,
 * realloc, calloc: build.sh's `allocflags`, ext_descgen.py's ALLOC_FLAGS), so its blocks come from this heap as getbytes' do: the compiled module
 * allocates nothing, and the generator's heap measurement counts them. A block carries its size and a mark in a header of
 * one heap unit, which free and realloc read: a pointer without the mark (a block getbytes made, which Pd's libc build
 * lets an external free or realloc) abandons the call with a post rather than corrupt the heap, unless its class is
 * built with the header-writing getbytes below. A request the heap
 * cannot hold abandons the call, as getbytes does. */
#define ALLOC_MARK ((size_t)0x70646c61u)
static unsigned char *alloc_block(void *p, const char *fn)
{
    unsigned char *b = (unsigned char *)p - UNIT;
    inst_t *in = frame_inst();
    if (heap_of(b) ||
        ((unsigned char *)p >= K.pool + UNIT && (unsigned char *)p < K.pool + EXTRT_KEEP_BYTES))
        if (((size_t *)b)[1] == ALLOC_MARK) return b;
    say(1, "pdlang: %s: %s of a block malloc did not make, call abandoned%s", in && in->cls ? in->cls->name->s_name : "?", fn,
        frame_lost() ? INERT_NOTE : "");
    S.heap_fail++;
    if (S.frame) longjmp(S.frame->jb, 1);
    return 0;
}
void *pdlang_ext_malloc(size_t n)
{
    unsigned char *b;
    if (n > (size_t)-1 - UNIT) return alloc_fail(n, "call abandoned");
    b = (unsigned char *)heap_alloc(n + UNIT, 0);
    ((size_t *)b)[0] = n; ((size_t *)b)[1] = ALLOC_MARK;
    return b + UNIT;
}
void *pdlang_ext_calloc(size_t k, size_t n)
{
    if (n && k > (size_t)-1 / n) return alloc_fail((size_t)-1, "call abandoned");
    return pdlang_ext_malloc(k * n);   /* heap_alloc zeroes the block */
}
void pdlang_ext_free(void *p)
{
    unsigned char *b;
    if (!p || !(b = alloc_block(p, "free"))) return;
    rec_word(&((size_t *)b)[1]);
    ((size_t *)b)[1] = 0;   /* a second free of the block is refused */
    heap_free(b, ((size_t *)b)[0] + UNIT);
}
void *pdlang_ext_realloc(void *p, size_t n)
{
    unsigned char *b, *y;
    if (!p) return pdlang_ext_malloc(n);
    if (!(b = alloc_block(p, "realloc"))) return 0;
    if (n > (size_t)-1 - UNIT) return alloc_fail(n, "call abandoned");
    y = (unsigned char *)resizebytes(b, ((size_t *)b)[0] + UNIT, n + UNIT);
    if (y == b) rec_word(&((size_t *)b)[0]);
    ((size_t *)y)[0] = n;
    return y + UNIT;
}
/* Pd's getbytes family with malloc's header, for a class whose C reallocs or frees a getbytes block (ELSE's `limit`
 * reallocs the block its constructor took with getbytes): a library's manifest names it (`getbytes-header`), and
 * externals/build.sh, the descriptor generator and the suite's native rows compile it with `-Dgetbytes=` these. Every
 * other class keeps the headerless getbytes, so only that class's heap holds a header unit per live block. The size
 * freebytes and resizebytes are given is not read: the header holds the block's. */
void *pdlang_ext_hdr_getbytes(size_t n) { return pdlang_ext_malloc(n); }
void *pdlang_ext_hdr_getzbytes(size_t n) { return pdlang_ext_malloc(n); }
void pdlang_ext_hdr_freebytes(void *p, size_t n) { (void)n; pdlang_ext_free(p); }
void *pdlang_ext_hdr_resizebytes(void *p, size_t oldn, size_t newn) { (void)oldn; return pdlang_ext_realloc(p, newn); }

/* ---- the wall clock, for an external's own C ----------------------------------------------------------------------
 * A class's `time` is this one (`-Dtime=pdlang_ext_time`, with the allocator's flags): it reads 0, so a class that seeds
 * a random generator from the clock when it is given no seed (ELSE's `get_seed`) draws the same numbers on every run,
 * where Pd's differ from run to run. The compiled module reads no clock. */
time_t pdlang_ext_time(time_t *t) { if (t) *t = 0; return 0; }

/* ---- symbols ----------------------------------------------------------------------------------------------- */
t_symbol *gensym(const char *s)
{
    int i;
    size_t n;
    for (i = 0; i < (int)(sizeof builtin / sizeof *builtin); i++)
        if (!strcmp(builtin[i]->s_name, s)) return builtin[i];
    for (i = 0; i < S.nsyms; i++)
        if (!strcmp(S.syms[i].s_name, s)) return &S.syms[i];
    n = strlen(s) + 1;
    if ((unsigned)S.nsyms >= S.n.syms || (size_t)S.nchars + n > S.n.sym_chars) {
        say(1, "pdlang: symbol table full, '%s' not interned", s);
        return &s_;
    }
    memcpy(state_symchars() + S.nchars, s, n);
    S.syms[S.nsyms].s_name = state_symchars() + S.nchars;
    S.nchars += (int)n;
    return &S.syms[S.nsyms++];
}

/* ---- tables ------------------------------------------------------------------------------------------------ */
/* The tables a patch's externals reach by name (`pd_findbyclass(name, garray_class)`, then `garray_getfloatwords`):
 * one `t_garray` per table the module registers at init (pdlang_ext_table), bound to its name's symbol in the ctx's
 * symbol table, so the binding is the ctx's own. Its words are the module's f32 cells where a `t_word` is a float
 * (wasm32, thumbv7em), else a `t_word` copy of them made at registration. A table the patch writes at run time
 * (pdlang_ext_table_live) keeps its cells in `g_live` where there is a copy, and garray_getfloatwords refreshes the
 * copy from them: a class sees the cells as they stand at its lookup, and what it stores in the words is lost. Both the
 * record and the copy come from the object pool, which the compiler sizes for them (`ExtClass::table_obj_bytes`,
 * crates/pdlang-control/src/control/ext.rs).
 * No table is resized and there is no GUI, so `garray_usedindsp` and `garray_redraw` do nothing. */
struct _garray { t_pd g_pd; t_word *g_vec; int g_n; const float *g_live; };
static t_class garray_class_rec = {&s_, 0, 0, sizeof(struct _garray), CLASS_NOINLET, {0}, 0, 0, 0, {0}, 0};
t_class *garray_class = &garray_class_rec;

#ifdef EXTRT_DESCRIBE
/* the introspection build's count of each instance's table lookups (pd_findbyclass of garray_class) in its own calls,
 * which pdlang_ext_describe reports: the descriptor generator checks which calls of a class reach a table */
static int table_finds[MAX_INST];
#endif
t_pd *pd_findbyclass(t_symbol *s, const t_class *c)
{
#ifdef EXTRT_DESCRIBE
    if (c == garray_class && S.frame && S.frame->inst >= 0 && S.frame->inst < MAX_INST) table_finds[S.frame->inst]++;
#endif
    return s && s->s_thing && *s->s_thing == c ? s->s_thing : 0;
}
int garray_getfloatwords(t_garray *x, int *size, t_word **vec)
{
    int k;
    if (x->g_live) for (k = 0; k < x->g_n; k++) x->g_vec[k].w_float = x->g_live[k];
    *size = x->g_n;
    *vec = x->g_vec;
    return 1;
}
int garray_npoints(t_garray *x) { return x->g_n; }
void garray_usedindsp(t_garray *x) { (void)x; }
void garray_redraw(t_garray *x) { (void)x; }

static int is_builtin(const t_symbol *s)
{
    int i;
    for (i = 0; i < (int)(sizeof builtin / sizeof *builtin); i++)
        if (builtin[i] == s) return 1;
    return 0;
}
/* the table `name` of `n` points, its f32 cells at `cells` (`live`: the patch writes them at run time), registered in
 * the current state: 1, or 0 (one post) when the object pool cannot hold its record and words or its name cannot be
 * interned */
static int add_table(const char *name, const float *cells, int n, int live)
{
    int k;
    size_t rec = (sizeof(struct _garray) + UNIT - 1) & ~(size_t)(UNIT - 1), words = 0;
    struct _garray *g;
    t_symbol *s;
    if (n < 0) n = 0;
    if (sizeof(t_word) != sizeof(float)) words = ((size_t)n * sizeof(t_word) + UNIT - 1) & ~(size_t)(UNIT - 1);
    s = gensym(name);
    if (s == &s_ || is_builtin(s)) { say(1, "pdlang: the table '%s' cannot be registered", name); return 0; }
    if (S.obj_top + rec + words > S.n.obj_bytes) {
        say(1, "pdlang: object pool full, the table '%s' (%d points) not registered", name, n);
        return 0;
    }
    g = (struct _garray *)(S.objpool + S.obj_top);
    S.obj_top += rec;
    g->g_pd = garray_class;
    g->g_n = n;
    g->g_live = live && words ? cells : 0;
    if (words) {
        g->g_vec = (t_word *)(S.objpool + S.obj_top);
        S.obj_top += words;
        for (k = 0; k < n; k++) g->g_vec[k].w_float = cells[k];
    } else g->g_vec = (t_word *)(void *)cells;
    s->s_thing = &g->g_pd;
    return 1;
}
/* add_table in the block's state: the entry a compiled patch calls once per table its externals name, after the
 * classes' setups and among the instances' constructors where Pd makes the table (before the first reader made after
 * it), so a constructor's lookup finds the table exactly when Pd's does; nothing here checks the order */
int pdlang_ext_table(BLOCK_ARG const char *name, const float *cells, int n)
{
    int r = 0;
    ENTER;
    if (!REFUSED) r = add_table(name, cells, n, 0);
    LEAVE;
    return r;
}
/* the same for a table the patch writes at run time: `cells` are its own cells, which a lookup of its words reads */
int pdlang_ext_table_live(BLOCK_ARG const char *name, const float *cells, int n)
{
    int r = 0;
    ENTER;
    if (!REFUSED) r = add_table(name, cells, n, 1);
    LEAVE;
    return r;
}

/* A class's `fprintf` is this one (`-Dfprintf(f,...)=pdlang_ext_eprintf(__VA_ARGS__)`, with the allocator's flags): the
 * stream is dropped and the line goes to the print hook as an error post, its last newline cut, so a class that reports
 * to `stderr` (ELSE's `buffer_bug`) needs no stdio. */
int pdlang_ext_eprintf(const char *fmt, ...)
{
    char buf[NPRINT];
    size_t k;
    va_list ap;
    va_start(ap, fmt);
#ifdef EXTRT_NO_STDIO
    extrt_vformat(buf, sizeof buf, fmt, ap);
#else
    vsnprintf(buf, sizeof buf, fmt, ap);
#endif
    va_end(ap);
    k = strlen(buf);
    if (k && buf[k - 1] == '\n') buf[--k] = 0;
    say(1, "%s", buf);
    return (int)k;
}

/* ---- atoms ------------------------------------------------------------------------------------------------- */
t_float atom_getfloat(const t_atom *a) { return a->a_type == A_FLOAT ? a->a_w.w_float : 0; }
t_int atom_getint(const t_atom *a) { return (t_int)atom_getfloat(a); }
t_symbol *atom_getsymbol(const t_atom *a) { return a->a_type == A_SYMBOL ? a->a_w.w_symbol : &s_float; }
t_float atom_getfloatarg(int which, int argc, const t_atom *argv) { return argc <= which ? 0 : atom_getfloat(argv + which); }
t_int atom_getintarg(int which, int argc, const t_atom *argv) { return (t_int)atom_getfloatarg(which, argc, argv); }
t_symbol *atom_getsymbolarg(int which, int argc, const t_atom *argv)
{ return argc <= which || argv[which].a_type != A_SYMBOL ? &s_ : argv[which].a_w.w_symbol; }

/* ---- environment ------------------------------------------------------------------------------------------- */
t_float sys_getsr(void) { return S.sr; }
int sys_getblksize(void) { return S.blk; }

/* Pd's approximate square roots, good to 8 mantissa bits (src/d_math.c:93-155, q8_rsqrt / q8_sqrt): the product of an
 * exponent entry and a mantissa entry of two tables Pd fills on first use. Here each entry is computed when it is read,
 * by the expression that fills it, rounded to float as the table stores it, so the runtime keeps no table and no
 * first-use state: the results are Pd's bit for bit (externals/test_extrt_qrsqrt.c). */
static float rsqrt_exp_entry(unsigned int i)
{
    union { float f; unsigned int l; } u;
    u.l = (i ? (i == 255 ? 254 : i) : 1) << 23;
    return 1. / sqrt(u.f);
}

static float rsqrt_mantissa_entry(unsigned int i)
{
    float f = 1 + (1. / 1024) * i;
    return 1. / sqrt(f);
}

t_float qrsqrt(t_float f0)
{
    union { float f; unsigned int l; } u;
    u.f = f0;
    if (u.f < 0) return 0;
    return (t_float)(rsqrt_exp_entry((u.l >> 23) & 0xff) * rsqrt_mantissa_entry((u.l >> 13) & 0x3ff));
}

t_float qsqrt(t_float f0)
{
    union { float f; unsigned int l; } u;
    u.f = f0;
    if (u.f < 0) return 0;
    return (t_float)(u.f * rsqrt_exp_entry((u.l >> 23) & 0xff) * rsqrt_mantissa_entry((u.l >> 13) & 0x3ff));
}
static unsigned char dummy_canvas[64];
t_glist *canvas_getcurrent(void) { return (t_glist *)dummy_canvas; }
void canvas_update_dsp(void) {}
void canvas_dirty(t_canvas *x, t_int n) { (void)x; (void)n; }
void class_sethelpsymbol(t_class *c, t_symbol *s) { (void)c; (void)s; }
void class_setsavefn(t_class *c, t_savefn f) { (void)c; (void)f; }
void class_setpropertiesfn(t_class *c, t_propertiesfn f) { (void)c; (void)f; }
void nullfn(void) {}

/* ---- classes ----------------------------------------------------------------------------------------------- */
static void floatforsignal_marker(void) {}

t_class *class_new(t_symbol *name, t_newmethod newm, t_method freem, size_t size, int flags, t_atomtype a1, ...)
{
    t_class *c;
    va_list ap;
    t_atomtype t = a1;
    int n = 0, type = flags & CLASS_TYPEMASK;
    if ((unsigned)S.nclasses >= S.n.classes) { say(1, "pdlang: class table full"); return 0; }
    c = &S.classes[S.nclasses++];
    memset(c, 0, sizeof *c);
    c->name = name; c->newm = newm; c->freem = freem; c->size = size; c->flags = flags;
    if (!type) type = CLASS_PATCHABLE;
    c->patchable = type == CLASS_PATCHABLE;
    c->firstin = c->patchable && !(flags & CLASS_NOINLET);
    va_start(ap, a1);
    /* t_atomtype is an enum that promotes to int through `...`: va_arg of the enum itself traps under GCC */
    while (t != A_NULL && n < MAXPDARG) { c->newargs[n++] = (unsigned char)t; t = (t_atomtype)va_arg(ap, int); }
    va_end(ap);
    if (t != A_NULL) pd_error(0, "class %s: sorry: only %d creation args allowed", name->s_name, MAXPDARG);
    return c;
}

/* The creators the setups add (class_addcreator): a further box name for a constructor, as Pd's adds a method of that
 * name to pd_objectmaker (src/m_class.c at f009fd8d). Each record, with a copy of the name's characters (a symbol lives
 * in the state's table), is a block of the setup pool, which outlives every start; `CR` lists them. A compiled patch
 * runs each setup again at each start, and the pool gives that setup's call the block it gave the first time, so a
 * creator is listed once. pdlang_ext_new makes a box of a creator's name with the class whose constructor it is. */
#ifndef MAX_CREATORS
#define MAX_CREATORS 16
#endif
struct creator { t_newmethod newm; unsigned char args[MAXPDARG + 1]; char name[1]; };
static struct creator *CR[MAX_CREATORS];
static int ncreators;

void class_addcreator(t_newmethod newm, t_symbol *s, t_atomtype a1, ...)
{
    struct creator *r;
    va_list ap;
    t_atomtype t = a1;
    int n = 0, i;
    if (!s || !newm || !(r = (struct creator *)keep_alloc(sizeof *r + strlen(s->s_name)))) return;
    for (i = 0; i < ncreators && CR[i] != r; i++) {}
    if (i == ncreators) {
        if (ncreators == MAX_CREATORS) {
            say(1, "pdlang: creator %s: the creator table (%d names) is full", s->s_name, MAX_CREATORS);
            return;
        }
        CR[ncreators++] = r;
    }
    strcpy(r->name, s->s_name);
    r->newm = newm;
    va_start(ap, a1);
    while (t != A_NULL && n < MAXPDARG) { r->args[n++] = (unsigned char)t; t = (t_atomtype)va_arg(ap, int); }
    va_end(ap);
    r->args[n] = 0;
}

void class_addbang(t_class *c, t_method fn) { if (c) c->slot[S_BANG] = fn; }
void class_doaddfloat(t_class *c, t_method fn) { if (c) c->slot[S_FLOAT] = fn; }
void class_addsymbol(t_class *c, t_method fn) { if (c) c->slot[S_SYMBOL] = fn; }
void class_addlist(t_class *c, t_method fn) { if (c) c->slot[S_LIST] = fn; }
/* no compiled call sends a pointer: the slot is not kept */
void (class_addpointer)(t_class *c, t_method fn) { (void)c; (void)fn; }
void class_addanything(t_class *c, t_method fn) { if (c) c->slot[S_ANY] = fn; }

void class_addmethod(t_class *c, t_method fn, t_symbol *sel, t_atomtype a1, ...)
{
    va_list ap;
    t_atomtype t = a1;
    struct meth *m;
    int n = 0;
    if (!c) return;
    if (sel == &s_signal) {
        if (c->sigin) post("warning: signal method overrides class_mainsignalin");
        c->sigin = -1;
    }
    /* the fixed-slot selectors are filed in their slots, as class_doaddmethod does */
    if (sel == &s_bang) { class_addbang(c, fn); return; }
    if (sel == &s_float) { class_doaddfloat(c, fn); return; }
    if (sel == &s_symbol) { class_addsymbol(c, fn); return; }
    if (sel == &s_list) { class_addlist(c, fn); return; }
    if ((unsigned)c->nmeth >= S.n.methods) { say(1, "pdlang: class %s: method table full", c->name->s_name); return; }
    m = &class_meths(c)[c->nmeth++];
    m->sel = sel; m->fn = fn;
    va_start(ap, a1);
    while (t != A_NULL && n < MAXPDARG) { m->args[n++] = (unsigned char)t; t = (t_atomtype)va_arg(ap, int); }
    va_end(ap);
    m->args[n] = 0;
}

void class_domainsignalin(t_class *c, int onset)
{
    if (!c) return;
    if (onset <= 0) onset = -1;
    else {
        if (c->slot[S_FLOAT]) post("warning: %s: float method overwritten", c->name->s_name);
        c->slot[S_FLOAT] = (t_method)floatforsignal_marker;
    }
    c->sigin = onset;
}

/* ---- instances, inlets, outlets --------------------------------------------------------------------------- */
static int inst_of(const void *obj)
{
    int i;
    for (i = 0; i < S.ninst; i++)
        if (S.insts[i].live && (const void *)S.insts[i].obj == obj) return i;
    return -1;
}

/* The instance a let or a clock made on `obj` belongs to: the one whose object it is or, in a constructor, the instance
 * being made (an object the constructor made after its first, which it may return in its place). */
static int owner_inst(const void *obj)
{
    int i = inst_of(obj);
    return i < 0 && S.frame && S.frame->mode == M_INIT ? S.frame->inst : i;
}

/* The first object a constructor makes of a class that has a constructor is the instance's, from the object pool (a box's
 * `size`, as the module sizes it). Any other (one of a class with none, a proxy's, which ELSE's `hot` makes before its
 * own object; or a second object of the class that the constructor returns in place of the first, which Pd then never
 * frees) comes from the heap, so the constructor's heap measurement counts it. */
t_pd *pd_new(t_class *c)
{
    t_pd *x;
    size_t n = (c->size + UNIT - 1) & ~(size_t)(UNIT - 1);
    inst_t *in = frame_inst();
    if (!in || (in->obj && S.frame->mode != M_INIT)) { say(1, "pdlang: pd_new outside a constructor"); return 0; }
    if (in->obj || !c->newm) {
        x = (t_pd *)heap_alloc(n, 0);
        *x = c;
        return x;
    }
    in->cls = c;   /* so that a refusal below names the class */
    if (S.obj_top + n > S.n.obj_bytes) { pool_fail("object pool", c->size, "call abandoned"); return 0; }
    x = (t_pd *)(S.objpool + S.obj_top);
    memset(x, 0, n);
    S.obj_top += n;
    *x = c;
    in->obj = x; in->cls = c;
    return x;
}

void pd_free(t_pd *x)
{
    int i = inst_of(x);
    if (i < 0) return;
    if ((*x)->freem) ((void (*)(t_pd *))(*x)->freem)(x);
    S.insts[i].live = 0;
}

/* Does the instance being made own `p`: inside its object (a proxy struct the object holds, changed's) or inside a block
 * of the heap (an array of proxies from getbytes, or a further pd_new, lace's and selector's)? */
static int inst_owns(const t_object *o, const void *p)
{
    const char *c = (const char *)p, *b = (const char *)o;
    if (c >= b && c < b + (*(t_class *const *)o)->size) return 1;
    return heap_has(&S.h, p);
}

/* A proxy inlet (`inlet_new(o, dest, 0, 0)` with `dest` another t_pd): every message forwarded to `dest` as it is, as Pd's
 * inlet does (src/m_obj.c inlet_bang .. inlet_anything at f009fd8d). Such an inlet whose `dest` the instance owns
 * (inst_owns) is one of the instance's inlets; any other destination is refused. */
static int is_proxy(const t_inlet *i) { return !i->from && i->dest != &i->owner->ob_pd; }
static int is_class(const t_class *c) { return S.classes && c >= S.classes && c < S.classes + S.nclasses; }

static t_inlet *add_inlet(t_object *o, t_pd *dest, t_symbol *from, t_symbol *to)
{
    t_inlet *x, *y;
    if ((unsigned)S.ninlets >= S.n.lets) { alloc_fail(sizeof *x, "call abandoned"); return 0; }
    x = &S.inlets[S.ninlets++];
    x->owner = o; x->dest = dest; x->from = from; x->to = to;
    if (dest != &o->ob_pd) {
        inst_t *in = frame_inst();
        if (in && (from || !inst_owns(o, dest))) in->refusal = "inlet_new to another object";
    }
    if ((y = o->ob_inlet)) { while (y->next) y = y->next; y->next = x; } else o->ob_inlet = x;
    return x;
}
t_inlet *inlet_new(t_object *o, t_pd *dest, t_symbol *s1, t_symbol *s2) { return add_inlet(o, dest, s1, s2); }
t_inlet *signalinlet_new(t_object *o, t_float f)
{ t_inlet *x = add_inlet(o, &o->ob_pd, &s_signal, &s_signal); if (x) x->scalar = f; return x; }
t_inlet *floatinlet_new(t_object *o, t_float *fp)
{ t_inlet *x = add_inlet(o, &o->ob_pd, &s_float, 0); if (x) x->fp = fp; return x; }
t_inlet *symbolinlet_new(t_object *o, t_symbol **sp)
{ t_inlet *x = add_inlet(o, &o->ob_pd, &s_symbol, 0); if (x) x->sp = sp; return x; }
void inlet_free(t_inlet *i) { (void)i; }

t_outlet *outlet_new(t_object *o, t_symbol *s)
{
    t_outlet *x, *y;
    if ((unsigned)S.noutlets >= S.n.lets) { alloc_fail(sizeof *x, "call abandoned"); return 0; }
    x = &S.outlets[S.noutlets++];
    x->owner = o; x->sym = s; x->inst = owner_inst(o); x->index = 0;
    if ((y = o->ob_outlet)) { while (y->next) { y = y->next; x->index++; } x->index++; y->next = x; } else o->ob_outlet = x;
    return x;
}
void outlet_free(t_outlet *o) { (void)o; }
t_symbol *outlet_getsymbol(t_outlet *o) { return o->sym; }

/* ---- the compiled patch's signal connections (g_canvas.h, m_imp.h) ------------------------------------------- */
/* The scalar Pd reads at signal inlet `m` (counting signal inlets only) when nothing is connected to it: the main
 * inlet's float field (CLASS_MAINSIGNALIN), else the inlet record's scalar, which fill_inlets copies into the input
 * before each perform. As src/m_obj.c obj_findsignalscalar at f009fd8d, a shared zero when there is no such inlet. */
t_float *obj_findsignalscalar(const t_object *x, int m)
{
    static t_float zero;
    t_class *c = x->ob_pd;
    t_inlet *i;
    if (c->firstin && c->sigin && !m--) return c->sigin > 0 ? (t_float *)((char *)x + c->sigin) : &zero;
    for (i = x->ob_inlet; i; i = i->next)
        if (i->from == &s_signal && m-- == 0) return &i->scalar;
    return &zero;
}

/* The source end of every connection linetraverser_next reports: a signal outlet of no object (a connection's source
 * is a box the compiler lowers itself). */
static struct _outlet conn_outlet = {0, 0, &s_signal, -1, 0};

/* Pd walks a canvas's connections; the externals runtime walks, whatever canvas is given, each live instance's signal-connected
 * inlets (an `s` of the inlet kinds pdlang_ext_new got), in instance order and inlet order. Its place is kept in
 * tr_nextoutno (the instance) and tr_nin (the next inlet position). */
void linetraverser_start(t_linetraverser *t, t_canvas *x)
{
    memset(t, 0, sizeof *t);
    t->tr_x = x;
}
t_outconnect *linetraverser_next(t_linetraverser *t)
{
    for (; t->tr_nextoutno < S.ninst; t->tr_nextoutno++, t->tr_nin = 0) {
        inst_t *in = &S.insts[t->tr_nextoutno];
        const char *conn = inst_conn(in);
        if (!in->live) continue;
        while (t->tr_nin < (int)S.n.lets + 2 && conn[t->tr_nin]) {
            int p = t->tr_nin++, k = p - (in->cls->firstin ? 1 : 0);
            t_inlet *i = ((t_object *)in->obj)->ob_inlet;
            if (conn[p] != 's') continue;
            if (k < 0) i = 0;
            else while (i && k--) i = i->next;
            t->tr_ob = 0; t->tr_outno = 0; t->tr_outlet = &conn_outlet;
            t->tr_ob2 = (t_object *)in->obj; t->tr_inlet = i; t->tr_inno = p;
            return (t_outconnect *)&conn_outlet;
        }
    }
    return 0;
}

/* The most atoms of one outlet message the running call's hook gets: its buffer, on the stack, holds this many floats and a
 * longer message is clipped to them. The descriptor's `c:list<N>` outlet type (N the atoms of every list the class sends) is
 * refused above this, so the compiler never lowers a list that would be clipped. Kept equal to `LIST_OUTLET_MAX` in
 * crates/pdlang-control/src/control/ext.rs (docs/STATE-ABI.md); a unit test reads this line. */
#define PDLANG_EXT_OUTLET_MAX 64

/* An outlet call reaches the host: the host decides where it goes (Pd walks the connection list here). */
static void emit(t_outlet *o, t_symbol *sel, int argc, t_atom *argv)
{
    inst_t *in;
    if (!o || o->inst < 0) return;
    in = &S.insts[o->inst];
    if (in->inert) return;
    if (S.frame && S.frame->mode == M_PERFORM) in->n_emit_perform++;
    if (extrt_couta) {
        /* the running pdlang_ext_call_a takes floats and symbols: any other atom (a pointer) is a shape no descriptor
         * declares; a message past the buffer is clipped as the float hook clips it */
        float f[PDLANG_EXT_OUTLET_MAX];
        const char *nm[PDLANG_EXT_OUTLET_MAX];
        int i, n = argc < PDLANG_EXT_OUTLET_MAX ? argc : PDLANG_EXT_OUTLET_MAX, anysym = 0;
        for (i = 0; i < n; i++) {
            if (argv[i].a_type == A_FLOAT) { f[i] = argv[i].a_w.w_float; nm[i] = 0; }
            else if (argv[i].a_type == A_SYMBOL) { f[i] = 0; nm[i] = argv[i].a_w.w_symbol->s_name; anysym = 1; }
            else {
                if (!in->posted_shape) { in->posted_shape = 1; say(1, "pdlang: %s outlet %d emitted a message of an undeclared shape, dropped", in->cls->name->s_name, o->index); }
                return;
            }
        }
        extrt_couta(S.callud, o->inst, o->index, S.frame ? S.frame->mode : M_METHOD, sel ? sel->s_name : "", n, f,
            anysym ? nm : 0);
        return;
    }
    if (S.cout) {
        /* the running pdlang_ext_call_f takes floats only: any other atom is a shape the descriptor does not declare */
        float f[PDLANG_EXT_OUTLET_MAX];
        int i;
        for (i = 0; i < argc && i < PDLANG_EXT_OUTLET_MAX; i++) {
            if (argv[i].a_type != A_FLOAT) {
                if (!in->posted_shape) { in->posted_shape = 1; say(1, "pdlang: %s outlet %d emitted a message of an undeclared shape, dropped", in->cls->name->s_name, o->index); }
                return;
            }
            f[i] = argv[i].a_w.w_float;
        }
        S.cout(S.callud, o->inst, o->index, S.frame ? S.frame->mode : M_METHOD, argc < PDLANG_EXT_OUTLET_MAX ? argc : PDLANG_EXT_OUTLET_MAX, f);
        return;
    }
    if (H.out) H.out(H.ud, o->inst, o->index, S.frame ? S.frame->mode : M_METHOD, sel, argc, argv);
}
void outlet_pointer(t_outlet *o, t_gpointer *gp)
{
    t_atom a;
    SETPOINTER(&a, gp);
    emit(o, &s_pointer, 1, &a);
}
void outlet_bang(t_outlet *o) { emit(o, &s_bang, 0, 0); }
void outlet_float(t_outlet *o, t_float f) { t_atom a; SETFLOAT(&a, f); emit(o, &s_float, 1, &a); }
void outlet_symbol(t_outlet *o, t_symbol *s) { t_atom a; SETSYMBOL(&a, s); emit(o, &s_symbol, 1, &a); }
void outlet_list(t_outlet *o, t_symbol *s, int argc, t_atom *argv) { (void)s; emit(o, &s_list, argc, argv); }
void outlet_anything(t_outlet *o, t_symbol *s, int argc, t_atom *argv) { emit(o, s, argc, argv); }

/* The module's outlet hook got a message of floats from outlet `outlet` of the instance that matches none of the
 * outlet's arms (a count the descriptor does not give it): the hook drops it and calls this, which posts the line of
 * emit's non-float drop, once per instance (the same flag), to the running call's print hook. */
void pdlang_ext_shape_drop(BLOCK_ARG int inst, int outlet)
{
    ENTER;
    if (inst >= 0 && inst < S.ninst && S.insts[inst].live && !S.insts[inst].posted_shape) {
        S.insts[inst].posted_shape = 1;
        say(1, "pdlang: %s outlet %d emitted a message of an undeclared shape, dropped", S.insts[inst].cls->name->s_name,
            outlet);
    }
    LEAVE;
}

/* ---- the five fixed slots and Pd's default rules (src/m_class.c:298-390) ---------------------------------------- */
static void call_any(t_pd *x, t_symbol *s, int argc, t_atom *argv);
static void call_list(t_pd *x, t_symbol *s, int argc, t_atom *argv);

static void call_bang(t_pd *x)
{
    t_class *c = *x;
    if (c->slot[S_BANG]) ((void (*)(t_pd *))c->slot[S_BANG])(x);
    else if (c->slot[S_LIST]) call_list(x, 0, 0, 0);
    else call_any(x, &s_bang, 0, 0);
}
static void call_float(t_pd *x, t_float f)
{
    t_class *c = *x;
    t_atom at;
    SETFLOAT(&at, f);
    if (c->slot[S_FLOAT] == (t_method)floatforsignal_marker) {
        if (c->sigin > 0) *(t_float *)(((char *)x) + c->sigin) = f;
        else pd_error(x, "%s: float unexpected for signal input", c->name->s_name);
    } else if (c->slot[S_FLOAT]) ((void (*)(t_pd *, t_floatarg))c->slot[S_FLOAT])(x, f);
    else if (c->slot[S_LIST]) call_list(x, 0, 1, &at);
    else call_any(x, &s_float, 1, &at);
}
static void call_symbol(t_pd *x, t_symbol *s)
{
    t_class *c = *x;
    t_atom at;
    SETSYMBOL(&at, s);
    if (c->slot[S_SYMBOL]) ((void (*)(t_pd *, t_symbol *))c->slot[S_SYMBOL])(x, s);
    else if (c->slot[S_LIST]) call_list(x, 0, 1, &at);
    else call_any(x, &s_symbol, 1, &at);
}
static void call_any(t_pd *x, t_symbol *s, int argc, t_atom *argv)
{
    t_class *c = *x;
    if (c->slot[S_ANY]) ((void (*)(t_pd *, t_symbol *, int, t_atom *))c->slot[S_ANY])(x, s, argc, argv);
    else pd_error(x, "%s: no method for '%s'", c->name->s_name, s->s_name);
}
/* send a message to an inlet record: forwarded to its destination, stored, or refused as Pd's inlet.c does */
static void typed(t_pd *x, t_symbol *s, int argc, t_atom *argv);
static void inlet_recv(t_inlet *i, t_symbol *s, int argc, t_atom *argv)
{
    if (i->from == &s_signal) {                               /* a signal inlet: a float is its scalar (src/m_obj.c, inlet_float) */
        if (s == &s_float && argc == 1 && argv->a_type == A_FLOAT) { i->scalar = argv->a_w.w_float; i->has_scalar = 1; }
        return;                                               /* any other control message: dropped here */
    }
    if (i->fp && s == &s_float && argc == 1 && argv->a_type == A_FLOAT) { *i->fp = argv->a_w.w_float; return; }
    if (i->sp && s == &s_symbol && argc == 1 && argv->a_type == A_SYMBOL) { *i->sp = argv->a_w.w_symbol; return; }
    if (!i->from) { typed(i->dest, s, argc, argv); return; }  /* inlet_new(.., 0, 0): every message, as it is */
    if (i->to && (s == i->from || (i->from == &s_list && s == &s_float))) typed(i->dest, i->to, s == &s_bang ? 0 : argc, argv);
    else pd_error(i->owner, "inlet: expected '%s' but got '%s'", i->from->s_name, s->s_name);
}
static void call_list(t_pd *x, t_symbol *s, int argc, t_atom *argv)
{
    t_class *c = *x;
    (void)s;
    if (c->slot[S_LIST]) { ((void (*)(t_pd *, t_symbol *, int, t_atom *))c->slot[S_LIST])(x, &s_list, argc, argv); return; }
    if (argc == 0 && c->slot[S_BANG]) { call_bang(x); return; }
    if (argc == 1) {
        if (argv->a_type == A_FLOAT && c->slot[S_FLOAT]) { call_float(x, argv->a_w.w_float); return; }
        if (argv->a_type == A_SYMBOL && c->slot[S_SYMBOL]) { call_symbol(x, argv->a_w.w_symbol); return; }
    }
    if (c->slot[S_ANY]) call_any(x, &s_list, argc, argv);
    else if (c->patchable) obj_list((t_object *)x, s, argc, argv);
    else call_any(x, &s_list, argc, argv);
}
/* Pd's obj_list (src/m_obj.c:296-315), the default list rule of a patchable class and called by classes too: element k
 * goes to inlet k, the first last, into the main inlet; an empty list is pd_emptylist's bang (src/m_class.c:315-320). */
void obj_list(t_object *o, t_symbol *s, int argc, t_atom *argv)
{
    t_pd *x = &o->ob_pd;
    t_inlet *ip = o->ob_inlet;
    t_atom *ap;
    int count;
    (void)s;
    if (!argc) {
        if ((*x)->slot[S_BANG]) ((void (*)(t_pd *))(*x)->slot[S_BANG])(x);
        else call_any(x, &s_bang, 0, 0);
        return;
    }
    for (count = argc - 1, ap = argv + 1; ip && count--; ap++, ip = ip->next)
        inlet_recv(ip, ap->a_type == A_FLOAT ? &s_float : &s_symbol, 1, ap);
    if (argv->a_type == A_FLOAT) call_float(x, argv->a_w.w_float); else call_symbol(x, argv->a_w.w_symbol);
}
/* A t_inlet is not a t_pd here (no class word), but classes pass the inlet they made with inlet_new to pd_float to give a signal
 * inlet its scalar value (`pd_float((t_pd *)x->x_inlet, f)`, the idiom of cyclone's maximum~, scale~, ...): such a call is the
 * inlet receiving the message, as Pd's inlet class does. */
static t_inlet *as_inlet(t_pd *x)
{
    t_inlet *i = (t_inlet *)x;
    return S.inlets && i >= S.inlets && i < S.inlets + S.n.lets ? i : 0;
}
void pd_bang(t_pd *x) { t_inlet *i = as_inlet(x); if (i) inlet_recv(i, &s_bang, 0, 0); else call_bang(x); }
void pd_float(t_pd *x, t_float f)
{
    t_inlet *i = as_inlet(x);
    t_atom a;
    SETFLOAT(&a, f);
    if (i) inlet_recv(i, &s_float, 1, &a); else call_float(x, f);
}
void pd_symbol(t_pd *x, t_symbol *s)
{
    t_inlet *i = as_inlet(x);
    t_atom a;
    SETSYMBOL(&a, s);
    if (i) inlet_recv(i, &s_symbol, 1, &a); else call_symbol(x, s);
}
void pd_list(t_pd *x, t_symbol *s, int argc, t_atom *argv)
{
    t_inlet *i = as_inlet(x);
    if (i) inlet_recv(i, &s_list, argc, argv); else call_list(x, s, argc, argv);
}

/* ---- typed-argument marshalling (pd_typedmess, src/m_class.c:1001-1198) ----------------------------------------- */
typedef struct { t_int i; t_floatarg d; } arg_t;
#define IS_I 0
#define IS_F 1
#define TY_I t_int
#define TY_F t_floatarg
#define AG_I(k) a[k].i
#define AG_F(k) a[k].d
#define KEY1(l0) ((1 << 5) | IS_##l0)
#define KEY2(l0, l1) ((2 << 5) | IS_##l0 | (IS_##l1 << 1))
#define KEY3(l0, l1, l2) ((3 << 5) | IS_##l0 | (IS_##l1 << 1) | (IS_##l2 << 2))
#define KEY4(l0, l1, l2, l3) ((4 << 5) | IS_##l0 | (IS_##l1 << 1) | (IS_##l2 << 2) | (IS_##l3 << 3))
#define KEY5(l0, l1, l2, l3, l4) ((5 << 5) | IS_##l0 | (IS_##l1 << 1) | (IS_##l2 << 2) | (IS_##l3 << 3) | (IS_##l4 << 4))
/* every sequence of up to five integer-or-float arguments: the call is made with the argument types in their own order */
#define PATTERNS(C0, C1, C2, C3, C4, C5) \
    C0() C1(I) C1(F) \
    C2(I,I) C2(F,I) C2(I,F) C2(F,F) \
    C3(I,I,I) C3(F,I,I) C3(I,F,I) C3(F,F,I) C3(I,I,F) C3(F,I,F) C3(I,F,F) C3(F,F,F) \
    C4(I,I,I,I) C4(F,I,I,I) C4(I,F,I,I) C4(F,F,I,I) C4(I,I,F,I) C4(F,I,F,I) C4(I,F,F,I) C4(F,F,F,I) \
    C4(I,I,I,F) C4(F,I,I,F) C4(I,F,I,F) C4(F,F,I,F) C4(I,I,F,F) C4(F,I,F,F) C4(I,F,F,F) C4(F,F,F,F) \
    C5(I,I,I,I,I) C5(F,I,I,I,I) C5(I,F,I,I,I) C5(F,F,I,I,I) C5(I,I,F,I,I) C5(F,I,F,I,I) C5(I,F,F,I,I) C5(F,F,F,I,I) \
    C5(I,I,I,F,I) C5(F,I,I,F,I) C5(I,F,I,F,I) C5(F,F,I,F,I) C5(I,I,F,F,I) C5(F,I,F,F,I) C5(I,F,F,F,I) C5(F,F,F,F,I) \
    C5(I,I,I,I,F) C5(F,I,I,I,F) C5(I,F,I,I,F) C5(F,F,I,I,F) C5(I,I,F,I,F) C5(F,I,F,I,F) C5(I,F,F,I,F) C5(F,F,F,I,F) \
    C5(I,I,I,F,F) C5(F,I,I,F,F) C5(I,F,I,F,F) C5(F,F,I,F,F) C5(I,I,F,F,F) C5(F,I,F,F,F) C5(I,F,F,F,F) C5(F,F,F,F,F)

/* constructors: the first argument of the call is the first typed argument */
#define N0() case (0 << 5): return ((t_pd *(*)(void))fn)();
#define N1(l0) case KEY1(l0): return ((t_pd *(*)(TY_##l0))fn)(AG_##l0(0));
#define N2(l0, l1) case KEY2(l0, l1): return ((t_pd *(*)(TY_##l0, TY_##l1))fn)(AG_##l0(0), AG_##l1(1));
#define N3(l0, l1, l2) case KEY3(l0, l1, l2): \
    return ((t_pd *(*)(TY_##l0, TY_##l1, TY_##l2))fn)(AG_##l0(0), AG_##l1(1), AG_##l2(2));
#define N4(l0, l1, l2, l3) case KEY4(l0, l1, l2, l3): \
    return ((t_pd *(*)(TY_##l0, TY_##l1, TY_##l2, TY_##l3))fn)(AG_##l0(0), AG_##l1(1), AG_##l2(2), AG_##l3(3));
#define N5(l0, l1, l2, l3, l4) case KEY5(l0, l1, l2, l3, l4): \
    return ((t_pd *(*)(TY_##l0, TY_##l1, TY_##l2, TY_##l3, TY_##l4))fn)(AG_##l0(0), AG_##l1(1), AG_##l2(2), AG_##l3(3), AG_##l4(4));
static t_pd *call_new(void *fn, int key, const arg_t *a)
{
    switch (key) { PATTERNS(N0, N1, N2, N3, N4, N5) default: return 0; }
}
/* methods: the object comes first */
#define M0() case (0 << 5): ((void (*)(t_pd *))fn)(x); return;
#define M1(l0) case KEY1(l0): ((void (*)(t_pd *, TY_##l0))fn)(x, AG_##l0(0)); return;
#define M2(l0, l1) case KEY2(l0, l1): ((void (*)(t_pd *, TY_##l0, TY_##l1))fn)(x, AG_##l0(0), AG_##l1(1)); return;
#define M3(l0, l1, l2) case KEY3(l0, l1, l2): \
    ((void (*)(t_pd *, TY_##l0, TY_##l1, TY_##l2))fn)(x, AG_##l0(0), AG_##l1(1), AG_##l2(2)); return;
#define M4(l0, l1, l2, l3) case KEY4(l0, l1, l2, l3): \
    ((void (*)(t_pd *, TY_##l0, TY_##l1, TY_##l2, TY_##l3))fn)(x, AG_##l0(0), AG_##l1(1), AG_##l2(2), AG_##l3(3)); return;
#define M5(l0, l1, l2, l3, l4) case KEY5(l0, l1, l2, l3, l4): \
    ((void (*)(t_pd *, TY_##l0, TY_##l1, TY_##l2, TY_##l3, TY_##l4))fn)(x, AG_##l0(0), AG_##l1(1), AG_##l2(2), AG_##l3(3), AG_##l4(4)); \
    return;
static void call_meth(void *fn, t_pd *x, int key, const arg_t *a)
{
    switch (key) { PATTERNS(M0, M1, M2, M3, M4, M5) default: return; }
}

/* Match the atoms against a method's argument types; fills the call arguments and the type key. 0 = bad arguments. */
static int marshal(const unsigned char *wp, int argc, t_atom *argv, int is_new, arg_t *a, int *key)
{
    int n = 0, bits = 0;
    unsigned char want;
    if (argc > MAXPDARG) argc = MAXPDARG;
    while ((want = *wp++)) {
        switch (want) {
        case A_FLOAT: case A_DEFFLOAT:
            if (!argc && want == A_FLOAT) return 0;
            if (!argc) a[n].d = 0;
            else { if (argv->a_type != A_FLOAT) return 0; a[n].d = argv->a_w.w_float; argc--; argv++; }
            bits |= IS_F << n; n++;
            break;
        case A_SYMBOL: case A_DEFSYM:
            if (!argc && want == A_SYMBOL) return 0;
            if (!argc) a[n].i = (t_int)&s_;
            else {
                if (argv->a_type == A_SYMBOL) a[n].i = (t_int)argv->a_w.w_symbol;
                else if (is_new && argv->a_type == A_FLOAT && argv->a_w.w_float == 0) a[n].i = (t_int)&s_; /* an unfilled $ argument */
                else return 0;
                argc--; argv++;
            }
            n++;
            break;
        default: return 0;
        }
    }
    *key = (n << 5) | bits;
    return 1;
}

/* pd_typedmess for an object of a runtime class: fixed slots first, then the method table, then the "anything" rule */
static void typed(t_pd *x, t_symbol *s, int argc, t_atom *argv)
{
    t_class *c = *x;
    int i, key;
    arg_t a[MAXPDARG + 1];
    if (s == &s_float) {
        if (!argc) call_float(x, 0); else if (argv->a_type == A_FLOAT) call_float(x, argv->a_w.w_float); else goto bad;
        return;
    }
    if (s == &s_bang) { call_bang(x); return; }
    if (s == &s_list) { call_list(x, s, argc, argv); return; }
    if (s == &s_symbol) { call_symbol(x, argc && argv->a_type == A_SYMBOL ? argv->a_w.w_symbol : &s_); return; }
    for (i = 0; i < c->nmeth; i++) {
        struct meth *m = &class_meths(c)[i];
        if (m->sel != s) continue;
        if (m->args[0] == A_GIMME) { ((void (*)(t_pd *, t_symbol *, int, t_atom *))m->fn)(x, s, argc, argv); return; }
        if (!marshal(m->args, argc, argv, 0, a, &key)) goto bad;
        call_meth((void *)m->fn, x, key, a);
        return;
    }
    call_any(x, s, argc, argv);
    return;
bad:
    pd_error(x, "bad arguments for message '%s' to object '%s'", s->s_name, c->name->s_name);
}
void pd_typedmess(t_pd *x, t_symbol *s, int argc, t_atom *argv) { typed(x, s, argc, argv); }

/* ---- dsp: dsp_add records the perform chain of the instance being prepared; the host runs it ---------------------- */
static t_int *chain_end(t_int *w) { (void)w; return 0; }

void dsp_addv(t_perfroutine f, int n, t_int *vec)
{
    inst_t *in = frame_inst();
    t_int *chain;
    int i;
    if (!in) return;
    if ((size_t)in->chain_n + (size_t)n + 1 + 1 > S.n.chain_words) { pd_error(0, "pdlang: dsp chain full"); return; }
    chain = inst_chain(in);
    chain[in->chain_n++] = (t_int)f;
    for (i = 0; i < n; i++) chain[in->chain_n++] = vec[i];
}
void dsp_add(t_perfroutine f, int n, ...)
{
    t_int vec[MAXPDARG * 4];
    va_list ap;
    int i;
    if (n > (int)(sizeof vec / sizeof *vec)) { pd_error(0, "pdlang: dsp_add: %d arguments", n); return; }
    va_start(ap, n);
    for (i = 0; i < n; i++) vec[i] = va_arg(ap, t_int);
    va_end(ap);
    dsp_addv(f, n, vec);
}

/* Pd's ready-made perform routines and the dsp_add_* calls that add them (src/d_ugen.c, src/d_arithmetic.c at f009fd8d):
 * an external zeroes, copies or sums vectors with them instead of a routine of its own */
t_int *zero_perform(t_int *w)
{
    t_sample *out = (t_sample *)w[1];
    int n = (int)w[2];
    while (n--) *out++ = 0;
    return w + 3;
}
t_int *copy_perform(t_int *w)
{
    t_sample *in = (t_sample *)w[1], *out = (t_sample *)w[2];
    int n = (int)w[3];
    while (n--) *out++ = *in++;
    return w + 4;
}
t_int *plus_perform(t_int *w)
{
    t_sample *in1 = (t_sample *)w[1], *in2 = (t_sample *)w[2], *out = (t_sample *)w[3];
    int n = (int)w[4];
    while (n--) *out++ = *in1++ + *in2++;
    return w + 5;
}
t_int *scalarcopy_perform(t_int *w)
{
    t_float f = *(t_float *)w[1];
    t_sample *out = (t_sample *)w[2];
    int n = (int)w[3];
    while (n--) *out++ = f;
    return w + 4;
}
void dsp_add_zero(t_sample *out, int n) { dsp_add(zero_perform, 2, out, (t_int)n); }
void dsp_add_copy(t_sample *in, t_sample *out, int n) { dsp_add(copy_perform, 3, in, out, (t_int)n); }
void dsp_add_plus(t_sample *in1, t_sample *in2, t_sample *out, int n) { dsp_add(plus_perform, 4, in1, in2, out, (t_int)n); }
void dsp_add_scalarcopy(t_float *in, t_sample *out, int n) { dsp_add(scalarcopy_perform, 3, in, out, (t_int)n); }
void signal_setmultiout(t_signal **sp, int nchans)
{
    inst_t *in = frame_inst();
    (void)sp;
    if (nchans != 1) {
        if (in) in->refusal = "signal_setmultiout with more than one channel";
        pd_error(0, "pdlang: multichannel signals are not supported (%d channels)", nchans);
    }
}

/* ---- clocks: a list the host drives on the logical clock (src/m_sched.c:60-125) ----------------------------------- */
t_clock *clock_new(void *owner, t_method fn)
{
    t_clock *c;
    int i = owner_inst(owner);
    if ((unsigned)S.nclocks >= S.n.clocks) { alloc_fail(sizeof *c, "call abandoned"); return 0; }
    c = &S.clocks[S.nclocks++];
    c->owner = (t_pd *)owner; c->fn = fn; c->settime = -1; c->unit = TIMEUNITPERMSEC; c->inst = i; c->used = 1; c->touched = 0;
    if (i >= 0) S.insts[i].n_clocks++;
    return c;
}
void clock_free(t_clock *c) { if (c) { c->used = 0; c->settime = -1; } }
void clock_unset(t_clock *c) { c->settime = -1; c->touched = 1; }
void clock_set(t_clock *c, double ticks) { c->settime = ticks < S.systime ? S.systime : ticks; c->touched = 1; }
void clock_delay(t_clock *c, double ms) { clock_set(c, S.systime + c->unit * ms); }
double clock_getlogicaltime(void) { return S.systime; }
double clock_getsystime(void) { return S.systime; }
double clock_gettimesince(double prev) { return (S.systime - prev) / TIMEUNITPERMSEC; }
double clock_getsystimeafter(double ms) { return S.systime + ms * TIMEUNITPERMSEC; }

/* ---- host entry points ------------------------------------------------------------------------------------- */
/* The process-wide hooks (`H`, kept by every start): `print` gets every post a class's setup makes and every post made
 * outside a pdlang_ext_call_f by a state whose ctx has no print hook of its own (pdlang_extrt_set_print), `out` each
 * message an outlet sends outside one. Without a print hook those posts are dropped. */
void pdlang_ext_hooks(pdlang_ext_print_fn print, pdlang_ext_out_fn out, void *ud) { H.print = print; H.pud = ud; H.out = out; H.ud = ud; }
/* The print hook of the ctx `key` (a compiled patch's pdlang_ext_set_print passes its ctx): every post its state makes
 * outside a method call (pdlang_init's above all) but a class's setup goes to `print` with `ud`; NULL drops them. Kept across every later
 * start of that ctx, so a host sets it before pdlang_init. Returns 1, or 0 when EXTRT_PRINT_HOOKS other ctxs hold a
 * hook (one set to NULL frees its entry) or `key` is NULL. */
int pdlang_extrt_set_print(const void *key, pdlang_ext_print_fn print, void *ud)
{
    int i, free_at = -1;
    if (!key) return 0;
    for (i = 0; i < nprint && P[i].key != key; i++)
        if (!P[i].print && free_at < 0) free_at = i;
    if (i == nprint) {
        if (free_at >= 0) i = free_at;
        else if (nprint < EXTRT_PRINT_HOOKS) nprint++;
        else return 0;
    }
    P[i].key = key; P[i].print = print; P[i].ud = ud;
    return 1;
}

/* A fresh state of counts `n` in `block` (`bytes` long) for the ctx `key`: the block zeroed up to
 * extrt_block_bytes(n), its tables laid out, its heap the `heap_bytes` at `heap` (heap_reset), and the state current. A
 * block shorter than that, not at an address 16 (UNIT)
 * divides, or none, is refused: one post naming it, the state `extrt_refused` with `failed` 1, and every later call on
 * the block inert; nothing is written to the block but its first word, zeroed (when the block holds it) so that no later
 * call takes it for a state. */
static int start_state(void *block, size_t bytes, const struct pdlang_ext_counts *n, t_float sr, int blocksize,
    unsigned char *heap, size_t heap_bytes, const void *key)
{
    size_t need = extrt_block_bytes(n);
    if (!block) bytes = 0;
    if (!need || bytes < need || ((size_t)block & (UNIT - 1))) {
        if (block && !((size_t)block & (UNIT - 1)) && bytes >= sizeof(unsigned)) ((struct extrt *)block)->magic = 0;
        extrt_cur = &extrt_refused;
        memset(&S, 0, sizeof S);
        S.failed = 1;
        S.key = key;
        if (!need) say(1, "pdlang: the externals counts need a block larger than the address space");
        else if (bytes < need)
            say(1, "pdlang: the externals block is %lu bytes, the patch's counts need %lu", (unsigned long)bytes, (unsigned long)need);
        else say(1, "pdlang: the externals block is not at an address 16 divides");
        return 0;
    }
    memset(block, 0, need);
    extrt_cur = (struct extrt *)block;
    S.magic = EXTRT_MAGIC;
    S.key = key;
    S.n = *n;
    extrt_layout(n, extrt_cur);
    S.sr = sr; S.blk = blocksize;
    heap_reset(heap, heap_bytes);
    return 1;
}

#ifdef EXTRT_DESCRIBE
/* the introspection build only: a fresh state in its static state, for the -D counts, whose instances share one heap of
 * `heap_limit` bytes of its heap table (0: all of it), so a measurement of one class sees every allocation it makes */
void pdlang_ext_reset(t_float sr, int blocksize, size_t heap_limit)
{
    if (!heap_limit || heap_limit > EXTRT_HEAP_BYTES) heap_limit = EXTRT_HEAP_BYTES;
    start_state(&extrt_state, sizeof extrt_state, &extrt_defaults, sr, blocksize, extrt_state.heap, heap_limit, 0);
}
#endif

struct call { int a; int b; int argc; t_atom *argv; t_symbol *sel; void *p; int result; };

static void do_setup(void *p) { ((void (*)(void))((struct call *)p)->p)(); }
/* run a class's setup function in the block's state; 1 when it ran to its end */
int pdlang_ext_setup(BLOCK_ARG void (*setup)(void))
{
    struct call k;
    int ok = 0;
    ENTER;
    if (!REFUSED) {
        k.p = (void *)setup;
        K.setup = setup; K.seq = 0;
        ok = run_frame(M_SETUP, -1, do_setup, &k);
        K.setup = 0;
    }
    LEAVE;
    return ok;
}

int pdlang_ext_find_class(const char *name)
{
    int i;
    for (i = 0; i < S.nclasses; i++) if (!strcmp(S.classes[i].name->s_name, name)) return i;
    return -1;
}

/* one letter per let: s signal, c control; the main inlet first. `ins` holds LETS_IN characters (the main inlet, at most
 * the count `lets` of inlet records and the terminator), `outs` LETS_OUT. */
#define LETS_IN ((size_t)S.n.lets + 2)
#define LETS_OUT ((size_t)S.n.lets + 1)
static int lets(inst_t *in, char *ins, char *outs)
{
    t_object *o = (t_object *)in->obj;
    t_inlet *i;
    t_outlet *p;
    int ni = 0, no = 0;
    if (in->cls->firstin) ins[ni++] = in->cls->sigin ? 's' : 'c';
    for (i = o->ob_inlet; i; i = i->next) ins[ni++] = i->from == &s_signal ? 's' : 'c';
    for (p = o->ob_outlet; p; p = p->next) outs[no++] = p->sym == &s_signal ? 's' : 'c';
    ins[ni] = outs[no] = 0;
    return ni + no;
}

static void do_new(void *p)
{
    struct call *k = (struct call *)p;
    t_class *c = &S.classes[k->a];
    /* a box of a creator's name (k->b its index, else -1): the creator's argument types and name, as Pd calls it */
    const unsigned char *types = k->b >= 0 ? CR[k->b]->args : c->newargs;
    t_symbol *name = k->b >= 0 ? gensym(CR[k->b]->name) : c->name;
    arg_t a[MAXPDARG + 1];
    int key;
    t_pd *x;
    if (types[0] == A_GIMME) x = ((t_pd *(*)(t_symbol *, int, t_atom *))c->newm)(name, k->argc, k->argv);
    else if (!marshal(types, k->argc, k->argv, 1, a, &key)) { pd_error(0, "bad arguments for object '%s'", name->s_name); return; }
    else x = call_new((void *)c->newm, key, a);
    k->p = x;
    k->result = 1;
}

/* Do the caller's let kinds `want` match the instance's `got`? A `k` in `want` is a signal inlet (`s`) the caller
 * connects nothing to and whose scalar the runtime supplies (fill_inlets). */
static int lets_match(const char *want, const char *got)
{
    for (; *want && *got; want++, got++)
        if (*want != *got && !(*want == 'k' && *got == 's')) return 0;
    return !*want && !*got;
}
/* For each `k` of `in_lets`, the inlet record whose scalar fills that signal input before each perform: Pd reads an
 * unconnected signal inlet as the constant signal of its scalar (src/m_obj.c at f009fd8d, obj_findsignalscalar, and
 * the dsp_add_scalarcopy of src/d_ugen.c lines 900-910, a copy every block), which the constructor may have set
 * (`pd_float` on the inlet it made); a `k` main inlet is filled from the object's CLASS_MAINSIGNALIN field, the scalar
 * Pd reads there (zeros for a main inlet without one) */
static void fill_inlets(inst_t *in, const char *in_lets)
{
    t_inlet *i = ((t_object *)in->obj)->ob_inlet, **fill = inst_fill(in);
    int p = 0, j = 0;
    if (in->cls->firstin) {
        if (in_lets[0] == 'k') in->fill_main = 1;
        if (in_lets[0] == 's' || in_lets[0] == 'k') j++;
        p = 1;
    }
    for (; i && in_lets[p] && (unsigned)j < S.n.sig; i = i->next, p++)
        if (in_lets[p] == 's' || in_lets[p] == 'k') {
            if (in_lets[p] == 'k') fill[j] = i;
            j++;
        }
}

/* Create an instance of `cls`, a class's name or a creator's (class_addcreator). `in_lets` / `out_lets` (or NULL) are the let kinds the caller compiled against; a difference
 * leaves the instance inert (every later call is a no-op, its outputs are zero) and counts in pdlang_extrt_failed(). A
 * `k` in `in_lets` is a signal inlet the caller connects nothing to: the runtime fills its input with the inlet's scalar. */
int pdlang_ext_new(const char *cls, int argc, t_atom *argv, const char *in_lets, const char *out_lets)
{
    struct call k;
    inst_t *in;
    t_inlet *pi;
    int ci, id, j, cr = -1;
    char ins[LETS_IN], outs[LETS_OUT];
    if (REFUSED) return -1;
    ci = pdlang_ext_find_class(cls);
    if (ci < 0 && cls)
        for (j = 0; j < ncreators && ci < 0; j++)
            if (!strcmp(CR[j]->name, cls)) {
                int i;
                for (i = 0; i < S.nclasses; i++)
                    if (S.classes[i].newm == CR[j]->newm) { ci = i; cr = j; break; }
            }
    /* a class with no constructor (a proxy class) has no box, as Pd makes no creator for it */
    if (ci < 0 || !S.classes[ci].newm || (unsigned)S.ninst >= S.n.inst) {
        say(1, "pdlang: %s: no such class", cls); S.failed++; return -1;
    }
    id = S.ninst++;
    in = &S.insts[id];
    memset(in, 0, sizeof *in);
#ifdef EXTRT_DESCRIBE
    if (id < MAX_INST) table_finds[id] = 0;
#endif
    memset(inst_sig(in), 0, S.n.sig * sizeof(t_signal));
    memset(inst_fill(in), 0, S.n.sig * sizeof(t_inlet *));
    memset(inst_chain(in), 0, S.n.chain_words * sizeof(t_int));
    memset(inst_conn(in), 0, (size_t)S.n.lets + 2);
    in->live = 1;
    k.a = ci; k.b = cr; k.argc = argc; k.argv = argv; k.p = 0; k.result = 0;
    in->cls = &S.classes[ci];   /* so that a refusal before the constructor makes its object names the class */
    if (!run_frame(M_INIT, id, do_new, &k) || !k.result || !k.p) {
        in->live = 0; S.failed++;
        return -1;
    }
    if (k.p != (void *)in->obj) {
        /* the constructor returned an object it made from the heap (pd_new) in place of its first, if it made one */
        if (!heap_has(&S.h, k.p)) {
            in->live = 0; S.failed++;
            return -1;
        }
        in->obj = (t_pd *)k.p; in->cls = *in->obj;
    }
    /* an outlet the constructor made on another of its objects (a proxy's) is not one of the instance's lets */
    for (j = 0; j < S.noutlets; j++)
        if (S.outlets[j].inst == id && S.outlets[j].owner != (t_object *)in->obj) in->refusal = "outlet_new on another object";
    /* a proxy's class word, which every message into its inlet dispatches on, is one of the runtime's classes */
    for (pi = ((t_object *)in->obj)->ob_inlet; pi; pi = pi->next)
        if (is_proxy(pi) && !is_class(*pi->dest)) in->refusal = "inlet_new to an object of no class";
    lets(in, ins, outs);
    if ((in_lets && !lets_match(in_lets, ins)) || (out_lets && strcmp(out_lets, outs)) || in->refusal) {
        say(1, "pdlang: %s: let shape differs from its descriptor (inlets %s, outlets %s)", cls, ins, outs);
        in->inert = 1; S.failed++;
    } else if (in_lets) {
        fill_inlets(in, in_lets);
        strncpy(inst_conn(in), in_lets, (size_t)S.n.lets + 1);
    }
    return id;
}
/* pdlang_ext_new with float creation arguments, so a caller names no t_atom layout. At most 64 are passed on. */
static int new_floats(const char *cls, int n, const double *args, const char *in_lets, const char *out_lets)
{
    t_atom a[64];
    int i;
    if (n < 0) n = 0;
    if (n > 64) n = 64;
    for (i = 0; i < n; i++) SETFLOAT(&a[i], (t_float)args[i]);
    return pdlang_ext_new(cls, n, a, in_lets, out_lets);
}
/* new_floats in the block's state: the entry a compiled patch calls */
int pdlang_ext_new_floats(BLOCK_ARG const char *cls, int n, const double *args, const char *in_lets, const char *out_lets)
{
    int r;
    ENTER;
    r = new_floats(cls, n, args, in_lets, out_lets);
    LEAVE;
    return r;
}
/* pdlang_ext_new with creation atoms of either type, so a caller names no t_atom layout: atom i is the symbol
 * `syms[i]` (interned in the state's table, as Pd's binbuf interns a box's text) when that is not NULL, else the float
 * `args[i]`. At most 64 are passed on. A full symbol table interns the text as gensym does when full (its post, `&s_`). */
static int new_atoms(const char *cls, int n, const double *args, const char *const *syms, const char *in_lets,
    const char *out_lets)
{
    t_atom a[64];
    int i;
    if (n < 0) n = 0;
    if (n > 64) n = 64;
    for (i = 0; i < n; i++) {
        if (syms && syms[i]) SETSYMBOL(&a[i], gensym(syms[i]));
        else SETFLOAT(&a[i], args ? (t_float)args[i] : 0);
    }
    return pdlang_ext_new(cls, n, a, in_lets, out_lets);
}
/* new_atoms in the block's state: the entry a compiled patch calls for a box with a symbol creation atom */
int pdlang_ext_new_atoms(BLOCK_ARG const char *cls, int n, const double *args, const char *const *syms,
    const char *in_lets, const char *out_lets)
{
    int r;
    ENTER;
    r = new_atoms(cls, n, args, syms, in_lets, out_lets);
    LEAVE;
    return r;
}
/* The start of a patch's externals: a fresh runtime at the sample rate, 64-sample blocks, its state in
 * `bytes` at `block`, an address 16 divides, laid out for the counts `n`, for the ctx `key` (its print hook,
 * pdlang_extrt_set_print, gets the posts), and the heap every one of its instances allocates from, `heap_bytes` at
 * `heap`. A ctx module's pdlang_init calls this with its `externals` block, its ctx and its `externals heap` block
 * (none when the boxes allocate nothing), a render-ABI module's pdlang_render with arrays of its own (zero-initialised,
 * 16-aligned) and no ctx; the state's of the size the compiler's mirror of extrt_layout gives for the patch's counts,
 * the counts a constant of the module, the heap's the least the patch's boxes need, the count `heap_bytes`
 * (docs/STATE-ABI.md "C externals as units"). A block shorter than extrt_block_bytes(n) is refused (start_state's post,
 * one count in the refused state's failures, every later call on the block inert). The heap is used from its first
 * address 16 divides, in whole 16-byte units; NULL or 0 bytes is a heap that holds nothing. One that holds less than
 * `heap_bytes` is still used, with one post and one count in pdlang_extrt_failed(): a box whose constructor it cannot
 * hold is not created, and a message that does not fit is dropped. The state stays current after the call. Returns 1
 * when the runtime started on the block, 0 when it was refused. */
int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *key,
    void *heap, size_t heap_bytes)
{
    if (!start_state(block, bytes, n, (t_float)sr, 64, (unsigned char *)heap, heap_bytes, key)) return 0;
    if (S.h.limit < S.n.heap_bytes) {
        say(1, "pdlang: the externals heap is %lu bytes, the patch's boxes need at least %lu", (unsigned long)S.h.limit,
            (unsigned long)S.n.heap_bytes);
        S.failed++;
    }
    return 1;
}

/* ---- the FFT tables -------------------------------------------------------------------------------------------------
 * Pd keeps the work tables of its FFT in globals of src/d_fft_fftsg.c, which grow when a transform larger than any before
 * runs (ooura_init). A ctx keeps them in its heap instead, taken once, before the constructors, for the largest transform
 * its boxes run (pdlang_ext_fft_points), so no transform allocates and two ctxs share nothing. Pd's FFT entry points
 * (externals/src/pd/fft.c) reach them through the current state (pdlang_ext_fft_tables). The tables are one block of the
 * heap: this record (one heap unit), then Ooura's work buffer (`maxn` doubles), its cosine table (`maxn / 2`) and its
 * bit-reversal table (2 + 2^(ilog2(maxn) / 2) ints), as ooura_init sizes them for `maxn` points. The block is zero when
 * taken, so the bit-reversal table's first word is 0 and Ooura's code fills the tables on the first transform, as after
 * ooura_init; Pd's results do not depend on the size the tables were built for. */
struct fft_area { int maxn, posted; };
/* the tables of a state that has none, once a transform has posted that it is past them */
static struct fft_area fft_posted = {0, 1};

/* Pd's ilog2 (src/d_ugen.c:415-424): the floor of log2(n), 0 for n <= 0 */
int ilog2(int n)
{
    int r = -1;
    if (n <= 0) return(0);
    while (n)
    {
        r++;
        n >>= 1;
    }
    return (r);
}

/* The heap bytes the FFT tables of `npoints` points take (pdlang_ext_fft_points): 0 below 4 points, which need none,
 * (size_t)-1 for a size no size_t holds. */
size_t pdlang_ext_fft_bytes(int npoints)
{
    size_t n;
    if (npoints < 4) return 0;
    n = (size_t)1 << ilog2(npoints);
    if (n > ((size_t)-1 - 4 * UNIT) / 16) return (size_t)-1;
    return (UNIT + n * sizeof(double) + n / 2 * sizeof(double) + sizeof(int) * (2 + ((size_t)1 << (ilog2(npoints) / 2)))
        + UNIT - 1) / UNIT * UNIT;
}

/* Take the FFT tables of the block's state from its heap: room for every transform of Pd's FFT entry points of up to
 * `npoints` points in Ooura's count, the size Pd's ooura_init is given (n for a mayer_realfft or mayer_realifft of n
 * points, 2n for a mayer_fft, mayer_ifft or pd_fft of n), rounded down to a power of two. A compiled patch calls it
 * before its constructors, with the largest size of its boxes, and counts pdlang_ext_fft_bytes(npoints) in the heap
 * it needs. Tables as large or larger are kept; smaller ones are replaced. Returns 1; 0 when the block was refused, or
 * when its heap does not hold the tables, which posts once and is a failure of the block (pdlang_extrt_failed): its
 * transforms past the tables it has, if any, then post and do nothing. Below 4 points nothing is taken. */
int pdlang_ext_fft_points(BLOCK_ARG int npoints)
{
    int ok = 0;
    ENTER;
    if (!REFUSED) {
        struct fft_area *was = S.fft == &fft_posted ? 0 : S.fft, *a;
        size_t bytes = pdlang_ext_fft_bytes(npoints);
        if (!bytes || (was && was->maxn >= (1 << ilog2(npoints)))) ok = 1;
        else if (!(a = (struct fft_area *)heap_alloc(bytes, 1))) {
            say(1, "pdlang: the externals heap does not hold the FFT tables of %d points (%lu bytes)", 1 << ilog2(npoints),
                (unsigned long)bytes);
            S.failed++;
        } else {
            if (was) heap_release(was, pdlang_ext_fft_bytes(was->maxn));
            a->maxn = 1 << ilog2(npoints);
            S.fft = a;
            ok = 1;
        }
    }
    LEAVE;
    return ok;
}

/* The current state's FFT tables for a transform of `n` points in Ooura's count, a power of two of at least 4 (Pd's
 * ooura_init, after its rounding): 1 with the three tables set, or 0 when the state has no tables that large, which
 * posts once for the state. */
int pdlang_ext_fft_tables(int n, int **bitrev, double **costab, double **buffer)
{
    struct fft_area *a = S.fft;
    unsigned char *b;
    if (REFUSED) return 0;
    if (!a || a->maxn < n) {
        if (!a || !a->posted)
            say(1, "pdlang: an FFT of %d points is past the externals' FFT tables (%d points): transform skipped", n,
                a ? a->maxn : 0);
        if (!a) S.fft = &fft_posted;
        else if (a != &fft_posted) a->posted = 1;
        return 0;
    }
    b = (unsigned char *)a + UNIT;
    *buffer = (double *)b;
    *costab = (double *)(b + (size_t)a->maxn * sizeof(double));
    *bitrev = (int *)(b + (size_t)a->maxn * sizeof(double) + (size_t)(a->maxn / 2) * sizeof(double));
    return 1;
}

/* The runtime's entry-point ABI version, EXTRT_ABI: a function that does nothing, named `pdlang_extrt_abi_<EXTRT_ABI>`.
 * A compiled patch with externals calls `pdlang_extrt_abi_4` first in pdlang_init, so linking it with a runtime of another
 * version fails (`undefined reference to pdlang_extrt_abi_4`) instead of running entry points or pools that differ from
 * the ones the compiler emitted calls for. The number moves with any change to the signature or meaning of an entry point
 * a compiled patch calls. An entry point removed from the runtime needs no new number: a patch that calls it fails the
 * link naming it, and a patch that does not runs unchanged. In version 2 an instance's heap is the one pdlang_ext_heap
 * gave it right before its pdlang_ext_new (none without that call), and the count `heap_bytes` holds only the heaps a
 * patch keeps in its externals block. In version 3 every entry point a patch calls after the start takes its externals
 * block first, and the start takes the ctx. In version 4 the ctx's instances share one heap, which the start takes, and
 * the count `heap_bytes` is the least of it the patch needs (pdlang_ext_heap is gone). */
#define EXTRT_ABI_NAME_(n) pdlang_extrt_abi_##n
#define EXTRT_ABI_NAME(n) EXTRT_ABI_NAME_(n)
void EXTRT_ABI_NAME(EXTRT_ABI)(void);
void EXTRT_ABI_NAME(EXTRT_ABI)(void) {}
/* The heap of a state, as pdlang_extrt_heap_stats reports it; every field a 32-bit unsigned on each target the
 * runtime is built for, in the order of the host header's pdlang_heap_stats_t. Each count starts at the start. */
struct pdlang_heap_stats {
    unsigned size;    /* bytes the instances allocate from: the heap given, from its first address 16 divides, in whole
                         16-byte units */
    unsigned in_use;  /* bytes allocated now */
    unsigned peak;    /* the most bytes allocated at one time */
    unsigned failed;  /* allocations the heap could not hold */
    unsigned dropped; /* method calls dropped, and undone, because an allocation failed */
};
/* Fill *stats with the heap of the block's state (NULL: the current one) and return 1; a block the runtime refused or
 * never started fills every field with 0 and returns 0. Called between process calls, from the thread that makes
 * them. */
int pdlang_extrt_heap_stats(void *block, struct pdlang_heap_stats *stats)
{
    const struct extrt *s = state_of(block);
    if (!stats) return 0;
    memset(stats, 0, sizeof *stats);
    if (s == &extrt_refused) return 0;
    stats->size = (unsigned)s->h.limit;
    stats->in_use = (unsigned)s->h.used;
    stats->peak = (unsigned)s->heap_peak_used;
    stats->failed = s->heap_refused;
    stats->dropped = s->heap_dropped;
    return 1;
}
/* After pdlang_init: the number of failures of the block's state (NULL: the current one) since its start (a box not
 * created, a let shape that differs, a dsp method refused, a heap that holds less than the patch's boxes need, and,
 * as the patch runs, a box left inert by a call the heap dropped and could not undo), each posted once; 0 when every
 * external box runs. A compiled patch's pdlang_ext_failed(ctx) calls it with the ctx's externals block. */
int pdlang_extrt_failed(void *block) { return state_of(block)->failed; }
/* 1 when instance `inst` (pdlang_init numbers the external boxes from 0 in the order it creates them) of the block's
 * state (NULL: the current one) does nothing: not created, a let shape that differs, its dsp refused, a call the heap
 * dropped and could not undo (lose_inst), or no such instance; its outputs stay zero. A compiled patch's
 * pdlang_ext_inert(ctx, inst) calls it. */
int pdlang_extrt_inert(void *block, int inst)
{
    const struct extrt *s = state_of(block);
    return inst < 0 || inst >= s->ninst || !s->insts[inst].live || s->insts[inst].inert;
}

static t_method find_method(t_class *c, const char *name, struct meth **mp)
{
    int i;
    struct meth *meths = class_meths(c);
    for (i = 0; i < c->nmeth; i++)
        if (!strcmp(meths[i].sel->s_name, name)) { if (mp) *mp = &meths[i]; return meths[i].fn; }
    return 0;
}

static void do_dsp(void *p)
{
    struct call *k = (struct call *)p;
    inst_t *in = &S.insts[k->a];
    t_signal *sig = inst_sig(in), *sp[in->nsig + 1];
    struct meth *m = 0;
    int i;
    for (i = 0; i < in->nsig; i++) sp[i] = &sig[i];
    in->chain_n = 0;
    if (find_method(in->cls, "dsp", &m)) ((void (*)(t_pd *, t_signal **))m->fn)(in->obj, sp);
    inst_chain(in)[in->chain_n++] = (t_int)chain_end;
    k->result = 1;
}
/* prepare the instance's signal vectors (inputs first, then outputs) and run its dsp method; the vectors are kept even
 * for an instance that does not run, whose perform zeroes them (zero_vecs) */
static int dsp_on(int inst, t_sample *const *vecs, int nvecs)
{
    inst_t *in;
    t_signal *sig;
    char ins[LETS_IN], outs[LETS_OUT];
    struct call k;
    int i, nsi = 0, nso = 0;
    if (inst < 0 || inst >= S.ninst || nvecs < 0 || (unsigned)nvecs > S.n.sig) return 0;
    in = &S.insts[inst];
    in->nsig = nvecs; in->vecs = vecs;
    sig = inst_sig(in);
    for (i = 0; i < nvecs; i++) {
        memset(&sig[i], 0, sizeof sig[i]);
        sig[i].s_length = S.blk; sig[i].s_vec = vecs[i]; sig[i].s_sr = S.sr;
        sig[i].s_nchans = 1; sig[i].s_overlap = 1; sig[i].s_refcount = 1;
    }
    if (pdlang_extrt_inert(0, inst)) return 0;
    lets(in, ins, outs);
    for (i = 0; ins[i]; i++) nsi += ins[i] == 's';
    for (i = 0; outs[i]; i++) nso += outs[i] == 's';
    /* the chain's end marker needs one word even when the dsp method adds nothing */
    if (nsi + nso != nvecs || !S.n.chain_words) return 0;
    in->nsigin = nsi; in->nsigout = nso;
    k.a = inst; k.result = 0;
    if (!run_frame(M_INIT, inst, do_dsp, &k) || in->refusal) { in->inert = 1; S.failed++; return 0; }
    return 1;
}
int pdlang_ext_dsp(BLOCK_ARG int inst, t_sample *const *vecs, int nvecs)
{
    int r;
    ENTER;
    r = dsp_on(inst, vecs, nvecs);
    LEAVE;
    return r;
}

static void do_perform(void *p)
{
    inst_t *in = &S.insts[((struct call *)p)->a];
    t_int *w = inst_chain(in);
    while (w) w = ((t_perfroutine)w[0])(w);
}
/* the vectors of an instance whose perform does not run: zero, so are its outputs, which may be its inputs' vectors as
 * Pd hands them out (the compiler's out_vecs); only the instance reads its inputs' vectors */
static void zero_vecs(int inst)
{
    t_signal *sig;
    int i;
    if (inst < 0 || inst >= S.ninst) return;
    sig = inst_sig(&S.insts[inst]);
    for (i = 0; i < S.insts[inst].nsig; i++)
        if (sig[i].s_vec) memset(sig[i].s_vec, 0, (size_t)S.blk * sizeof(t_sample));
}
/* run the perform chain over one block; a call the heap abandoned is not undone: the instance's outputs are zero for
 * that block and it is inert from then on (lose_inst) */
static void perform_on(int inst)
{
    struct call k;
    inst_t *in;
    t_signal *sig;
    t_inlet **fill;
    int i, s;
    if (pdlang_extrt_inert(0, inst) || !S.insts[inst].chain_n) { zero_vecs(inst); return; }
    in = &S.insts[inst];
    k.a = inst;
    sig = inst_sig(in); fill = inst_fill(in);
    if (in->fill_main && in->nsigin) {
        t_float f = in->cls->sigin > 0 ? *(t_float *)((char *)in->obj + in->cls->sigin) : 0;
        for (s = 0; s < S.blk; s++) sig[0].s_vec[s] = f;
    }
    for (i = 0; i < in->nsigin; i++)
        if (fill[i])
            for (s = 0; s < S.blk; s++) sig[i].s_vec[s] = fill[i]->scalar;
    if (!run_frame(M_PERFORM, inst, do_perform, &k)) {
        for (i = in->nsigin; i < in->nsig; i++) memset(sig[i].s_vec, 0, (size_t)S.blk * sizeof(t_sample));
        lose_inst(inst);
    }
}
void pdlang_ext_perform(BLOCK_ARG int inst)
{
    ENTER;
    perform_on(inst);
    LEAVE;
}
/* pdlang_ext_perform with the outlet hook of pdlang_ext_call_f: each outlet call the perform routine makes reaches `outf`
 * at once, in the order it makes them, with the mode M_PERFORM, as Pd's outlet_float runs the downstream inside
 * dsp_tick (src/m_sched.c, sched_tick). The perform routine's posts go where pdlang_ext_perform's go: `outf` is the only
 * hook it sets. Under pdlang_ext_perform such a call reaches only the process hook of pdlang_ext_hooks. */
void pdlang_ext_perform_f(BLOCK_ARG void *ud, pdlang_ext_outf_fn outf, int inst)
{
    pdlang_ext_outf_fn oo;
    pdlang_ext_outa_fn oa;
    void *oud;
    ENTER;
    oo = S.cout; oa = extrt_couta; oud = S.callud;
    S.cout = outf; extrt_couta = 0; S.callud = ud;
    perform_on(inst);
    S.cout = oo; extrt_couta = oa; S.callud = oud;
    LEAVE;
}

/* Run method `m` of `x`'s class (0-4 the fixed slots, 5+i its table entry i) with the call's atoms; 0 when the atoms do not
 * match the method's argument types (posted, nothing run) */
static int call_index(t_pd *x, int m, int argc, t_atom *argv)
{
    int key;
    arg_t a[MAXPDARG + 1];
    switch (m) {
    case S_BANG: call_bang(x); break;
    case S_FLOAT: call_float(x, argc ? atom_getfloat(argv) : 0); break;
    case S_SYMBOL: call_symbol(x, argc && argv->a_type == A_SYMBOL ? argv->a_w.w_symbol : &s_); break;
    case S_LIST: call_list(x, &s_list, argc, argv); break;
    case S_ANY:
        if (argc && argv->a_type == A_SYMBOL) call_any(x, argv->a_w.w_symbol, argc - 1, argv + 1);
        break;
    default: {
        struct meth *mm = &class_meths(*x)[m - 5];
        if (mm->args[0] == A_GIMME) ((void (*)(t_pd *, t_symbol *, int, t_atom *))mm->fn)(x, mm->sel, argc, argv);
        else if (!marshal(mm->args, argc, argv, 0, a, &key)) { pd_error(x, "bad arguments for message '%s'", mm->sel->s_name); return 0; }
        else call_meth((void *)mm->fn, x, key, a);
    }
    }
    return 1;
}
static void do_call(void *p)
{
    struct call *k = (struct call *)p;
    k->result = call_index(S.insts[k->a].obj, k->b, k->argc, k->argv);
}
/* method index of a selector name: 0-4 the fixed slots (bang float symbol list anything), 5+i the table entry i; -1 none */
int pdlang_ext_method_index(int inst, const char *sel)
{
    static const char *const slots[5] = {"bang", "float", "symbol", "list", "anything"};
    int i;
    if (inst < 0 || inst >= S.ninst || !S.insts[inst].live) return -1;
    for (i = 0; i < 5; i++) if (!strcmp(sel, slots[i])) return i;
    for (i = 0; i < S.insts[inst].cls->nmeth; i++) if (!strcmp(class_meths(S.insts[inst].cls)[i].sel->s_name, sel)) return 5 + i;
    return -1;
}
/* The method index of a message into an inlet: PDLANG_EXT_INLET_METHOD + k writes the float `argv[0]` into inlet k (k > 0)
 * of the instance, as a message to a `floatinlet_new` inlet does in Pd (`float` = `*slot = f`, no method runs and nothing
 * is sent out); PDLANG_EXT_INLET_METHOD + ((m + 1) << PDLANG_EXT_PROXY_SHIFT) + k calls method m (numbered as
 * pdlang_ext_method_index numbers a class's) of the proxy inlet k forwards to (`inlet_new(.., proxy, 0, 0)`), with
 * every atom of the call. Inlets count as in the descriptor: the object's own first inlet is 0, and the first inlet of a
 * class with none of its own (CLASS_NOINLET) is its first inlet record. Kept equal to `EXT_INLET_METHOD` in
 * crates/pdlang-control/src/control/queue.rs and `EXT_PROXY_SHIFT` in crates/pdlang-control/src/control/ext_q.rs
 * (docs/STATE-ABI.md). */
#define PDLANG_EXT_INLET_METHOD (1 << 30)
#define PDLANG_EXT_PROXY_SHIFT 8

static void do_send(void *p);
static void do_proxy(void *p);
/* call a method chosen by index; 1 when it ran to its end, 0 when it was abandoned, refused or the instance is inert */
int pdlang_ext_call(int inst, int method, int argc, t_atom *argv)
{
    struct call k;
    if (pdlang_extrt_inert(0, inst) || method < 0) return 0;
    if (method >= PDLANG_EXT_INLET_METHOD) {
        int b = method - PDLANG_EXT_INLET_METHOD, m = (b >> PDLANG_EXT_PROXY_SHIFT) - 1;
        k.a = inst; k.b = b & ((1 << PDLANG_EXT_PROXY_SHIFT) - 1); k.argc = argc; k.argv = argv; k.result = 0;
        if (m >= 0) {                                         /* method m of the proxy of inlet k.b */
            k.p = (void *)(size_t)m;
            return run_method(inst, do_proxy, &k) && k.result;
        }
        if (argc != 1 || argv->a_type != A_FLOAT) return 0;   /* a write into inlet k.b */
        k.sel = &s_float;
        return k.b > 0 && run_method(inst, do_send, &k) && k.result;
    }
    if (method >= 5 + S.insts[inst].cls->nmeth) return 0;
    k.a = inst; k.b = method; k.argc = argc; k.argv = argv; k.result = 0;
    return run_method(inst, do_call, &k) && k.result;
}

/* The most floats one pdlang_ext_call_f carries: its call buffer, on the stack (a call inside an outlet hook nests and reads
 * its caller's frame), holds this many, cyclone's own bound on a list (`PDCYMAXN` of `maximum` and `minimum`). A call with
 * more runs nothing and returns 0: the compiler refuses such a message at build time, so only a hand-written host reaches
 * it, and a silent truncation would run a different message. Kept equal to `EXT_CALL_MAX_FLOATS` in
 * crates/pdlang-control/src/control/ext_q.rs (docs/STATE-ABI.md). */
#define PDLANG_EXT_CALL_MAX 256

/* pdlang_ext_call with float arguments, and the hooks of this one call: `outf` gets each message the method sends out of an
 * outlet (floats only; another shape is dropped with one post), `pr` each post. Both get `ud`. A call inside a hook (the
 * downstream reaching another instance) runs with its own hooks and the caller's are back when it returns. */
static int call_f_on(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int method, int argc, const float *argv)
{
    t_atom a[PDLANG_EXT_CALL_MAX];
    int i, r;
    pdlang_ext_outf_fn oo = S.cout;
    pdlang_ext_outa_fn oa = extrt_couta;
    pdlang_ext_print_fn op = S.cprint;
    void *oud = S.callud;
    if (argc < 0) argc = 0;
    if (argc > PDLANG_EXT_CALL_MAX) return 0;
    for (i = 0; i < argc; i++) SETFLOAT(&a[i], (t_float)argv[i]);
    S.cout = outf; extrt_couta = 0; S.cprint = pr; S.callud = ud;
    r = pdlang_ext_call(inst, method, argc, a);
    S.cout = oo; extrt_couta = oa; S.cprint = op; S.callud = oud;
    return r;
}
int pdlang_ext_call_f(BLOCK_ARG void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int method, int argc,
    const float *argv)
{
    int r;
    ENTER;
    r = call_f_on(ud, outf, pr, inst, method, argc, argv);
    LEAVE;
    return r;
}

/* pdlang_ext_call_f with atoms of either type, as pdlang_ext_new_atoms creates a box: atom i is the symbol `syms[i]`
 * when `syms` and it are not NULL, else the float `argv[i]` (0 with no `argv`). Each symbol is looked up in the state's
 * table at the call (gensym), where Pd interns a message box's names once, when the patch loads: a name already in the
 * table is found there and takes no room, so a module's constant names take one entry each for the life of the state.
 * A full table interns the text as gensym does when full (its post, to this call's print hook, and `&s_`), and the
 * method runs. A call pdlang_ext_call would not run (an inert or unknown instance, a negative method) interns nothing.
 * The bound, the hooks and the result are pdlang_ext_call_f's. One of `outf` and `outa` is the call's outlet hook (the
 * other NULL): pdlang_ext_call_fs passes the float hook, pdlang_ext_call_a the atom hook. */
static int call_atoms_on(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_outa_fn outa, pdlang_ext_print_fn pr, int inst,
    int method, int argc, const float *argv, const char *const *syms)
{
    t_atom a[PDLANG_EXT_CALL_MAX];
    int i, r;
    pdlang_ext_outf_fn oo = S.cout;
    pdlang_ext_outa_fn oa = extrt_couta;
    pdlang_ext_print_fn op = S.cprint;
    void *oud = S.callud;
    if (argc < 0) argc = 0;
    if (argc > PDLANG_EXT_CALL_MAX || pdlang_extrt_inert(0, inst) || method < 0) return 0;
    S.cout = outf; extrt_couta = outa; S.cprint = pr; S.callud = ud;
    for (i = 0; i < argc; i++) {
        if (syms && syms[i]) SETSYMBOL(&a[i], gensym(syms[i]));
        else SETFLOAT(&a[i], argv ? (t_float)argv[i] : 0);
    }
    r = pdlang_ext_call(inst, method, argc, a);
    S.cout = oo; extrt_couta = oa; S.cprint = op; S.callud = oud;
    return r;
}
static int call_fs_on(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int method, int argc,
    const float *argv, const char *const *syms)
{
    return call_atoms_on(ud, outf, 0, pr, inst, method, argc, argv, syms);
}
int pdlang_ext_call_fs(BLOCK_ARG void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int method, int argc,
    const float *argv, const char *const *syms)
{
    int r;
    ENTER;
    r = call_fs_on(ud, outf, pr, inst, method, argc, argv, syms);
    LEAVE;
    return r;
}

/* pdlang_ext_call_fs whose outlet hook is the atom hook: `outa` gets each message the method sends with its selector
 * and its symbol atoms' names (pdlang_ext_outa_fn), so a module can tell `mantissa 0 1` from `list 0 1`. A float call
 * nested inside the hook runs with its own float hook (the four float entries clear this one for their frame). */
int pdlang_ext_call_a(BLOCK_ARG void *ud, pdlang_ext_outa_fn outa, pdlang_ext_print_fn pr, int inst, int method, int argc,
    const float *argv, const char *const *syms)
{
    int r;
    ENTER;
    r = call_atoms_on(ud, 0, outa, pr, inst, method, argc, argv, syms);
    LEAVE;
    return r;
}

static void do_send(void *p)
{
    struct call *k = (struct call *)p;
    inst_t *in = &S.insts[k->a];
    t_object *o = (t_object *)in->obj;
    int n = k->b - (in->cls->firstin ? 1 : 0);
    t_inlet *i = o->ob_inlet;
    if (k->b == 0 && in->cls->firstin) { typed(in->obj, k->sel, k->argc, k->argv); k->result = 1; return; }
    while (i && n-- > 0) i = i->next;
    if (!i) return;
    inlet_recv(i, k->sel, k->argc, k->argv);
    k->result = 1;
}
/* pdlang_ext_call's method `k->p` of the proxy of inlet `k->b`: nothing for an inlet that is no proxy or a method its
 * class lacks */
static void do_proxy(void *p)
{
    struct call *k = (struct call *)p;
    t_object *o = (t_object *)S.insts[k->a].obj;
    int n = k->b, m = (int)(size_t)k->p;
    t_inlet *i = o->ob_inlet;
    if (S.insts[k->a].cls->firstin && !n--) return;
    while (i && n-- > 0) i = i->next;
    if (!i || !is_proxy(i) || m >= 5 + (*i->dest)->nmeth) return;
    k->result = call_index(i->dest, m, k->argc, k->argv);
}
/* a message to inlet `inlet` by selector, with Pd's own dispatch and default rules */
int pdlang_ext_send(int inst, int inlet, const char *sel, int argc, t_atom *argv)
{
    struct call k;
    if (pdlang_extrt_inert(0, inst)) return 0;
    k.a = inst; k.b = inlet; k.argc = argc; k.argv = argv; k.sel = gensym(sel); k.result = 0;
    return run_method(inst, do_send, &k) && k.result;
}

void pdlang_ext_set_time(double ms) { S.systime = ms * TIMEUNITPERMSEC; }
static t_clock *clock_of(int inst, int n)
{
    int i;
    for (i = 0; i < S.nclocks; i++) if (S.clocks[i].used && S.clocks[i].inst == inst && n-- == 0) return &S.clocks[i];
    return 0;
}
/* milliseconds until clock `n` of the instance fires, or -1 when it is not set */
double pdlang_ext_clock_pending(int inst, int n)
{
    t_clock *c = clock_of(inst, n);
    return c && c->settime >= 0 ? (c->settime - S.systime) / TIMEUNITPERMSEC : -1;
}
static void do_clock(void *p)
{
    struct call *k = (struct call *)p;
    t_clock *c = clock_of(k->a, k->b);
    c->settime = -1; c->touched = 0;
    ((void (*)(t_pd *))c->fn)(c->owner);
    k->result = 1;
}
int pdlang_ext_clock_fire(int inst, int n)
{
    struct call k;
    t_clock *c = clock_of(inst, n);
    if (!c || c->settime < 0 || pdlang_extrt_inert(0, inst)) return 0;
    k.a = inst; k.b = n; k.result = 0;
    return run_method(inst, do_clock, &k) && k.result;
}

/* The compiled patch's clock path (docs/DESIGN-externals.md 2.7). The module runs the queue on Pd's logical time and
 * keeps the clock's pending firing as a queue node; the runtime only records what the external did to its clocks. */

/* the logical time clock_delay / clock_set / clock_getlogicaltime read, in Pd time units (the queue's `A` in `perform`, the
 * dispatched node's time in a method) */
void pdlang_ext_set_systime(BLOCK_ARG double units)
{
    ENTER;
    S.systime = units;
    LEAVE;
}

/* What the external did to clock `n` of the instance since the last take, in Pd time units from the runtime's time: -1 nothing,
 * -2 the clock was unset, else the delay until it fires (0 or more). Reading it clears the record; the clock itself
 * stays as the external left it (the module owns the firing). */
static double clock_take_on(int inst, int n)
{
    t_clock *c = clock_of(inst, n);
    if (!c || !c->touched) return -1;
    c->touched = 0;
    if (c->settime < 0) return -2;
    return c->settime - S.systime;
}
double pdlang_ext_clock_take(BLOCK_ARG int inst, int n)
{
    double r;
    ENTER;
    r = clock_take_on(inst, n);
    LEAVE;
    return r;
}

/* Fire clock `n` of the instance (its callback, in method context), with the hooks of pdlang_ext_call_f, or with `outa`
 * those of pdlang_ext_call_a: the hook gets each message the callback sends out of an outlet, `pr` each post. The clock
 * counts as fired whether or not it was set in the runtime's own list: the compiled module's queue decided it is due. */
static int clock_fire_on(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_outa_fn outa, pdlang_ext_print_fn pr, int inst,
                         int n)
{
    int r;
    t_clock *c = clock_of(inst, n);
    pdlang_ext_outf_fn oo = S.cout;
    pdlang_ext_outa_fn oa = extrt_couta;
    pdlang_ext_print_fn op = S.cprint;
    void *oud = S.callud;
    if (!c || pdlang_extrt_inert(0, inst)) return 0;
    c->settime = 0; /* due: pdlang_ext_clock_fire runs a set clock only */
    S.cout = outf; extrt_couta = outa; S.cprint = pr; S.callud = ud;
    r = pdlang_ext_clock_fire(inst, n);
    S.cout = oo; extrt_couta = oa; S.cprint = op; S.callud = oud;
    return r;
}
int pdlang_ext_clock_fire_f(BLOCK_ARG void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int n)
{
    int r;
    ENTER;
    r = clock_fire_on(ud, outf, 0, pr, inst, n);
    LEAVE;
    return r;
}
int pdlang_ext_clock_fire_a(BLOCK_ARG void *ud, pdlang_ext_outa_fn outa, pdlang_ext_print_fn pr, int inst, int n)
{
    int r;
    ENTER;
    r = clock_fire_on(ud, 0, outa, pr, inst, n);
    LEAVE;
    return r;
}
/* fire every clock due at or before `ms`, earliest first (a clock a callback sets for a due time fires too) */
int pdlang_ext_run_clocks(double ms)
{
    int fired = 0;
    for (;;) {
        t_clock *best = 0;
        int i, n = 0, bi = -1;
        double limit = ms * TIMEUNITPERMSEC;
        for (i = 0; i < S.nclocks; i++)
            if (S.clocks[i].used && S.clocks[i].settime >= 0 && S.clocks[i].settime <= limit &&
                (!best || S.clocks[i].settime < best->settime)) best = &S.clocks[i];
        if (!best) return fired;
        for (i = 0; i < S.nclocks; i++) {
            if (!S.clocks[i].used || S.clocks[i].inst != best->inst) continue;
            if (&S.clocks[i] == best) { bi = n; break; }
            n++;
        }
        if (!pdlang_ext_clock_fire(best->inst, bi)) best->settime = -1;
        fired++;
    }
}

/* ---- introspection for the descriptor generator ---------------------------------------------------------------- */
#ifdef EXTRT_DESCRIBE
static int put(char *buf, size_t n, int at, const char *fmt, ...) __attribute__((format(printf, 4, 5)));
static int put(char *buf, size_t n, int at, const char *fmt, ...)
{
    va_list ap;
    int w;
    if (at < 0 || (size_t)at >= n) return -1;
    va_start(ap, fmt);
    w = vsnprintf(buf + at, n - (size_t)at, fmt, ap);
    va_end(ap);
    return w < 0 || (size_t)w >= n - (size_t)at ? -1 : at + w;
}
static const char *atype(int t)
{
    switch (t) {
    case A_FLOAT: return "f"; case A_DEFFLOAT: return "F"; case A_SYMBOL: return "s"; case A_DEFSYM: return "S";
    case A_GIMME: return "g"; case A_CANT: return "!"; default: return "?";
    }
}
static const char *atoken(int t)
{
    switch (t) {
    case A_FLOAT: return "A_FLOAT"; case A_DEFFLOAT: return "A_DEFFLOAT"; case A_SYMBOL: return "A_SYMBOL";
    case A_DEFSYM: return "A_DEFSYM"; case A_GIMME: return "A_GIMME"; default: return "A_?";
    }
}
/* the words of a `methods` line after its key: each fixed slot the class filled, then its table, ` sel(types)` each */
static int put_methods(char *buf, size_t n, int at, const t_class *c)
{
    static const char *const slots[5] = {"bang", "float", "symbol", "list", "anything"};
    int k, j;
    for (k = 0; k < 5; k++)
        if (c->slot[k] && c->slot[k] != (t_method)floatforsignal_marker) at = put(buf, n, at, " %s", slots[k]);
    for (k = 0; k < c->nmeth; k++) {
        const struct meth *m = &class_meths(c)[k];
        if (m->sel == &s_signal) { at = put(buf, n, at, " signal"); continue; }
        at = put(buf, n, at, " %s(", m->sel->s_name);
        for (j = 0; m->args[j]; j++) at = put(buf, n, at, "%s", atype(m->args[j]));
        at = put(buf, n, at, ")");
    }
    return at;
}
/* `key value` lines describing the instance after its constructor and dsp method ran; returns the length or -1 */
int pdlang_ext_describe(int inst, char *buf, size_t n)
{
    inst_t *in;
    t_class *c;
    t_object *o;
    t_inlet *i;
    t_outlet *p;
    int at = 0, k, j;
    if (inst < 0 || inst >= S.ninst || !S.insts[inst].live) return -1;
    in = &S.insts[inst]; c = in->cls; o = (t_object *)in->obj;
    at = put(buf, n, at, "class %s\nsize %lu\ncreation", c->name->s_name, (unsigned long)c->size);
    for (k = 0; c->newargs[k]; k++) at = put(buf, n, at, " %s", atoken(c->newargs[k]));
    if (!k) at = put(buf, n, at, " (none)");
    at = put(buf, n, at, "\ninlets");
    if (c->firstin) at = put(buf, n, at, " %c", c->sigin ? 's' : 'c');
    for (i = o->ob_inlet; i; i = i->next) {
        if (i->from == &s_signal) at = put(buf, n, at, " s");
        else if (!i->from) at = put(buf, n, at, " c");   /* inlet_new(.., 0, 0): every message, as it is */
        else at = put(buf, n, at, " c:%s", (i->to ? i->to : i->from)->s_name);
    }
    at = put(buf, n, at, "\noutlets");
    for (p = o->ob_outlet; p; p = p->next) {
        if (p->sym == &s_signal) at = put(buf, n, at, " s");
        else at = put(buf, n, at, " c:%s", p->sym ? p->sym->s_name : "anything");
    }
    /* the scalar each signal inlet holds after the constructor: `inlet_scalar <inlet> <value>`, inlets counted as in `inlets` */
    for (k = c->firstin ? 1 : 0, i = o->ob_inlet; i; i = i->next, k++)
        if (i->from == &s_signal && i->has_scalar) at = put(buf, n, at, "\ninlet_scalar %d %.9g", k, (double)i->scalar);
    at = put(buf, n, at, "\nmethods");
    at = put_methods(buf, n, at, c);
    /* each proxy inlet (a ` c` of `inlets`): `proxy_class <inlet> <name>` (the name runs to the line's end, it may hold a
     * space) and `proxy_methods <inlet> <methods>`, its class's methods written as `methods` writes the object's */
    for (k = c->firstin ? 1 : 0, i = o->ob_inlet; i; i = i->next, k++)
        if (is_proxy(i) && is_class(*i->dest)) {
            at = put(buf, n, at, "\nproxy_class %d %s\nproxy_methods %d", k, (*i->dest)->name->s_name, k);
            at = put_methods(buf, n, at, *i->dest);
        }
    /* the creators of the class's constructor (class_addcreator): `aliases` those of the class's creation types, `creators
     * other_types` those of other types, each line only when it names one */
    for (j = 0; j < 2; j++) {
        int first = 1;
        for (k = 0; k < ncreators; k++)
            if (CR[k]->newm == c->newm && !strcmp((const char *)CR[k]->args, (const char *)c->newargs) == !j) {
                at = put(buf, n, at, first ? (j ? "\ncreators other_types %s" : "\naliases %s") : " %s", CR[k]->name);
                first = 0;
            }
    }
    at = put(buf, n, at, "\ntable_finds %d", inst < MAX_INST ? table_finds[inst] : 0);
    at = put(buf, n, at, "\nclocks %d\nheap_hi %lu\nheap_peak %lu\nheap_calls %d\nheap_fail %d\n", in->n_clocks,
        (unsigned long)S.heap_hi, (unsigned long)S.heap_peak_used, S.heap_calls, S.heap_fail);
    at = put(buf, n, at, "alloc_perform %d\nemit_perform %d\nsigin %d\nsigout %d\n", in->n_alloc_perform, in->n_emit_perform,
        in->nsigin, in->nsigout);
    if (in->refusal) at = put(buf, n, at, "refusal %s\n", in->refusal);
    return at;
}
#endif
