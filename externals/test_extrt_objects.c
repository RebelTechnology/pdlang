/* test_extrt_objects.c: the externals runtime's objects past a constructor's first, its inlets of every message and its
 * libc allocator, on synthetic classes.
 *
 *   cc -std=c99 -O1 -I externals/include -o test_extrt_objects externals/test_extrt_objects.c -lm && ./test_extrt_objects
 *
 * The file includes extrt.c (with EXTRT_DESCRIBE), so the runtime's own state and `pdlang_ext_describe` are the code the
 * library and the descriptor generator are built from. It checks:
 *  - a constructor that makes a second object of its class and returns it in place of the first (ELSE's listspread):
 *    the instance is the returned object with the outlets it made, not inert, and the second object is on the heap;
 *  - a constructor that makes a proxy (pd_new of a second class) and an inlet to it with `inlet_new(.., 0, 0)` (ELSE's
 *    selector): described with that inlet as `c`, its `proxy_class` and `proxy_methods`, no refusal, and a message
 *    through the inlet reaches the proxy's method as it was sent; an inlet to a proxy the instance does not own (a static
 *    one) is refused as `inlet_new to another object`; an outlet made on the proxy is refused as
 *    `outlet_new on another object`; pd_new outside a constructor is still refused;
 *  - malloc / calloc / realloc / free as the runtime's pdlang_ext_* (the library compiles a class with -Dmalloc=...):
 *    each block from the heap, zeroed, its contents kept by realloc, the heap back to empty after free; a second free,
 *    and a realloc of a block getbytes made, refused with a post and the heap untouched;
 *  - the signal connections a class asks of g_canvas.h's linetraverser (ELSE's and cyclone's magic): each instance's
 *    `s` inlets of the kinds pdlang_ext_new got, none without kinds; m_imp.h's obj_findsignalscalar (the main inlet's
 *    float field, each signal inlet's scalar, signalinlet_new's value), and a float written into an unconnected signal
 *    inlet reaching that scalar, taken once by perform and set back to NaN;
 *  - m_pd.h's obj_list, from a class's list method (ELSE's pluck~) and as the list rule of a class with none: an empty
 *    list a bang, one atom a float into the main inlet, more atoms than inlets each into its inlet and the rest dropped;
 *  - pdlang_ext_perform_f, on a class whose perform routine calls outlet_float (ELSE's adsr~): each call reaches the
 *    hook it is given at once and in order, with its outlet, the mode M_PERFORM and its float; under pdlang_ext_perform
 *    the same calls reach only the process hook of pdlang_ext_hooks;
 *  - a method call before pdlang_ext_dsp, as a compiled queue plan makes its load-time messages (Pd runs the
 *    loadbangs before it starts DSP): the call runs, a perform before the dsp runs nothing and writes no vector, and
 *    the dsp method then reads the value the message set (Pd's fiddle~ sizes its bins from `npoints` there);
 *  - class_addcreator (Pd's fiddle~ adds `fiddle`): a setup run at two starts records each creator once, a box of a
 *    creator's name is an instance of the class whose constructor it names, marshalled by the creator's own types, and
 *    the description names the creators of the class's types as `aliases`, the others as `creators other_types`.
 * Exit status 0 when every check holds. */
#define EXTRT_DESCRIBE 1
#include <stdio.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include "extrt/extrt.c"

static int checks, fails;

/* A fresh runtime on a block of the host's, as a compiled patch's pdlang_init starts it: extrt_block_bytes of the
 * introspection build's default counts, at an address 16 divides, with a heap of the counts' `heap_bytes` placed apart,
 * the same block and heap at every start. The checks below read the one heap, `S.h`. */
static void start(void)
{
    static unsigned char *block, *heap;
    size_t bytes = extrt_block_bytes(&extrt_defaults);
    if (!block) {
        unsigned char *p = (unsigned char *)malloc(bytes + 15), *h = (unsigned char *)malloc(extrt_defaults.heap_bytes + 15);
        if (!p || !h) { printf("FAIL: no memory for a block of %lu bytes and its heap\n", (unsigned long)bytes); exit(1); }
        block = (unsigned char *)(((uintptr_t)p + 15) & ~(uintptr_t)15);
        heap = (unsigned char *)(((uintptr_t)h + 15) & ~(uintptr_t)15);
    }
    if (!pdlang_ext_start_block(block, bytes, &extrt_defaults, 48000, 0, heap, extrt_defaults.heap_bytes)) {
        printf("FAIL: the runtime refused its block\n");
        exit(1);
    }
}
static char lines[8][256];
static int nlines;
static void hook(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    if (nlines < 8) { strncpy(lines[nlines], line, 255); lines[nlines][255] = 0; }
    nlines++;
}
static void check(int ok, const char *what)
{
    checks++;
    if (!ok) { fails++; printf("FAIL: %s (posts %d, first \"%s\")\n", what, nlines, nlines ? lines[0] : ""); }
    else printf("ok: %s\n", what);
}
static char desc[4096];
static int has(const char *line) { return strstr(desc, line) != 0; }

/* ---- a constructor that returns a second object of its class ---- */
typedef struct { t_object x_obj; int x_n; } t_twice;
static t_class *twice_class;
static void *twice_new(void)
{
    t_twice *x = (t_twice *)pd_new(twice_class);
    x = (t_twice *)pd_new(twice_class);
    x->x_n = 2;
    outlet_new(&x->x_obj, &s_anything);
    outlet_new(&x->x_obj, &s_anything);
    return x;
}
static void twice_list(t_twice *x, t_symbol *s, int ac, t_atom *av) { (void)x; (void)s; (void)ac; (void)av; }
static void twice_setup(void)
{
    twice_class = class_new(gensym("twice"), (t_newmethod)twice_new, 0, sizeof(t_twice), 0, 0);
    class_addlist(twice_class, (t_method)twice_list);
}

/* ---- a proxy inlet of every message, and an outlet on a proxy ---- */
typedef struct { t_pd p_pd; t_symbol *p_sel; int p_argc; t_float p_f; } t_prox;
typedef struct { t_object x_obj; t_prox *x_p; } t_withprox;
static t_class *prox_class, *withprox_class, *proxout_class, *statprox_class;
static t_prox statprox;
static void prox_anything(t_prox *p, t_symbol *s, int ac, t_atom *av)
{
    p->p_sel = s; p->p_argc = ac; p->p_f = ac ? atom_getfloat(av) : 0;
}
static void *withprox_new(void)
{
    t_withprox *x = (t_withprox *)pd_new(withprox_class);
    x->x_p = (t_prox *)pd_new(prox_class);
    inlet_new(&x->x_obj, &x->x_p->p_pd, 0, 0);
    outlet_new(&x->x_obj, &s_float);
    return x;
}
static void *proxout_new(void)
{
    t_withprox *x = (t_withprox *)pd_new(proxout_class);
    t_object *o = (t_object *)pd_new(withprox_class);   /* an object of a patchable class, used only for its outlet */
    outlet_new(o, &s_float);
    return x;
}
static void *statprox_new(void)
{
    t_withprox *x = (t_withprox *)pd_new(statprox_class);
    statprox.p_pd = prox_class;
    inlet_new(&x->x_obj, &statprox.p_pd, 0, 0);
    return x;
}
static void withprox_bang(t_withprox *x) { (void)pd_new(prox_class); (void)x; }
static void prox_setup(void)
{
    prox_class = class_new(gensym("withprox proxy"), 0, 0, sizeof(t_prox), CLASS_PD, 0);
    class_addanything(prox_class, (t_method)prox_anything);
    withprox_class = class_new(gensym("withprox"), (t_newmethod)withprox_new, 0, sizeof(t_withprox), 0, 0);
    class_addbang(withprox_class, (t_method)withprox_bang);
    proxout_class = class_new(gensym("proxout"), (t_newmethod)proxout_new, 0, sizeof(t_withprox), 0, 0);
    statprox_class = class_new(gensym("statprox"), (t_newmethod)statprox_new, 0, sizeof(t_withprox), 0, 0);
}

/* ---- a class that asks which of its signal inlets are connected and reads an unconnected one's scalar ---- */
/* Three signal inlets: the main one (CLASS_MAINSIGNALIN), one of inlet_new and one of signalinlet_new with the scalar 5.
 * Its dsp method asks the connection of each inlet as ELSE's and cyclone's magic does (g_canvas.h's linetraverser, a
 * signal outlet into this object's inlet `inno`); perform, while inlet 1 is unconnected, takes its scalar once it is
 * not NaN and sets it back to NaN, as ELSE's sine~ takes a phase reset. */
typedef struct { t_object x_obj; t_float x_f; t_float *x_s1; int x_conn[3]; int x_took; t_float x_got, x_in1; } t_magic;
static t_class *magic_class;
static int magic_connected(t_object *x, int inno)
{
    t_linetraverser t;
    linetraverser_start(&t, canvas_getcurrent());
    while (linetraverser_next(&t))
        if (t.tr_ob2 == x && t.tr_inno == inno && outlet_getsymbol(t.tr_outlet) == &s_signal) return 1;
    return 0;
}
static int magic_isnan(t_float f) { return f != f; }
static t_int *magic_perform(t_int *w)
{
    t_magic *x = (t_magic *)w[1];
    t_sample *in1 = (t_sample *)w[2];
    x->x_in1 = in1[0];
    if (!x->x_conn[1] && !magic_isnan(*x->x_s1)) { x->x_took++; x->x_got = *x->x_s1; *x->x_s1 = (t_float)NAN; }
    return w + 3;
}
static void magic_dsp(t_magic *x, t_signal **sp)
{
    int i;
    for (i = 0; i < 3; i++) x->x_conn[i] = magic_connected(&x->x_obj, i);
    dsp_add(magic_perform, 2, x, sp[1]->s_vec);
}
static void *magic_new(void)
{
    t_magic *x = (t_magic *)pd_new(magic_class);
    inlet_new(&x->x_obj, &x->x_obj.ob_pd, &s_signal, &s_signal);
    signalinlet_new(&x->x_obj, 5);
    outlet_new(&x->x_obj, &s_signal);
    x->x_s1 = obj_findsignalscalar(&x->x_obj, 1);
    *x->x_s1 = (t_float)NAN;
    return x;
}
static void magic_setup(void)
{
    magic_class = class_new(gensym("magic~"), (t_newmethod)magic_new, 0, sizeof(t_magic), 0, 0);
    CLASS_MAINSIGNALIN(magic_class, t_magic, x_f);
    class_addmethod(magic_class, (t_method)magic_dsp, gensym("dsp"), A_CANT, 0);
}

/* ---- a class whose list method hands its list to obj_list (ELSE's pluck~), and one with no list method ---- */
/* A float inlet and a symbol inlet after the main one; the main inlet's float and bang methods count what reaches them. */
typedef struct { t_object x_obj; t_float x_f, x_a; t_symbol *x_s; int x_floats, x_bangs, x_lists; } t_olist;
static t_class *olist_class, *olist2_class;
static void olist_float(t_olist *x, t_float f) { x->x_f = f; x->x_floats++; }
static void olist_bang(t_olist *x) { x->x_bangs++; }
static void olist_list(t_olist *x, t_symbol *s, int ac, t_atom *av) { x->x_lists++; obj_list(&x->x_obj, s, ac, av); }
static void *olist_new_of(t_class *c)
{
    t_olist *x = (t_olist *)pd_new(c);
    floatinlet_new(&x->x_obj, &x->x_a);
    symbolinlet_new(&x->x_obj, &x->x_s);
    x->x_s = &s_;
    return x;
}
static void *olist_new(void) { return olist_new_of(olist_class); }
static void *olist2_new(void) { return olist_new_of(olist2_class); }
static void olist_setup(void)
{
    olist_class = class_new(gensym("olist"), (t_newmethod)olist_new, 0, sizeof(t_olist), 0, 0);
    class_addfloat(olist_class, (t_method)olist_float);
    class_addbang(olist_class, (t_method)olist_bang);
    class_addlist(olist_class, (t_method)olist_list);
    olist2_class = class_new(gensym("olist2"), (t_newmethod)olist2_new, 0, sizeof(t_olist), 0, 0);
    class_addfloat(olist2_class, (t_method)olist_float);
}

/* ---- a class whose perform routine sends out of its outlets (ELSE's adsr~ status outlet) ---- */
/* A signal outlet and two float outlets; perform sends the block count out of outlet 1, then its negation out of
 * outlet 2, while `x_on` is set. */
typedef struct { t_object x_obj; t_float x_f; int x_on, x_n; t_outlet *x_o1, *x_o2; } t_pfout;
static t_class *pfout_class;
static t_int *pfout_perform(t_int *w)
{
    t_pfout *x = (t_pfout *)w[1];
    x->x_n++;
    if (x->x_on) { outlet_float(x->x_o1, (t_float)x->x_n); outlet_float(x->x_o2, (t_float)-x->x_n); }
    return w + 2;
}
static void pfout_dsp(t_pfout *x, t_signal **sp) { (void)sp; dsp_add(pfout_perform, 1, x); }
static void *pfout_new(void)
{
    t_pfout *x = (t_pfout *)pd_new(pfout_class);
    outlet_new(&x->x_obj, &s_signal);
    x->x_o1 = outlet_new(&x->x_obj, &s_float);
    x->x_o2 = outlet_new(&x->x_obj, &s_float);
    return x;
}
static void pfout_setup(void)
{
    pfout_class = class_new(gensym("pfout~"), (t_newmethod)pfout_new, 0, sizeof(t_pfout), 0, 0);
    CLASS_MAINSIGNALIN(pfout_class, t_pfout, x_f);
    class_addmethod(pfout_class, (t_method)pfout_dsp, gensym("dsp"), A_CANT, 0);
}
/* What the outlet hooks got: per message its instance, outlet, mode and first float. */
static int got[8][4], ngot, nout;
static void got_f(void *ud, int inst, int outlet, int mode, int argc, const float *argv)
{
    (void)ud;
    if (ngot < 8) { got[ngot][0] = inst; got[ngot][1] = outlet; got[ngot][2] = mode; got[ngot][3] = argc ? (int)argv[0] : 0; }
    ngot++;
}
static void got_out(void *ud, int inst, int outlet, int mode, t_symbol *sel, int argc, t_atom *argv)
{
    (void)ud; (void)inst; (void)outlet; (void)mode; (void)sel; (void)argc; (void)argv;
    nout++;
}

/* ---- a class whose dsp method reads what a message set (Pd's fiddle~ sizes its bins from `npoints` in dsp) ---- */
/* `hop n` sets x_hop; dsp copies it into x_dsphop, and perform writes x_dsphop to its signal outlet. */
typedef struct { t_object x_obj; t_float x_f; int x_hop, x_dsphop, x_dsps; } t_hop;
static t_class *hop_class;
static t_int *hop_perform(t_int *w)
{
    t_hop *x = (t_hop *)w[1];
    t_sample *out = (t_sample *)w[2];
    int i;
    for (i = 0; i < 64; i++) out[i] = (t_sample)x->x_dsphop;
    return w + 3;
}
static void hop_dsp(t_hop *x, t_signal **sp) { x->x_dsphop = x->x_hop; x->x_dsps++; dsp_add(hop_perform, 2, x, sp[1]->s_vec); }
static void hop_hop(t_hop *x, t_floatarg f) { x->x_hop = (int)f; }
static void *hop_new(void)
{
    t_hop *x = (t_hop *)pd_new(hop_class);
    x->x_hop = 512;
    outlet_new(&x->x_obj, &s_signal);
    return x;
}
static void hop_setup(void)
{
    hop_class = class_new(gensym("hop~"), (t_newmethod)hop_new, 0, sizeof(t_hop), 0, 0);
    CLASS_MAINSIGNALIN(hop_class, t_hop, x_f);
    class_addmethod(hop_class, (t_method)hop_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(hop_class, (t_method)hop_hop, gensym("hop"), A_FLOAT, 0);
}

/* ---- a class with two creators of its constructor: `cr.b` of its creation types, `cr.c` of others ---- */
typedef struct { t_object x_obj; t_float x_v; } t_cr;
static t_class *cr_class;
static void *cr_new(t_floatarg f, t_floatarg g)
{
    t_cr *x = (t_cr *)pd_new(cr_class);
    x->x_v = f + g;
    outlet_new(&x->x_obj, &s_float);
    return x;
}
static void cr_setup(void)
{
    cr_class = class_new(gensym("cr"), (t_newmethod)cr_new, 0, sizeof(t_cr), 0, A_DEFFLOAT, A_DEFFLOAT, 0);
    class_addcreator((t_newmethod)cr_new, gensym("cr.b"), A_DEFFLOAT, A_DEFFLOAT, 0);
    class_addcreator((t_newmethod)cr_new, gensym("cr.c"), A_FLOAT, A_FLOAT, 0);
}
/* the creation atoms `first`, 1 */
static t_atom *cr_args(t_float first)
{
    static t_atom a[2];
    SETFLOAT(&a[0], first);
    SETFLOAT(&a[1], 1);
    return a;
}

int main(void)
{
    int k;
    pdlang_ext_hooks(hook, 0, 0);

    /* a second object returned in place of the first */
    start();
    pdlang_ext_setup(twice_setup);
    nlines = 0;
    k = pdlang_ext_new("twice", 0, 0, "c", "cc");
    check(k >= 0 && !pdlang_extrt_inert(0,k) && pdlang_extrt_failed(0) == 0 && nlines == 0,
        "a constructor that returns its second object makes a live instance with its descriptor's lets");
    check(k >= 0 && ((t_twice *)S.insts[k].obj)->x_n == 2 && (unsigned char *)S.insts[k].obj >= S.h.base
        && (unsigned char *)S.insts[k].obj < S.h.base + S.h.limit, "the instance is the returned object, from the heap");
    pdlang_ext_describe(k, desc, sizeof desc);
    {
        char hi[64];
        snprintf(hi, sizeof hi, "\nheap_hi %lu\n", (unsigned long)((sizeof(t_twice) + UNIT - 1) & ~(size_t)(UNIT - 1)));
        check(has("\noutlets c:anything c:anything\n") && has(hi) && !has("refusal"),
            "its description: the returned object's outlets, its size in heap bytes, no refusal");
    }

    /* a proxy and an inlet of every message to it */
    start();
    pdlang_ext_setup(prox_setup);
    nlines = 0;
    k = pdlang_ext_new("withprox", 0, 0, 0, 0);
    check(k >= 0 && !pdlang_extrt_inert(0,k), "an inlet to a proxy the instance made leaves it live");
    pdlang_ext_describe(k, desc, sizeof desc);
    check(has("\ninlets c c\n") && has("\noutlets c:float\n") && has("\nproxy_class 1 withprox proxy\n")
        && has("\nproxy_methods 1 anything") && !has("refusal"),
        "its description: the proxy inlet as `c`, its proxy class and methods, no refusal");
    {
        t_atom a[2];
        t_object *o = (t_object *)S.insts[k].obj;
        t_prox *p = ((t_withprox *)o)->x_p;
        SETFLOAT(&a[0], 7); SETFLOAT(&a[1], 8);
        inlet_recv(o->ob_inlet, gensym("foo"), 2, a);
        check(p->p_sel == gensym("foo") && p->p_argc == 2 && p->p_f == 7,
            "a message through an inlet of every message reaches the proxy's method as it was sent");
        inlet_recv(o->ob_inlet, &s_float, 1, a);
        check(p->p_sel == &s_float && p->p_argc == 1, "a float through it reaches the proxy as a float");
    }
    nlines = 0;
    k = pdlang_ext_new("statprox", 0, 0, 0, 0);
    pdlang_ext_describe(k, desc, sizeof desc);
    check(k >= 0 && pdlang_extrt_inert(0,k) && has("refusal inlet_new to another object"),
        "an inlet to a proxy the instance does not own is refused as `inlet_new to another object`");
    nlines = 0;
    k = pdlang_ext_new("proxout", 0, 0, 0, 0);
    pdlang_ext_describe(k, desc, sizeof desc);
    check(k >= 0 && pdlang_extrt_inert(0,k) && has("refusal outlet_new on another object") && has("\noutlets\n"),
        "an outlet made on another object is refused, and is not one of the instance's lets");
    {
        t_object *o = (t_object *)S.insts[0].obj;
        nlines = 0;
        S.insts[0].inert = 0;   /* the method itself, not the refusal of its instance */
        pdlang_ext_send(0, 0, "bang", 0, 0);
        check(nlines == 1 && !strcmp(lines[0], "pdlang: pd_new outside a constructor") && o == (t_object *)S.insts[0].obj,
            "pd_new in a method is refused as outside a constructor");
    }

    /* libc's allocator on the heap */
    start();
    {
        S.frame = 0;
        unsigned char *a = (unsigned char *)pdlang_ext_malloc(10), *b;
        int z = 1, kept = 1, i;
        size_t used = S.h.used;
        check(a >= S.h.base && a < S.h.base + S.h.limit && used == 32, "malloc(10): a block of the heap, with its size header");
        for (i = 0; i < 10; i++) { z &= a[i] == 0; a[i] = (unsigned char)(i + 1); }
        check(z, "the block is zeroed");
        a = (unsigned char *)pdlang_ext_realloc(a, 100);
        for (i = 0; i < 10; i++) kept &= a[i] == i + 1;
        check(kept && S.h.used == 128, "realloc to 100 bytes keeps the contents, the heap holds 112 + 16 bytes");
        b = (unsigned char *)pdlang_ext_calloc(4, 8);
        check(b && S.h.used == 128 + 48, "calloc(4, 8): 32 bytes and the header");
        pdlang_ext_free(a);
        pdlang_ext_free(b);
        pdlang_ext_free(0);
        check(S.h.used == 0, "free gives every block back; free(0) does nothing");
        a = (unsigned char *)pdlang_ext_realloc(0, 5);
        check(a && S.h.used == 32, "realloc(0, n) is malloc(n)");
        pdlang_ext_free(a);
        nlines = 0;
        pdlang_ext_free(a);
        check(nlines == 1 && !strcmp(lines[0], "pdlang: ?: free of a block malloc did not make, call abandoned") && S.h.used == 0,
            "a second free of a block is refused with a post, the heap untouched");
        b = (unsigned char *)getbytes(64);
        nlines = 0;
        check(pdlang_ext_realloc(b, 128) == 0 && nlines == 1 && strstr(lines[0], "realloc of a block malloc did not make")
            && S.h.used == 64, "realloc of a block getbytes made is refused with a post, the block kept");
        freebytes(b, 64);
    }

    /* the compiled patch's signal connections and an unconnected inlet's scalar */
    start();
    pdlang_ext_setup(magic_setup);
    {
        static t_sample v[2][4][64];
        t_sample *vecs[4], *vecs2[4];
        t_magic *x, *y;
        t_atom a;
        int k2, i;
        for (i = 0; i < 4; i++) { vecs[i] = v[0][i]; vecs2[i] = v[1][i]; }
        k = pdlang_ext_new("magic~", 0, 0, "sks", "s");
        k2 = pdlang_ext_new("magic~", 0, 0, "kss", "s");
        x = (t_magic *)S.insts[k].obj;
        y = (t_magic *)S.insts[k2].obj;
        check(k >= 0 && k2 >= 0 && !pdlang_extrt_inert(0,k) && !pdlang_extrt_inert(0,k2), "two instances with signal inlets, live");
        check(obj_findsignalscalar(&x->x_obj, 0) == &x->x_f && x->x_s1 == &x->x_obj.ob_inlet->scalar
            && *obj_findsignalscalar(&x->x_obj, 2) == 5 && obj_findsignalscalar(&x->x_obj, 3) != &x->x_f,
            "obj_findsignalscalar: the main inlet's float field, then each signal inlet's scalar (signalinlet_new's 5)");
        check(pdlang_ext_dsp(k, vecs, 4) && pdlang_ext_dsp(k2, vecs2, 4), "both dsp methods run");
        check(x->x_conn[0] && !x->x_conn[1] && x->x_conn[2] && !y->x_conn[0] && y->x_conn[1] && y->x_conn[2],
            "the traverser reports each instance's own `s` inlets only: 1 0 1 and 0 1 1");
        pdlang_ext_perform(k);
        check(x->x_took == 0 && magic_isnan(x->x_in1), "the NaN scalar is not taken, and fills the unconnected input");
        SETFLOAT(&a, 0.25f);
        check(pdlang_ext_call(k, PDLANG_EXT_INLET_METHOD + 1, 1, &a) && *x->x_s1 == 0.25f,
            "a float written into the unconnected signal inlet 1 is its scalar");
        pdlang_ext_perform(k);
        check(x->x_took == 1 && x->x_got == 0.25f && magic_isnan(*x->x_s1) && x->x_in1 == 0.25f,
            "perform takes the float once and sets the scalar back to NaN; the input held the float that block");
        pdlang_ext_perform(k);
        check(x->x_took == 1 && magic_isnan(x->x_in1), "the next block takes nothing");
        y->x_f = 3;
        vecs2[0][0] = 0;
        pdlang_ext_perform(k2);
        check(vecs2[0][0] == 3 && vecs2[0][63] == 3, "a `k` main inlet is filled from its CLASS_MAINSIGNALIN field");
        k = pdlang_ext_new("magic~", 0, 0, 0, 0);
        x = (t_magic *)S.insts[k].obj;
        check(k >= 0 && pdlang_ext_dsp(k, vecs, 4) && !x->x_conn[0] && !x->x_conn[1] && !x->x_conn[2],
            "an instance made without inlet kinds has no connections");
    }

    /* obj_list: Pd's list rule, called by a class's list method and taken by a class with none */
    start();
    pdlang_ext_setup(olist_setup);
    {
        t_atom a[4];
        t_olist *x;
        k = pdlang_ext_new("olist", 0, 0, 0, 0);
        x = (t_olist *)S.insts[k].obj;
        check(k >= 0 && !pdlang_extrt_inert(0,k), "a class with a list method that calls obj_list, live");
        nlines = 0;
        check(pdlang_ext_send(k, 0, "list", 0, a) && x->x_lists == 1 && x->x_bangs == 1 && x->x_floats == 0 && nlines == 0,
            "an empty list through obj_list is a bang");
        SETFLOAT(&a[0], 3);
        check(pdlang_ext_send(k, 0, "list", 1, a) && x->x_lists == 2 && x->x_floats == 1 && x->x_f == 3 && x->x_a == 0,
            "one atom through obj_list is a float into the main inlet, the list method not called again");
        SETFLOAT(&a[0], 4); SETFLOAT(&a[1], 5); SETSYMBOL(&a[2], gensym("q")); SETFLOAT(&a[3], 6);
        nlines = 0;
        check(pdlang_ext_send(k, 0, "list", 4, a) && x->x_f == 4 && x->x_a == 5 && x->x_s == gensym("q") && x->x_floats == 2
            && nlines == 0, "more atoms than inlets: atom k into inlet k, the first into the main inlet, the rest dropped");
        SETFLOAT(&a[0], 7); SETFLOAT(&a[1], 8);
        obj_list(&x->x_obj, 0, 2, a);
        check(x->x_f == 7 && x->x_a == 8 && x->x_lists == 3, "obj_list called directly does the same");

        k = pdlang_ext_new("olist2", 0, 0, 0, 0);
        x = (t_olist *)S.insts[k].obj;
        SETFLOAT(&a[0], 1); SETFLOAT(&a[1], 2);
        check(pdlang_ext_send(k, 0, "list", 2, a) && x->x_f == 1 && x->x_a == 2,
            "a class with no list method takes a list by the same rule");
        nlines = 0;
        pdlang_ext_send(k, 0, "list", 0, a);
        check(nlines == 1 && !strcmp(lines[0], "error: olist2: no method for 'bang'"),
            "an empty list into a class with no bang method is refused as a bang, as Pd's pd_emptylist does");
    }

    /* pdlang_ext_perform_f: the perform routine's outlet calls reach the hook it is given, in order, as M_PERFORM */
    start();
    pdlang_ext_setup(pfout_setup);
    {
        static t_sample v[64];
        t_sample *vecs[2];
        t_pfout *x;
        vecs[0] = v; vecs[1] = v;
        k = pdlang_ext_new("pfout~", 0, 0, "s", "scc");
        x = (t_pfout *)S.insts[k].obj;
        check(k >= 0 && !pdlang_extrt_inert(0,k) && pdlang_ext_dsp(k, vecs, 2), "a class that sends from perform, live");
        ngot = 0;
        pdlang_ext_perform_f(0, got_f, k);
        check(ngot == 0 && x->x_n == 1, "a perform that sends nothing reaches the hook with nothing");
        x->x_on = 1;
        nout = 0;
        pdlang_ext_hooks(hook, got_out, 0);
        pdlang_ext_perform_f(0, got_f, k);
        check(ngot == 2 && nout == 0 && got[0][0] == k && got[0][1] == 1 && got[0][2] == M_PERFORM && got[0][3] == 2
            && got[1][1] == 2 && got[1][3] == -2,
            "each outlet call reaches the given hook at once, in order, with its outlet, M_PERFORM and its float");
        ngot = 0;
        pdlang_ext_perform(k);
        check(ngot == 0 && nout == 2 && x->x_n == 3, "pdlang_ext_perform's outlet calls reach the process hook only");
        pdlang_ext_hooks(hook, 0, 0);
        pdlang_ext_describe(k, desc, sizeof desc);
        check(has("\nemit_perform 4\n"), "its description counts the four sends from perform, under either entry");
    }

    /* a message before dsp, as a compiled patch's load-time messages: the dsp method reads what it set */
    start();
    pdlang_ext_setup(hop_setup);
    {
        static t_sample in[64], out[64];
        t_sample *vecs[2];
        const float f = 256;
        t_hop *x;
        int i, ok = 1;
        vecs[0] = in; vecs[1] = out;
        nlines = 0;
        k = pdlang_ext_new("hop~", 0, 0, "s", "s");
        x = (t_hop *)S.insts[k].obj;
        check(k >= 0 && !pdlang_extrt_inert(0, k)
            && pdlang_ext_call_f(0, got_f, 0, k, pdlang_ext_method_index(k, "hop"), 1, &f) && x->x_hop == 256
            && x->x_dsps == 0, "a method call before the instance's dsp runs");
        for (i = 0; i < 64; i++) out[i] = 7;
        pdlang_ext_perform(k);
        for (i = 0; i < 64; i++) ok &= out[i] == 7;
        check(ok, "a perform before dsp runs nothing and writes no vector");
        check(pdlang_ext_dsp(k, vecs, 2) && x->x_dsps == 1 && x->x_dsphop == 256, "the dsp method reads the message's value");
        pdlang_ext_perform(k);
        for (i = 0; i < 64; i++) ok &= out[i] == 256;
        check(ok && nlines == 0 && pdlang_extrt_failed(0) == 0, "perform runs the chain dsp made, nothing posted");
    }

    /* a creator of a class's constructor (class_addcreator), recorded once over two starts */
    start();
    pdlang_ext_setup(cr_setup);
    start();
    pdlang_ext_setup(cr_setup);
    nlines = 0;
    check(ncreators == 2, "a setup run at two starts records its two creators once");
    k = pdlang_ext_new("cr.b", 1, cr_args(5), "c", "c");
    check(k >= 0 && !pdlang_extrt_inert(0, k) && S.insts[k].cls == cr_class && ((t_cr *)S.insts[k].obj)->x_v == 5
        && nlines == 0, "a box of a creator's name is an instance of the class, its creation atom passed");
    pdlang_ext_describe(k, desc, sizeof desc);
    check(!strncmp(desc, "class cr\n", 9) && has("\naliases cr.b\n") && has("\ncreators other_types cr.c\n"),
        "its description: the creator of the class's types as `aliases`, the other as `creators other_types`");
    check(pdlang_ext_new("cr.c", 0, 0, 0, 0) < 0 && pdlang_ext_new("cr", 0, 0, 0, 0) >= 0,
        "a creator of other types marshals by its own: two floats it requires, which the class's defaults lack");
    k = pdlang_ext_new("cr.c", 2, cr_args(6), 0, 0);
    check(k >= 0 && ((t_cr *)S.insts[k].obj)->x_v == 7, "a creator of other types passes its own creation atoms");
    check(pdlang_ext_new("cr.none", 0, 0, 0, 0) < 0, "a name no class or creator has makes no instance");

    printf("test_extrt_objects: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
