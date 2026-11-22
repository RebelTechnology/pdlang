/* pdshim.c: the part of Pd's m_pd.h API (Pd 0.56-5, vendored unmodified in externals/include/m_pd.h) that a compiled
 * external calls, implemented over fixed pools. There is no malloc: every table lives in the one `struct shim` below,
 * and getbytes / resizebytes / freebytes are served from its fixed heap. Functions Pd's m_pd.h declares that a class
 * must not use here (GUI, files, threads, named state, malloc, stdio, the wall clock) are deliberately not defined, so a
 * class that calls one fails to resolve it and the descriptor generator names that symbol as its refusal cause.
 *
 * Plain C99: string.h, stdarg.h, setjmp.h, vsnprintf, math.h only.
 * Host entry points are `pdlang_ext_*` (declared in the driver that uses them). Compile with -DPDSHIM_DESCRIBE to add
 * `pdlang_ext_describe`, the introspection the descriptor generator reads.
 *
 * Ported from Pd: the class slots and their default rules (src/m_class.c:298-390), the typed-argument marshalling of
 * pd_typedmess (:1001-1198, in argument order so it is correct for ABIs that pass floats and pointers in one sequence),
 * inlet / outlet records (src/m_obj.c:58-90,547-570), class_domainsignalin (:819-841), the clock list (src/m_sched.c:60-125). */
#include "m_pd.h"
#include <stdarg.h>
#include <string.h>
#include <setjmp.h>

#undef class_addbang
#undef class_addsymbol
#undef class_addlist
#undef class_addanything

#ifndef PDSHIM_HEAP_BYTES
#define PDSHIM_HEAP_BYTES (1 << 16)
#endif
#ifndef PDSHIM_OBJ_BYTES
#define PDSHIM_OBJ_BYTES (1 << 14)
#endif
/* The tables hold one patch: 32 classes, 32 instances and 64 inlets and 64 outlets (MAX_LETS, the inlets `inlet_new` and
 * its kin make and the outlets `outlet_new` makes, each counted alone). 48 classes are lowered (PD_LOWERED_EXTERNALS and
 * PD_LOWERED_CONTROL_EXTERNALS), so one patch cannot hold all of them; the compiler refuses a patch past a table at build
 * time (ext_boxes in crates/pdlang-control/src/control/ext_q.rs), so the run-time refusals below are for a host that
 * builds its own patch. The whole state is `struct shim` below, one global: a class slot is sizeof(t_class) and an
 * instance slot sizeof(inst_t), so these two sizes set how big it is. */
#define MAX_CLASSES 32
#define MAX_METHODS 64
#define MAX_SYMS 256
#define SYM_CHARS 4096
#define MAX_INST 32
#define MAX_LETS 64
#define MAX_SIG 16
#define MAX_CLOCKS 16
#define CHAIN_WORDS 160
#define NPRINT 1000
#define TIMEUNITPERMSEC (32. * 441.)

enum { M_SETUP, M_INIT, M_METHOD, M_PERFORM };

typedef void (*pdlang_ext_print_fn)(void *ud, int level, const char *line);
typedef void (*pdlang_ext_out_fn)(void *ud, int inst, int outlet, int mode, t_symbol *sel, int argc, t_atom *argv);
/* the outlet hook of pdlang_ext_call_f: a message of floats only, so the caller names no t_atom layout */
typedef void (*pdlang_ext_outf_fn)(void *ud, int inst, int outlet, int mode, int argc, const float *argv);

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
    struct meth meth[MAX_METHODS];
    int nmeth;
};
enum { S_BANG, S_FLOAT, S_SYMBOL, S_LIST, S_ANY };
/* `scalar` is the last float a signal inlet received (`has_scalar`): the constant signal Pd reads at an unconnected signal inlet */
struct _inlet { struct _inlet *next; t_object *owner; t_pd *dest; t_symbol *from, *to; t_float *fp; t_symbol **sp; t_float scalar; int has_scalar; };
struct _outlet { struct _outlet *next; t_object *owner; t_symbol *sym; int inst, index; };
/* `touched`: the external set or unset the clock since the host last read it (pdlang_ext_clock_take) */
struct _clock { t_pd *owner; t_method fn; double settime, unit; int inst, used, touched; };

typedef struct {
    t_class *cls; t_pd *obj; int live, inert, posted_full, nsigin, nsigout, nsig, chain_n;
    t_sample *const *vecs; t_signal sig[MAX_SIG]; t_int chain[CHAIN_WORDS];
    int n_alloc_perform, n_emit_perform, n_clocks, posted_shape;
    const char *refusal;
} inst_t;

struct frame { jmp_buf jb; int mode, inst; struct frame *prev; };

static struct shim {
    t_float sr; int blk;
    pdlang_ext_print_fn print; pdlang_ext_out_fn out; void *ud;
    /* the hooks of the running pdlang_ext_call_f (nested calls restore the caller's) */
    pdlang_ext_print_fn cprint; pdlang_ext_outf_fn cout; void *callud;
    double systime;
    /* heap: first-fit free list kept inside the free chunks; offsets are in 16-byte units */
    size_t heap_limit, heap_used, heap_hi, heap_peak_used;
    int heap_calls, heap_fail;
    unsigned free_head; /* offset of the first free chunk + 1, 0 = none */
    unsigned char heap[PDSHIM_HEAP_BYTES] __attribute__((aligned(16)));
    size_t obj_top; unsigned char objpool[PDSHIM_OBJ_BYTES] __attribute__((aligned(16)));
    t_symbol syms[MAX_SYMS]; int nsyms; char symchars[SYM_CHARS]; int nchars;
    t_class classes[MAX_CLASSES]; int nclasses;
    inst_t insts[MAX_INST]; int ninst;
    struct _inlet inlets[MAX_LETS]; int ninlets;
    struct _outlet outlets[MAX_LETS]; int noutlets;
    struct _clock clocks[MAX_CLOCKS]; int nclocks;
    struct frame *frame;
    int failed;
} S;

static void say(int level, const char *fmt, ...) __attribute__((format(printf, 2, 3)));
static void vsay(int level, const char *fmt, va_list ap)
{
    char buf[NPRINT];
    vsnprintf(buf, sizeof buf, fmt, ap);
    if (S.print) S.print(S.ud, level, buf);
    else if (S.cprint) S.cprint(S.callud, level, buf);
}
static void say(int level, const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(level, fmt, ap); va_end(ap); }

void post(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(2, fmt, ap); va_end(ap); }
void pd_post(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(2, fmt, ap); va_end(ap); }
void pd_error(const void *x, const char *fmt, ...) { va_list ap; (void)x; va_start(ap, fmt); vsay(1, fmt, ap); va_end(ap); }
void bug(const char *fmt, ...) { va_list ap; va_start(ap, fmt); vsay(1, fmt, ap); va_end(ap); }
void logpost(const void *x, int level, const char *fmt, ...) { va_list ap; (void)x; va_start(ap, fmt); vsay(level, fmt, ap); va_end(ap); }

/* ---- frames: the call site of every entry point, so a refused allocation can abandon the call -------------------- */
static int run_frame(int mode, int inst, void (*fn)(void *), void *arg)
{
    struct frame f;
    f.mode = mode; f.inst = inst; f.prev = S.frame;
    S.frame = &f;
    if (setjmp(f.jb) == 0) { fn(arg); S.frame = f.prev; return 1; }
    S.frame = f.prev;
    return 0;
}
static inst_t *frame_inst(void) { return S.frame && S.frame->inst >= 0 ? &S.insts[S.frame->inst] : 0; }

/* A refused allocation: post once per instance, then leave the external's call (the instance keeps the state it had
 * before the failing allocation: choice_add allocates first). */
static void *alloc_fail(size_t n, const char *what)
{
    inst_t *in = frame_inst();
    S.heap_fail++;
    if (!S.frame) return 0;
    if (in && !in->posted_full) {
        in->posted_full = 1;
        say(2, "pdlang: %s heap full (%lu bytes requested), %s", in->cls ? in->cls->name->s_name : "?", (unsigned long)n, what);
    }
    longjmp(S.frame->jb, 1);
    return 0;
}

/* ---- the heap ---------------------------------------------------------------------------------------------- */
#define UNIT 16u
struct chunk { unsigned units, next; }; /* next: offset + 1 of the next free chunk in address order, 0 = end */
static struct chunk *chunk_at(unsigned off) { return (struct chunk *)(S.heap + (size_t)off * UNIT); }

static void heap_reset(size_t limit)
{
    if (limit == 0 || limit > PDSHIM_HEAP_BYTES) limit = PDSHIM_HEAP_BYTES;
    S.heap_limit = limit & ~(size_t)(UNIT - 1);
    S.heap_used = S.heap_hi = S.heap_peak_used = 0;
    S.heap_calls = S.heap_fail = 0;
    S.free_head = 0;
    if (S.heap_limit >= UNIT) {
        chunk_at(0)->units = (unsigned)(S.heap_limit / UNIT);
        chunk_at(0)->next = 0;
        S.free_head = 1;
    }
}

static void *heap_alloc(size_t n, int may_fail)
{
    unsigned want, prev = 0, cur;
    size_t bytes;
    inst_t *in = frame_inst();
    S.heap_calls++;
    if (n < 1) n = 1;
    if (n > S.heap_limit) return may_fail ? 0 : alloc_fail(n, S.frame && S.frame->mode == M_METHOD ? "message dropped" : "call abandoned");
    want = (unsigned)((n + UNIT - 1) / UNIT);
    for (cur = S.free_head; cur; prev = cur, cur = chunk_at(cur - 1)->next) {
        struct chunk *c = chunk_at(cur - 1);
        if (c->units < want) continue;
        {
            unsigned off = cur - 1, rest = c->units - want, nxt = c->next, repl;
            if (rest) {
                chunk_at(off + want)->units = rest; chunk_at(off + want)->next = nxt;
                repl = off + want + 1;
            } else repl = nxt;
            if (prev) chunk_at(prev - 1)->next = repl; else S.free_head = repl;
            bytes = (size_t)want * UNIT;
            memset(S.heap + (size_t)off * UNIT, 0, bytes);
            S.heap_used += bytes;
            if (S.heap_used > S.heap_peak_used) S.heap_peak_used = S.heap_used;
            if ((size_t)off * UNIT + bytes > S.heap_hi) S.heap_hi = (size_t)off * UNIT + bytes;
            if (in && S.frame && S.frame->mode == M_PERFORM) in->n_alloc_perform++;
            return S.heap + (size_t)off * UNIT;
        }
    }
    if (may_fail) return 0;
    return alloc_fail(n, S.frame && S.frame->mode == M_METHOD ? "message dropped" :
        S.frame && S.frame->mode == M_PERFORM ? "tick skipped" : "call abandoned");
}

static void heap_free(void *p, size_t n)
{
    unsigned off, units, prev = 0, cur;
    if (!p) return;
    if (n < 1) n = 1;
    units = (unsigned)((n + UNIT - 1) / UNIT);
    off = (unsigned)(((unsigned char *)p - S.heap) / UNIT);
    S.heap_used -= (size_t)units * UNIT;
    for (cur = S.free_head; cur && cur - 1 < off; prev = cur, cur = chunk_at(cur - 1)->next)
        ;
    chunk_at(off)->units = units; chunk_at(off)->next = cur;
    if (prev) chunk_at(prev - 1)->next = off + 1; else S.free_head = off + 1;
    if (cur && off + units == cur - 1) { /* merge with the following chunk */
        chunk_at(off)->units += chunk_at(cur - 1)->units; chunk_at(off)->next = chunk_at(cur - 1)->next;
    }
    if (prev && prev - 1 + chunk_at(prev - 1)->units == off) { /* merge with the preceding chunk */
        chunk_at(prev - 1)->units += chunk_at(off)->units; chunk_at(prev - 1)->next = chunk_at(off)->next;
    }
}

void *getbytes(size_t n) { return heap_alloc(n, 0); }
void *getzbytes(size_t n) { return heap_alloc(n, 0); }
void freebytes(void *p, size_t n) { heap_free(p, n); }
/* Grow the block `p` of `oldn` bytes to `newn` in place when the free chunk right after it is big enough (the new bytes are
 * zero, as every allocation is). A class that adds one element at a time (choice's templates) then holds as many as the
 * heap does, not the half that holding the old block and the new one together would leave. */
static int heap_try_grow(void *p, size_t oldn, size_t newn)
{
    unsigned off, ou, nu, prev = 0, cur, need, rest, nxt, repl;
    struct chunk *c;
    if (!p || oldn < 1 || newn <= oldn) return 0;
    off = (unsigned)(((unsigned char *)p - S.heap) / UNIT);
    ou = (unsigned)((oldn + UNIT - 1) / UNIT);
    nu = (unsigned)((newn + UNIT - 1) / UNIT);
    if (nu == ou) return 1;
    for (cur = S.free_head; cur && cur - 1 < off + ou; prev = cur, cur = chunk_at(cur - 1)->next)
        ;
    if (!cur || cur - 1 != off + ou) return 0;
    c = chunk_at(cur - 1);
    need = nu - ou;
    if (c->units < need) return 0;
    rest = c->units - need; nxt = c->next;
    if (rest) {
        chunk_at(off + nu)->units = rest; chunk_at(off + nu)->next = nxt;
        repl = off + nu + 1;
    } else repl = nxt;
    if (prev) chunk_at(prev - 1)->next = repl; else S.free_head = repl;
    memset(S.heap + (size_t)(off + ou) * UNIT, 0, (size_t)need * UNIT);
    S.heap_used += (size_t)need * UNIT;
    if (S.heap_used > S.heap_peak_used) S.heap_peak_used = S.heap_used;
    if ((size_t)(off + nu) * UNIT > S.heap_hi) S.heap_hi = (size_t)(off + nu) * UNIT;
    return 1;
}
void *resizebytes(void *x, size_t oldn, size_t newn)
{
    void *y;
    if (heap_try_grow(x, oldn, newn)) return x;
    y = heap_alloc(newn, 0);
    if (x) { memcpy(y, x, oldn < newn ? oldn : newn); heap_free(x, oldn); }
    return y;
}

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
    if (S.nsyms == MAX_SYMS || S.nchars + (int)n > SYM_CHARS) {
        say(1, "pdlang: symbol table full, '%s' not interned", s);
        return &s_;
    }
    memcpy(S.symchars + S.nchars, s, n);
    S.syms[S.nsyms].s_name = S.symchars + S.nchars;
    S.nchars += (int)n;
    return &S.syms[S.nsyms++];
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
    if (S.nclasses == MAX_CLASSES) { say(1, "pdlang: class table full"); return 0; }
    c = &S.classes[S.nclasses++];
    memset(c, 0, sizeof *c);
    c->name = name; c->newm = newm; c->freem = freem; c->size = size; c->flags = flags;
    if (!type) type = CLASS_PATCHABLE;
    c->patchable = type == CLASS_PATCHABLE;
    c->firstin = c->patchable && !(flags & CLASS_NOINLET);
    va_start(ap, a1);
    while (t != A_NULL && n < MAXPDARG) { c->newargs[n++] = (unsigned char)t; t = va_arg(ap, t_atomtype); }
    va_end(ap);
    if (t != A_NULL) pd_error(0, "class %s: sorry: only %d creation args allowed", name->s_name, MAXPDARG);
    return c;
}

void class_addbang(t_class *c, t_method fn) { if (c) c->slot[S_BANG] = fn; }
void class_doaddfloat(t_class *c, t_method fn) { if (c) c->slot[S_FLOAT] = fn; }
void class_addsymbol(t_class *c, t_method fn) { if (c) c->slot[S_SYMBOL] = fn; }
void class_addlist(t_class *c, t_method fn) { if (c) c->slot[S_LIST] = fn; }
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
    if (c->nmeth == MAX_METHODS) { say(1, "pdlang: class %s: method table full", c->name->s_name); return; }
    m = &c->meth[c->nmeth++];
    m->sel = sel; m->fn = fn;
    va_start(ap, a1);
    while (t != A_NULL && n < MAXPDARG) { m->args[n++] = (unsigned char)t; t = va_arg(ap, t_atomtype); }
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

t_pd *pd_new(t_class *c)
{
    t_pd *x;
    size_t n = (c->size + UNIT - 1) & ~(size_t)(UNIT - 1);
    inst_t *in = frame_inst();
    if (!in || in->obj) { say(1, "pdlang: pd_new outside a constructor"); return 0; }
    if (S.obj_top + n > PDSHIM_OBJ_BYTES) { alloc_fail(c->size, "call abandoned"); return 0; }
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

static t_inlet *add_inlet(t_object *o, t_pd *dest, t_symbol *from, t_symbol *to)
{
    t_inlet *x, *y;
    if (S.ninlets == MAX_LETS) { alloc_fail(sizeof *x, "call abandoned"); return 0; }
    x = &S.inlets[S.ninlets++];
    x->owner = o; x->dest = dest; x->from = from; x->to = to;
    if (dest != &o->ob_pd) {
        inst_t *in = frame_inst();
        if (in) in->refusal = "inlet_new to another object";
    }
    if ((y = o->ob_inlet)) { while (y->next) y = y->next; y->next = x; } else o->ob_inlet = x;
    return x;
}
t_inlet *inlet_new(t_object *o, t_pd *dest, t_symbol *s1, t_symbol *s2) { return add_inlet(o, dest, s1, s2); }
t_inlet *signalinlet_new(t_object *o, t_float f)
{ (void)f; return add_inlet(o, &o->ob_pd, &s_signal, &s_signal); }
t_inlet *floatinlet_new(t_object *o, t_float *fp)
{ t_inlet *x = add_inlet(o, &o->ob_pd, &s_float, 0); if (x) x->fp = fp; return x; }
t_inlet *symbolinlet_new(t_object *o, t_symbol **sp)
{ t_inlet *x = add_inlet(o, &o->ob_pd, &s_symbol, 0); if (x) x->sp = sp; return x; }
void inlet_free(t_inlet *i) { (void)i; }

t_outlet *outlet_new(t_object *o, t_symbol *s)
{
    t_outlet *x, *y;
    if (S.noutlets == MAX_LETS) { alloc_fail(sizeof *x, "call abandoned"); return 0; }
    x = &S.outlets[S.noutlets++];
    x->owner = o; x->sym = s; x->inst = inst_of(o); x->index = 0;
    if ((y = o->ob_outlet)) { while (y->next) { y = y->next; x->index++; } x->index++; y->next = x; } else o->ob_outlet = x;
    return x;
}
void outlet_free(t_outlet *o) { (void)o; }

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
    if (S.out) S.out(S.ud, o->inst, o->index, S.frame ? S.frame->mode : M_METHOD, sel, argc, argv);
}
void outlet_bang(t_outlet *o) { emit(o, &s_bang, 0, 0); }
void outlet_float(t_outlet *o, t_float f) { t_atom a; SETFLOAT(&a, f); emit(o, &s_float, 1, &a); }
void outlet_symbol(t_outlet *o, t_symbol *s) { t_atom a; SETSYMBOL(&a, s); emit(o, &s_symbol, 1, &a); }
void outlet_list(t_outlet *o, t_symbol *s, int argc, t_atom *argv) { (void)s; emit(o, &s_list, argc, argv); }
void outlet_anything(t_outlet *o, t_symbol *s, int argc, t_atom *argv) { emit(o, s, argc, argv); }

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
    else if (c->patchable) {                                 /* obj_list: element k goes to inlet k */
        t_object *o = (t_object *)x;
        t_inlet *ip = o->ob_inlet;
        t_atom *ap;
        int count;
        if (!argc) { call_any(x, &s_bang, 0, 0); return; }
        for (count = argc - 1, ap = argv + 1; ip && count--; ap++, ip = ip->next)
            inlet_recv(ip, ap->a_type == A_FLOAT ? &s_float : &s_symbol, 1, ap);
        if (argv->a_type == A_FLOAT) call_float(x, argv->a_w.w_float); else call_symbol(x, argv->a_w.w_symbol);
    } else call_any(x, &s_list, argc, argv);
}
/* A t_inlet is not a t_pd here (no class word), but classes pass the inlet they made with inlet_new to pd_float to give a signal
 * inlet its scalar value (`pd_float((t_pd *)x->x_inlet, f)`, the idiom of cyclone's maximum~, scale~, ...): such a call is the
 * inlet receiving the message, as Pd's inlet class does. */
static t_inlet *as_inlet(t_pd *x)
{
    t_inlet *i = (t_inlet *)x;
    return i >= S.inlets && i < S.inlets + MAX_LETS ? i : 0;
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

/* pd_typedmess for an object of a shim class: fixed slots first, then the method table, then the "anything" rule */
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
        struct meth *m = &c->meth[i];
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
    int i;
    if (!in) return;
    if (in->chain_n + n + 1 + 1 > CHAIN_WORDS) { pd_error(0, "pdlang: dsp chain full"); return; }
    in->chain[in->chain_n++] = (t_int)f;
    for (i = 0; i < n; i++) in->chain[in->chain_n++] = vec[i];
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
    int i = inst_of(owner);
    if (S.nclocks == MAX_CLOCKS) { alloc_fail(sizeof *c, "call abandoned"); return 0; }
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
void pdlang_ext_hooks(pdlang_ext_print_fn print, pdlang_ext_out_fn out, void *ud) { S.print = print; S.out = out; S.ud = ud; }

void pdlang_ext_reset(t_float sr, int blocksize, size_t heap_limit)
{
    pdlang_ext_print_fn p = S.print; pdlang_ext_out_fn o = S.out; void *ud = S.ud;
    memset(&S, 0, sizeof S);
    S.print = p; S.out = o; S.ud = ud;
    S.sr = sr; S.blk = blocksize;
    heap_reset(heap_limit);
}

struct call { int a; int b; int argc; t_atom *argv; t_symbol *sel; void *p; int result; };

static void do_setup(void *p) { ((void (*)(void))((struct call *)p)->p)(); }
int pdlang_ext_setup(void (*setup)(void))
{
    struct call k;
    k.p = (void *)setup;
    return run_frame(M_SETUP, -1, do_setup, &k);
}

int pdlang_ext_find_class(const char *name)
{
    int i;
    for (i = 0; i < S.nclasses; i++) if (!strcmp(S.classes[i].name->s_name, name)) return i;
    return -1;
}

/* one letter per let: s signal, c control; the main inlet first */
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
    arg_t a[MAXPDARG + 1];
    int key;
    t_pd *x;
    if (c->newargs[0] == A_GIMME) x = ((t_pd *(*)(t_symbol *, int, t_atom *))c->newm)(c->name, k->argc, k->argv);
    else if (!marshal(c->newargs, k->argc, k->argv, 1, a, &key)) { pd_error(0, "bad arguments for object '%s'", c->name->s_name); return; }
    else x = call_new((void *)c->newm, key, a);
    k->p = x;
    k->result = 1;
}

/* Create an instance. `in_lets` / `out_lets` (or NULL) are the let kinds the caller compiled against; a difference
 * leaves the instance inert (every later call is a no-op, its outputs are zero) and counts in pdlang_ext_failed(). */
int pdlang_ext_new(const char *cls, int argc, t_atom *argv, const char *in_lets, const char *out_lets)
{
    struct call k;
    inst_t *in;
    int ci = pdlang_ext_find_class(cls), id;
    char ins[MAX_LETS + 1], outs[MAX_LETS + 1];
    if (ci < 0 || S.ninst == MAX_INST) { say(1, "pdlang: %s: no such class", cls); S.failed++; return -1; }
    id = S.ninst++;
    in = &S.insts[id];
    memset(in, 0, sizeof *in);
    in->live = 1;
    k.a = ci; k.argc = argc; k.argv = argv; k.p = 0; k.result = 0;
    if (!run_frame(M_INIT, id, do_new, &k) || !k.result || !in->obj || k.p != (void *)in->obj) {
        in->live = 0; S.failed++;
        return -1;
    }
    lets(in, ins, outs);
    if ((in_lets && strcmp(in_lets, ins)) || (out_lets && strcmp(out_lets, outs)) || in->refusal) {
        say(1, "pdlang: %s: let shape differs from its descriptor (inlets %s, outlets %s)", cls, ins, outs);
        in->inert = 1; S.failed++;
    }
    return id;
}
/* pdlang_ext_new with float creation arguments, so a caller names no t_atom layout. At most 64 are passed on. */
int pdlang_ext_new_floats(const char *cls, int n, const double *args, const char *in_lets, const char *out_lets)
{
    t_atom a[64];
    int i;
    if (n < 0) n = 0;
    if (n > 64) n = 64;
    for (i = 0; i < n; i++) SETFLOAT(&a[i], (t_float)args[i]);
    return pdlang_ext_new(cls, n, a, in_lets, out_lets);
}
/* the start of a patch's externals: a fresh shim at the ctx's sample rate, 64-sample blocks, the whole heap. A
 * compiled patch calls this, not pdlang_ext_reset, so its IR names neither float nor size_t of the target. */
void pdlang_ext_start(double sr) { pdlang_ext_reset((t_float)sr, 64, 0); }
/* the heap of a patch whose externals allocate when a message arrives: `bytes` is the sum of its instances' descriptor
 * `heap_ctor` and `heap_msg`. Called right after pdlang_ext_start, before any class is set up. */
void pdlang_ext_set_heap(unsigned bytes) { heap_reset((size_t)bytes); }
int pdlang_ext_failed(void) { return S.failed; }
int pdlang_ext_inert(int inst) { return inst < 0 || inst >= S.ninst || !S.insts[inst].live || S.insts[inst].inert; }

static t_method find_method(t_class *c, const char *name, struct meth **mp)
{
    int i;
    for (i = 0; i < c->nmeth; i++)
        if (!strcmp(c->meth[i].sel->s_name, name)) { if (mp) *mp = &c->meth[i]; return c->meth[i].fn; }
    return 0;
}

static void do_dsp(void *p)
{
    struct call *k = (struct call *)p;
    inst_t *in = &S.insts[k->a];
    t_signal *sp[MAX_SIG];
    struct meth *m = 0;
    int i;
    for (i = 0; i < in->nsig; i++) sp[i] = &in->sig[i];
    in->chain_n = 0;
    if (find_method(in->cls, "dsp", &m)) ((void (*)(t_pd *, t_signal **))m->fn)(in->obj, sp);
    in->chain[in->chain_n++] = (t_int)chain_end;
    k->result = 1;
}
/* prepare the instance's signal vectors (inputs first, then outputs) and run its dsp method */
int pdlang_ext_dsp(int inst, t_sample *const *vecs, int nvecs)
{
    inst_t *in;
    char ins[MAX_LETS + 1], outs[MAX_LETS + 1];
    struct call k;
    int i, nsi = 0, nso = 0;
    if (pdlang_ext_inert(inst)) return 0;
    in = &S.insts[inst];
    lets(in, ins, outs);
    for (i = 0; ins[i]; i++) nsi += ins[i] == 's';
    for (i = 0; outs[i]; i++) nso += outs[i] == 's';
    if (nsi + nso != nvecs || nvecs > MAX_SIG) return 0;
    in->nsigin = nsi; in->nsigout = nso; in->nsig = nvecs; in->vecs = vecs;
    for (i = 0; i < nvecs; i++) {
        memset(&in->sig[i], 0, sizeof in->sig[i]);
        in->sig[i].s_length = S.blk; in->sig[i].s_vec = vecs[i]; in->sig[i].s_sr = S.sr;
        in->sig[i].s_nchans = 1; in->sig[i].s_overlap = 1; in->sig[i].s_refcount = 1;
    }
    k.a = inst; k.result = 0;
    if (!run_frame(M_INIT, inst, do_dsp, &k) || in->refusal) { in->inert = 1; S.failed++; return 0; }
    return 1;
}

static void do_perform(void *p)
{
    inst_t *in = &S.insts[((struct call *)p)->a];
    t_int *w = in->chain;
    while (w) w = ((t_perfroutine)w[0])(w);
}
/* run the perform chain over one block; a call the heap abandoned leaves the instance's outputs zero for that block */
void pdlang_ext_perform(int inst)
{
    struct call k;
    inst_t *in;
    int i;
    if (pdlang_ext_inert(inst)) return;
    in = &S.insts[inst];
    k.a = inst;
    if (!in->chain_n) return;
    if (!run_frame(M_PERFORM, inst, do_perform, &k))
        for (i = in->nsigin; i < in->nsig; i++) memset(in->sig[i].s_vec, 0, (size_t)S.blk * sizeof(t_sample));
}

static void do_call(void *p)
{
    struct call *k = (struct call *)p;
    inst_t *in = &S.insts[k->a];
    t_pd *x = in->obj;
    int m = k->b, key;
    arg_t a[MAXPDARG + 1];
    switch (m) {
    case S_BANG: call_bang(x); break;
    case S_FLOAT: call_float(x, k->argc ? atom_getfloat(k->argv) : 0); break;
    case S_SYMBOL: call_symbol(x, k->argc && k->argv->a_type == A_SYMBOL ? k->argv->a_w.w_symbol : &s_); break;
    case S_LIST: call_list(x, &s_list, k->argc, k->argv); break;
    case S_ANY:
        if (k->argc && k->argv->a_type == A_SYMBOL) call_any(x, k->argv->a_w.w_symbol, k->argc - 1, k->argv + 1);
        break;
    default: {
        struct meth *mm = &in->cls->meth[m - 5];
        if (mm->args[0] == A_GIMME) ((void (*)(t_pd *, t_symbol *, int, t_atom *))mm->fn)(x, mm->sel, k->argc, k->argv);
        else if (!marshal(mm->args, k->argc, k->argv, 0, a, &key)) { pd_error(x, "bad arguments for message '%s'", mm->sel->s_name); return; }
        else call_meth((void *)mm->fn, x, key, a);
    }
    }
    k->result = 1;
}
/* method index of a selector name: 0-4 the fixed slots (bang float symbol list anything), 5+i the table entry i; -1 none */
int pdlang_ext_method_index(int inst, const char *sel)
{
    static const char *const slots[5] = {"bang", "float", "symbol", "list", "anything"};
    int i;
    if (inst < 0 || inst >= S.ninst || !S.insts[inst].live) return -1;
    for (i = 0; i < 5; i++) if (!strcmp(sel, slots[i])) return i;
    for (i = 0; i < S.insts[inst].cls->nmeth; i++) if (!strcmp(S.insts[inst].cls->meth[i].sel->s_name, sel)) return 5 + i;
    return -1;
}
/* The method index of a write into an inlet: PDLANG_EXT_INLET_METHOD + k writes the float `argv[0]` into inlet k of the
 * instance, as a message to a `floatinlet_new` inlet does in Pd (`float` = `*slot = f`, no method runs and nothing is
 * sent out). Inlets count as in the descriptor: the object's own first inlet is 0. Kept equal to `EXT_INLET_METHOD` in
 * crates/pdlang-control/src/control/queue.rs (docs/STATE-ABI.md). */
#define PDLANG_EXT_INLET_METHOD (1 << 30)

static void do_send(void *p);
/* call a method chosen by index; 1 when it ran to its end, 0 when it was abandoned, refused or the instance is inert */
int pdlang_ext_call(int inst, int method, int argc, t_atom *argv)
{
    struct call k;
    if (pdlang_ext_inert(inst) || method < 0) return 0;
    if (method >= PDLANG_EXT_INLET_METHOD) {                  /* a write into inlet `method - PDLANG_EXT_INLET_METHOD` */
        if (argc != 1 || argv->a_type != A_FLOAT) return 0;
        k.a = inst; k.b = method - PDLANG_EXT_INLET_METHOD; k.argc = argc; k.argv = argv; k.sel = &s_float; k.result = 0;
        return k.b > 0 && run_frame(M_METHOD, inst, do_send, &k) && k.result;
    }
    if (method >= 5 + S.insts[inst].cls->nmeth) return 0;
    k.a = inst; k.b = method; k.argc = argc; k.argv = argv; k.result = 0;
    return run_frame(M_METHOD, inst, do_call, &k) && k.result;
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
int pdlang_ext_call_f(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int method, int argc, const float *argv)
{
    t_atom a[PDLANG_EXT_CALL_MAX];
    int i, r;
    pdlang_ext_outf_fn oo = S.cout;
    pdlang_ext_print_fn op = S.cprint;
    void *oud = S.callud;
    if (argc < 0) argc = 0;
    if (argc > PDLANG_EXT_CALL_MAX) return 0;
    for (i = 0; i < argc; i++) SETFLOAT(&a[i], (t_float)argv[i]);
    S.cout = outf; S.cprint = pr; S.callud = ud;
    r = pdlang_ext_call(inst, method, argc, a);
    S.cout = oo; S.cprint = op; S.callud = oud;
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
/* a message to inlet `inlet` by selector, with Pd's own dispatch and default rules */
int pdlang_ext_send(int inst, int inlet, const char *sel, int argc, t_atom *argv)
{
    struct call k;
    if (pdlang_ext_inert(inst)) return 0;
    k.a = inst; k.b = inlet; k.argc = argc; k.argv = argv; k.sel = gensym(sel); k.result = 0;
    return run_frame(M_METHOD, inst, do_send, &k) && k.result;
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
    if (!c || c->settime < 0 || pdlang_ext_inert(inst)) return 0;
    k.a = inst; k.b = n; k.result = 0;
    return run_frame(M_METHOD, inst, do_clock, &k) && k.result;
}

/* The compiled patch's clock path (docs/DESIGN-externals.md 2.7). The module runs the queue on Pd's logical time and
 * keeps the clock's pending firing as a queue node; the shim only records what the external did to its clocks. */

/* the logical time clock_delay / clock_set / clock_getlogicaltime read, in Pd time units (the queue's `A` in `perform`, the
 * dispatched node's time in a method) */
void pdlang_ext_set_systime(double units) { S.systime = units; }

/* What the external did to clock `n` of the instance since the last take, in Pd time units from the shim's time: -1 nothing,
 * -2 the clock was unset, else the delay until it fires (0 or more). Reading it clears the record; the clock itself
 * stays as the external left it (the module owns the firing). */
double pdlang_ext_clock_take(int inst, int n)
{
    t_clock *c = clock_of(inst, n);
    if (!c || !c->touched) return -1;
    c->touched = 0;
    if (c->settime < 0) return -2;
    return c->settime - S.systime;
}

/* Fire clock `n` of the instance (its callback, in method context), with the hooks of pdlang_ext_call_f: `outf` gets each
 * message the callback sends out of an outlet, `pr` each post. The clock counts as fired whether or not it was set in the
 * shim's own list: the compiled module's queue decided it is due. */
int pdlang_ext_clock_fire_f(void *ud, pdlang_ext_outf_fn outf, pdlang_ext_print_fn pr, int inst, int n)
{
    int r;
    t_clock *c = clock_of(inst, n);
    pdlang_ext_outf_fn oo = S.cout;
    pdlang_ext_print_fn op = S.cprint;
    void *oud = S.callud;
    if (!c || pdlang_ext_inert(inst)) return 0;
    c->settime = 0; /* due: pdlang_ext_clock_fire runs a set clock only */
    S.cout = outf; S.cprint = pr; S.callud = ud;
    r = pdlang_ext_clock_fire(inst, n);
    S.cout = oo; S.cprint = op; S.callud = oud;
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
#ifdef PDSHIM_DESCRIBE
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
/* `key value` lines describing the instance after its constructor and dsp method ran; returns the length or -1 */
int pdlang_ext_describe(int inst, char *buf, size_t n)
{
    static const char *const slots[5] = {"bang", "float", "symbol", "list", "anything"};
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
    for (k = 0; k < 5; k++)
        if (c->slot[k] && c->slot[k] != (t_method)floatforsignal_marker) at = put(buf, n, at, " %s", slots[k]);
    for (k = 0; k < c->nmeth; k++) {
        if (c->meth[k].sel == &s_signal) { at = put(buf, n, at, " signal"); continue; }
        at = put(buf, n, at, " %s(", c->meth[k].sel->s_name);
        for (j = 0; c->meth[k].args[j]; j++) at = put(buf, n, at, "%s", atype(c->meth[k].args[j]));
        at = put(buf, n, at, ")");
    }
    at = put(buf, n, at, "\nclocks %d\nheap_hi %lu\nheap_peak %lu\nheap_calls %d\nheap_fail %d\n", in->n_clocks,
        (unsigned long)S.heap_hi, (unsigned long)S.heap_peak_used, S.heap_calls, S.heap_fail);
    at = put(buf, n, at, "alloc_perform %d\nemit_perform %d\nsigin %d\nsigout %d\n", in->n_alloc_perform, in->n_emit_perform,
        in->nsigin, in->nsigout);
    if (in->refusal) at = put(buf, n, at, "refusal %s\n", in->refusal);
    return at;
}
#endif
