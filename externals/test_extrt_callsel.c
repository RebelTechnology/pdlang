/* test_extrt_callsel.c: pdlang_ext_call_a, a method call whose outlet hook gets each message's selector and atoms.
 *
 * A compiled call site whose outlet sends messages under constant selectors (ELSE's float2bits: `list` of 32 floats,
 * `mantissa` 23, `exponent` 8, `sign` 1) is called through pdlang_ext_call_a, whose hook gets the selector, the floats
 * and, only when an atom is a symbol, the names. The test builds the runtime into itself (`#include "extrt/extrt.c"`)
 * with classes of its own: `fbits` sends what float2bits sends for the same messages (its float stored and banged as a
 * 32-float `list`, `split` the three parts as `anything`s, `set` stores, a float inlet writes its float), `echo` sends
 * the float it gets out of outlet 0 as a float, and `tag` a symbol atom, a pointer atom or 70 floats. It checks:
 *
 *  - float2bits' four messages: 0.5 then `split`; -2 then `split`; `set 3` then a bang; 1.5 into inlet 1 then `split`,
 *    each message the selector and floats Pd's [print] shows (libpd running ELSE's float2bits.c), `syms` NULL;
 *  - a pdlang_ext_call_f nested in the atom hook (the downstream reaching a float external) runs with its own float
 *    hook, and the atom hook gets the outer call's later messages;
 *  - a message holding a symbol gives `syms` with the name at the symbol and NULL at the float, its float 0;
 *  - a pointer atom is dropped with the shape post, once per instance; a message of 70 floats is clipped to 64;
 *  - pdlang_ext_call_f after the atom call sends to the float hook only;
 *  - `keep`, a class with a pointer method whose constructor makes a proxy larger than the object pool before its own
 *    object (ELSE's hot), is created, the proxy from the heap; its clock sends the message it kept, `foo x 2`, to the
 *    atom hook of pdlang_ext_clock_fire_a, a pointer it sends is dropped with the shape post, and a clock fired
 *    through pdlang_ext_clock_fire_f sends its float to the float hook only.
 *
 * Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include externals/test_extrt_callsel.c -lm */
#include "extrt/extrt.c"
#include <stdio.h>

typedef struct { t_object o; t_float f; } t_fbits;
static t_class *fbits_class, *echo_class, *tag_class;

static void fbits_bits(t_fbits *x, t_atom *v)
{
    union { float f; unsigned u; } b;
    unsigned mask = 0x80000000u;
    int i;
    b.f = x->f;
    for (i = 0; i < 32; i++, mask >>= 1) SETFLOAT(v + i, (b.u & mask) != 0);
}
static void fbits_bang(t_fbits *x) { t_atom v[32]; fbits_bits(x, v); outlet_anything(x->o.ob_outlet, gensym("list"), 32, v); }
static void fbits_float(t_fbits *x, t_float f) { x->f = f; fbits_bang(x); }
static void fbits_set(t_fbits *x, t_float f) { x->f = f; }
static void fbits_split(t_fbits *x)
{
    t_atom v[32];
    fbits_bits(x, v);
    outlet_anything(x->o.ob_outlet, gensym("mantissa"), 23, v + 9);
    outlet_anything(x->o.ob_outlet, gensym("exponent"), 8, v + 1);
    outlet_anything(x->o.ob_outlet, gensym("sign"), 1, v);
}
static void *fbits_new(t_floatarg f)
{
    t_fbits *x = (t_fbits *)pd_new(fbits_class);
    x->f = f;
    floatinlet_new(&x->o, &x->f);
    outlet_new(&x->o, &s_anything);
    return x;
}

static void echo_float(t_object *x, t_float f) { outlet_float(x->ob_outlet, f); }
static void *echo_new(void) { t_object *x = (t_object *)pd_new(echo_class); outlet_new(x, &s_float); return x; }

static void tag_sym(t_object *x)
{
    t_atom a[2];
    SETSYMBOL(&a[0], gensym("foo")); SETFLOAT(&a[1], 3);
    outlet_anything(x->ob_outlet, gensym("tag"), 2, a);
}
static void tag_ptr(t_object *x)
{
    t_atom a[1];
    a[0].a_type = A_POINTER; a[0].a_w.w_gpointer = 0;
    outlet_anything(x->ob_outlet, gensym("tag"), 1, a);
}
static void tag_long(t_object *x)
{
    t_atom a[70];
    int i;
    for (i = 0; i < 70; i++) SETFLOAT(&a[i], i);
    outlet_list(x->ob_outlet, &s_list, 70, a);
}
static void *tag_new(void) { t_object *x = (t_object *)pd_new(tag_class); outlet_new(x, &s_anything); return x; }

typedef struct { t_object o; char big[2000]; } t_keepproxy;
typedef struct { t_object o; t_symbol *sel; int n; t_atom v[8]; t_clock *clock; t_pd *proxy; } t_keep;
static t_class *keep_class, *keepproxy_class;
static void keep_any(t_keep *x, t_symbol *s, int argc, t_atom *argv)
{
    int i;
    x->sel = s;
    x->n = argc < 8 ? argc : 8;
    for (i = 0; i < x->n; i++) x->v[i] = argv[i];
}
static void keep_float(t_keep *x, t_float f) { x->sel = &s_float; x->n = 1; SETFLOAT(x->v, f); }
static void keep_pointer(t_keep *x, t_gpointer *gp) { (void)gp; x->sel = &s_pointer; }
static void keep_ptr(t_keep *x) { outlet_pointer(x->o.ob_outlet, 0); }
static void keep_tick(t_keep *x) { outlet_anything(x->o.ob_outlet, x->sel, x->n, x->v); }
static void *keep_new(void)
{
    t_pd *p = pd_new(keepproxy_class);
    t_keep *x = (t_keep *)pd_new(keep_class);
    x->proxy = p;
    x->sel = &s_bang;
    x->clock = clock_new(x, (t_method)keep_tick);
    outlet_new(&x->o, &s_anything);
    return x;
}

static void setup(void)
{
    keep_class = class_new(gensym("keep"), (t_newmethod)keep_new, 0, sizeof(t_keep), 0, 0);
    class_addfloat(keep_class, (t_method)keep_float);
    class_addanything(keep_class, (t_method)keep_any);
    class_addpointer(keep_class, (t_method)keep_pointer);
    class_addmethod(keep_class, (t_method)keep_ptr, gensym("ptr"), 0);
    keepproxy_class = class_new(gensym("keepproxy"), 0, 0, sizeof(t_keepproxy), CLASS_PD, 0);
    class_addpointer(keepproxy_class, (t_method)keep_pointer);
    fbits_class = class_new(gensym("fbits"), (t_newmethod)fbits_new, 0, sizeof(t_fbits), 0, A_DEFFLOAT, 0);
    class_addmethod(fbits_class, (t_method)fbits_split, gensym("split"), 0);
    class_addmethod(fbits_class, (t_method)fbits_set, gensym("set"), A_DEFFLOAT, 0);
    class_addbang(fbits_class, (t_method)fbits_bang);
    class_addfloat(fbits_class, (t_method)fbits_float);
    echo_class = class_new(gensym("echo"), (t_newmethod)echo_new, 0, sizeof(t_object), 0, 0);
    class_addfloat(echo_class, (t_method)echo_float);
    tag_class = class_new(gensym("tag"), (t_newmethod)tag_new, 0, sizeof(t_object), 0, 0);
    class_addmethod(tag_class, (t_method)tag_sym, gensym("sym"), 0);
    class_addmethod(tag_class, (t_method)tag_ptr, gensym("ptr"), 0);
    class_addmethod(tag_class, (t_method)tag_long, gensym("long"), 0);
}

static const struct pdlang_ext_counts counts = {4096, 1024, 5, 8, 8, 8, 1, 1, 64, 1024, 16};
static unsigned char block[32768] __attribute__((aligned(16)));
static unsigned char heap[4096] __attribute__((aligned(16)));

static char outs[8][512], fouts[8][64], posts[8][256], symline[64];
static int nouts, nfouts, nposts, fails, nested_inst = -1, nsymsnull;
static void on_post(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    printf("post: %s\n", line);
    if (nposts < 8) snprintf(posts[nposts], sizeof posts[0], "%s", line);
    nposts++;
}
/* the float hook of a call nested inside the atom hook, and of pdlang_ext_call_f */
static void on_outf(void *ud, int inst, int outlet, int mode, int argc, const float *argv)
{
    (void)ud; (void)inst; (void)mode;
    if (nfouts < 8) snprintf(fouts[nfouts], sizeof fouts[0], "%d: %g", outlet, argc ? argv[0] : -1);
    nfouts++;
}
/* the atom hook: Pd's [print] line of each message (its selector, then each atom, a float `%g`, a symbol its name);
 * at `mantissa`, the downstream calls the float external `nested_inst` with the message's atom count */
static void on_outa(void *ud, int inst, int outlet, int mode, const char *sel, int argc, const float *argv,
    const char *const *syms)
{
    char line[512];
    int i, k;
    (void)ud; (void)inst; (void)mode;
    k = snprintf(line, sizeof line, "%d: %s", outlet, sel);
    for (i = 0; i < argc && k < (int)sizeof line; i++) {
        if (syms && syms[i]) k += snprintf(line + k, sizeof line - k, " %s", syms[i]);
        else k += snprintf(line + k, sizeof line - k, " %g", argv[i]);
    }
    printf("out %s\n", line);
    if (!syms) nsymsnull++;
    if (syms && argc == 2) snprintf(symline, sizeof symline, "%s %s %g", syms[0], syms[1] ? syms[1] : "NULL", argv[0]);
    if (nouts < 8) snprintf(outs[nouts], sizeof outs[0], "%s", line);
    nouts++;
    if (nested_inst >= 0 && !strcmp(sel, "mantissa")) {
        float f = (float)argc;
        pdlang_ext_call_f(block, 0, on_outf, on_post, nested_inst, 1, 1, &f);
    }
}
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }
static void clear(void) { nouts = nfouts = nposts = nsymsnull = 0; }

static int call_a(int inst, const char *sel, int argc, const float *argv)
{
    int m = !sel ? 1 : sel[0] == '#' ? PDLANG_EXT_INLET_METHOD + 1 : pdlang_ext_method_index(inst, sel);
    return pdlang_ext_call_a(block, 0, on_outa, on_post, inst, m, argc, argv, 0);
}

/* Pd's [print] of float2bits' messages, measured with libpd running ELSE's float2bits.c */
static const char *const list_half = "0: list 0 0 1 1 1 1 1 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
static const char *const man_zero = "0: mantissa 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
static const char *const list_m2 = "0: list 1 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
static const char *const list_3 = "0: list 0 1 0 0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
static const char *const man_15 = "0: mantissa 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";

int main(void)
{
    static const char *drop = "pdlang: tag outlet 0 emitted a message of an undeclared shape, dropped";
    static const float half[1] = {0.5f}, m2[1] = {-2}, three[1] = {3}, onehalf[1] = {1.5f};
    int a, b, c, d, r;
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap)
        && pdlang_ext_setup(block, setup), "the runtime starts on the block and the classes' setup runs");
    a = pdlang_ext_new_floats(block, "fbits", 0, 0, "cc", "c");
    {
        static const double one[1] = {1};
        b = pdlang_ext_new_floats(block, "fbits", 1, one, "cc", "c");
    }
    c = pdlang_ext_new_floats(block, "echo", 0, 0, "c", "c");
    d = pdlang_ext_new_floats(block, "tag", 0, 0, "c", "c");
    check(a >= 0 && b >= 0 && c >= 0 && d >= 0 && nposts == 0, "fbits, fbits 1, echo and tag are created, nothing posted");

    clear();
    check(call_a(a, 0, 1, half) && nouts == 1 && !strcmp(outs[0], list_half) && nsymsnull == 1,
        "0.5: one `list` of 32 floats, float2bits' bits of 0.5, syms NULL");
    clear();
    check(call_a(a, "split", 0, 0) && nouts == 3 && !strcmp(outs[0], man_zero)
        && !strcmp(outs[1], "0: exponent 0 1 1 1 1 1 1 0") && !strcmp(outs[2], "0: sign 0") && nsymsnull == 3
        && nposts == 0, "split: mantissa 23 floats, exponent 8, sign 1, in float2bits' order, nothing posted");
    clear();
    check(call_a(a, 0, 1, m2) && call_a(a, "split", 0, 0) && nouts == 4 && !strcmp(outs[0], list_m2)
        && !strcmp(outs[1], man_zero) && !strcmp(outs[2], "0: exponent 1 0 0 0 0 0 0 0") && !strcmp(outs[3], "0: sign 1"),
        "-2 then split: the list, mantissa zeros, exponent 1 0 0 0 0 0 0 0, sign 1");
    clear();
    check(call_a(b, "set", 1, three) && nouts == 0 && call_a(b, "bang", 0, 0) && nouts == 1 && !strcmp(outs[0], list_3),
        "fbits 1, set 3 sends nothing, then a bang: one list of 3's bits");
    clear();
    check(call_a(a, "#", 1, onehalf) && nouts == 0 && call_a(a, "split", 0, 0) && nouts == 3 && !strcmp(outs[0], man_15)
        && !strcmp(outs[1], "0: exponent 0 1 1 1 1 1 1 1") && !strcmp(outs[2], "0: sign 0"),
        "1.5 into inlet 1 sends nothing, then split: mantissa 1 0 ..., exponent 0 1 1 1 1 1 1 1, sign 0");

    clear();
    nested_inst = c;
    r = call_a(a, "split", 0, 0);
    nested_inst = -1;
    check(r && nouts == 3 && nfouts == 1 && !strcmp(fouts[0], "0: 23") && !strcmp(outs[2], "0: sign 0"),
        "a float call nested in the atom hook at mantissa reaches its own float hook; exponent and sign reach the atom hook");

    clear();
    check(call_a(d, "sym", 0, 0) && nouts == 1 && !strcmp(outs[0], "0: tag foo 3") && !strcmp(symline, "foo NULL 0")
        && nsymsnull == 0, "tag foo 3: syms holds foo at the symbol and NULL at the float, the symbol's float 0");
    clear();
    check(call_a(d, "long", 0, 0) && nouts == 1 && strstr(outs[0], " 63") && !strstr(outs[0], " 64"),
        "a list of 70 floats is clipped to 64, as the float hook clips it");
    clear();
    check(call_a(d, "ptr", 0, 0) && nouts == 0 && nposts == 1 && !strcmp(posts[0], drop),
        "a pointer atom is dropped with the shape post");
    clear();
    check(call_a(d, "ptr", 0, 0) && nouts == 0 && nposts == 0, "the second pointer posts nothing more");

    clear();
    r = pdlang_ext_call_f(block, 0, on_outf, on_post, a, 1, 1, half);
    check(r && nouts == 0 && nfouts == 1, "pdlang_ext_call_f after the atom calls sends to its float hook only");
    clear();
    check(!pdlang_ext_call_a(block, 0, on_outa, on_post, 99, 1, 1, half, 0)
        && !pdlang_ext_call_a(block, 0, on_outa, on_post, a, -1, 0, 0, 0) && nouts == 0 && nposts == 0,
        "an instance the block lacks or a negative method: nothing runs or posts");

    clear();
    a = pdlang_ext_new_floats(block, "keep", 0, 0, "c", "c");
    check(a >= 0 && nposts == 0, "keep, whose constructor makes a proxy of 2 kB before its own object, is created");
    {
        static const float args[3] = {0, 0, 2};
        static const char *const syms[3] = {"foo", "x", 0};
        check(pdlang_ext_call_a(block, 0, on_outa, on_post, a, 4, 3, args, syms) && nouts == 0, "keep keeps `foo x 2`");
    }
    check(pdlang_ext_clock_fire_a(block, 0, on_outa, on_post, a, 0) && nouts == 1 && nfouts == 0
        && !strcmp(outs[0], "0: foo x 2") && !strcmp(symline, "x NULL 0"),
        "its clock sends `foo x 2` to the atom hook, x at the symbol and NULL at the float");
    clear();
    check(call_a(a, "ptr", 0, 0) && nouts == 0 && nposts == 1
        && !strcmp(posts[0], "pdlang: keep outlet 0 emitted a message of an undeclared shape, dropped"),
        "outlet_pointer's message is dropped with the shape post");
    clear();
    check(pdlang_ext_call_f(block, 0, on_outf, on_post, a, 1, 1, half)
        && pdlang_ext_clock_fire_f(block, 0, on_outf, on_post, a, 0) && nouts == 0 && nfouts == 1
        && !strcmp(fouts[0], "0: 0.5"), "pdlang_ext_clock_fire_f sends the kept 0.5 to its float hook only");
    clear();
    check(!pdlang_ext_clock_fire_a(block, 0, on_outa, on_post, a, 1) && nouts == 0, "a clock the instance lacks: nothing runs");
    check(pdlang_extrt_failed(block) == 0, "no failure of the block");
    printf("test_extrt_callsel: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
