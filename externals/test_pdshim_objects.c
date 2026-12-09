/* test_pdshim_objects.c: the C externals shim's objects past a constructor's first, its inlets of every message and its
 * libc allocator, on synthetic classes.
 *
 *   cc -std=c99 -O1 -I externals/include -o test_pdshim_objects externals/test_pdshim_objects.c -lm && ./test_pdshim_objects
 *
 * The file includes pdshim.c (with PDSHIM_DESCRIBE), so the shim's own state and `pdlang_ext_describe` are the code the
 * library and the descriptor generator are built from. It checks:
 *  - a constructor that makes a second object of its class and returns it in place of the first (ELSE's listspread):
 *    the instance is the returned object with the outlets it made, not inert, and the second object is on the heap;
 *  - a constructor that makes a proxy (pd_new of a second class) and an inlet to it with `inlet_new(.., 0, 0)` (ELSE's
 *    selector, op, pack2): described with that inlet as `c` and the refusal `inlet_new to another object`, and a message
 *    through the inlet reaches the proxy's method as it was sent; an outlet made on the proxy is refused as
 *    `outlet_new on another object`; pd_new outside a constructor is still refused;
 *  - malloc / calloc / realloc / free as the shim's pdlang_ext_* (the library compiles a class with -Dmalloc=...):
 *    each block from the heap, zeroed, its contents kept by realloc, the heap back to empty after free; a second free,
 *    and a realloc of a block getbytes made, refused with a post and the heap untouched.
 * Exit status 0 when every check holds. */
#define PDSHIM_DESCRIBE 1
#include <stdio.h>
#include "shim/pdshim.c"

static int checks, fails;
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
static t_class *prox_class, *withprox_class, *proxout_class;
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
static void withprox_bang(t_withprox *x) { (void)pd_new(prox_class); (void)x; }
static void prox_setup(void)
{
    prox_class = class_new(gensym("withprox proxy"), 0, 0, sizeof(t_prox), CLASS_PD, 0);
    class_addanything(prox_class, (t_method)prox_anything);
    withprox_class = class_new(gensym("withprox"), (t_newmethod)withprox_new, 0, sizeof(t_withprox), 0, 0);
    class_addbang(withprox_class, (t_method)withprox_bang);
    proxout_class = class_new(gensym("proxout"), (t_newmethod)proxout_new, 0, sizeof(t_withprox), 0, 0);
}

int main(void)
{
    int k;
    pdlang_ext_hooks(hook, 0, 0);

    /* a second object returned in place of the first */
    pdlang_ext_start(48000);
    pdlang_ext_setup(twice_setup);
    nlines = 0;
    k = pdlang_ext_new("twice", 0, 0, "c", "cc");
    check(k >= 0 && !pdlang_ext_inert(k) && pdlang_ext_failed() == 0 && nlines == 0,
        "a constructor that returns its second object makes a live instance with its descriptor's lets");
    check(k >= 0 && ((t_twice *)S.insts[k].obj)->x_n == 2 && (unsigned char *)S.insts[k].obj >= S.heap
        && (unsigned char *)S.insts[k].obj < S.heap + S.heap_limit, "the instance is the returned object, from the heap");
    pdlang_ext_describe(k, desc, sizeof desc);
    {
        char hi[64];
        snprintf(hi, sizeof hi, "\nheap_hi %lu\n", (unsigned long)((sizeof(t_twice) + UNIT - 1) & ~(size_t)(UNIT - 1)));
        check(has("\noutlets c:anything c:anything\n") && has(hi) && !has("refusal"),
            "its description: the returned object's outlets, its size in heap bytes, no refusal");
    }

    /* a proxy and an inlet of every message to it */
    pdlang_ext_start(48000);
    pdlang_ext_setup(prox_setup);
    nlines = 0;
    k = pdlang_ext_new("withprox", 0, 0, 0, 0);
    check(k >= 0 && pdlang_ext_inert(k), "an inlet to a proxy leaves the instance inert");
    pdlang_ext_describe(k, desc, sizeof desc);
    check(has("\ninlets c c\n") && has("\noutlets c:float\n") && has("refusal inlet_new to another object"),
        "its description: the proxy inlet as `c`, the refusal `inlet_new to another object`");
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
    k = pdlang_ext_new("proxout", 0, 0, 0, 0);
    pdlang_ext_describe(k, desc, sizeof desc);
    check(k >= 0 && pdlang_ext_inert(k) && has("refusal outlet_new on another object") && has("\noutlets\n"),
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
    pdlang_ext_start(48000);
    {
        S.frame = 0;
        unsigned char *a = (unsigned char *)pdlang_ext_malloc(10), *b;
        int z = 1, kept = 1, i;
        size_t used = S.heap_used;
        check(a >= S.heap && a < S.heap + S.heap_limit && used == 32, "malloc(10): a block of the heap, with its size header");
        for (i = 0; i < 10; i++) { z &= a[i] == 0; a[i] = (unsigned char)(i + 1); }
        check(z, "the block is zeroed");
        a = (unsigned char *)pdlang_ext_realloc(a, 100);
        for (i = 0; i < 10; i++) kept &= a[i] == i + 1;
        check(kept && S.heap_used == 128, "realloc to 100 bytes keeps the contents, the heap holds 112 + 16 bytes");
        b = (unsigned char *)pdlang_ext_calloc(4, 8);
        check(b && S.heap_used == 128 + 48, "calloc(4, 8): 32 bytes and the header");
        pdlang_ext_free(a);
        pdlang_ext_free(b);
        pdlang_ext_free(0);
        check(S.heap_used == 0, "free gives every block back; free(0) does nothing");
        a = (unsigned char *)pdlang_ext_realloc(0, 5);
        check(a && S.heap_used == 32, "realloc(0, n) is malloc(n)");
        pdlang_ext_free(a);
        nlines = 0;
        pdlang_ext_free(a);
        check(nlines == 1 && !strcmp(lines[0], "pdlang: ?: free of a block malloc did not make, call abandoned") && S.heap_used == 0,
            "a second free of a block is refused with a post, the heap untouched");
        b = (unsigned char *)getbytes(64);
        nlines = 0;
        check(pdlang_ext_realloc(b, 128) == 0 && nlines == 1 && strstr(lines[0], "realloc of a block malloc did not make")
            && S.heap_used == 64, "realloc of a block getbytes made is refused with a post, the block kept");
        freebytes(b, 64);
    }

    printf("test_pdshim_objects: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
