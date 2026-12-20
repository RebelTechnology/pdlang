/* test_extrt_shape.c: pdlang_ext_shape_drop, the post of a message the module's outlet hook drops.
 *
 * The hook of a compiled call site runs the arm whose outlet and float count match a message; a message from an
 * outlet with an arm that matches none of them is dropped and the hook calls pdlang_ext_shape_drop, which posts the
 * line of the runtime's own drop of a non-float message, once per instance (one flag for both drops), to the running
 * call's print hook. The test builds the runtime into itself (`#include "extrt/extrt.c"`) with a class of its own,
 * `pair`: two control outlets, a `list` method sending the list it got out of outlet 0, `other` a list of two out of
 * outlet 1 and `sym` a symbol out of outlet 0. Its hook stands for a module's whose only arm is outlet 0 with one
 * float: it counts the messages that arm takes and calls pdlang_ext_shape_drop for another count on outlet 0;
 * outlet 1 has no arm (nothing connected), so its messages go nowhere with no post. Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include externals/test_extrt_shape.c -lm */
#include "extrt/extrt.c"
#include <stdio.h>

static t_class *pair_class;
typedef struct { t_object o; t_outlet *out0, *out1; } t_pair;

static void pair_list(t_pair *x, t_symbol *s, int argc, t_atom *argv) { (void)s; outlet_list(x->out0, &s_list, argc, argv); }
static void pair_other(t_pair *x)
{
    t_atom a[2];
    SETFLOAT(&a[0], 1); SETFLOAT(&a[1], 2);
    outlet_list(x->out1, &s_list, 2, a);
}
static void pair_sym(t_pair *x) { outlet_symbol(x->out0, gensym("foo")); }
static void *pair_new(void)
{
    t_pair *x = (t_pair *)pd_new(pair_class);
    x->out0 = outlet_new(&x->o, 0);
    x->out1 = outlet_new(&x->o, 0);
    return x;
}
static void pair_setup(void)
{
    pair_class = class_new(gensym("pair"), (t_newmethod)pair_new, 0, sizeof(t_pair), 0, 0);
    class_addlist(pair_class, (t_method)pair_list);
    class_addmethod(pair_class, (t_method)pair_other, gensym("other"), 0);
    class_addmethod(pair_class, (t_method)pair_sym, gensym("sym"), 0);
}

static const struct pdlang_ext_counts counts = {1024, 1024, 1, 4, 3, 4, 1, 1, 64, 1024, 16};
static unsigned char block[16384] __attribute__((aligned(16)));
static unsigned char heap[1024] __attribute__((aligned(16)));

static char lines[8][256];
static int nposts, ntaken, fails;
static void on_post(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    printf("post: %s\n", line);
    if (nposts < 8) snprintf(lines[nposts], sizeof lines[0], "%s", line);
    nposts++;
}
/* the module's hook of a call site whose one arm is (outlet 0, one float) */
static void on_out(void *ud, int inst, int outlet, int mode, int argc, const float *argv)
{
    (void)ud; (void)mode; (void)argv;
    if (outlet == 0 && argc == 1) ntaken++;
    else if (outlet == 0) pdlang_ext_shape_drop(block, inst, outlet);
}
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }

static int call(int inst, const char *sel, int argc, const float *argv)
{
    int m = sel ? pdlang_ext_method_index(inst, sel) : 3;
    return pdlang_ext_call_f(block, 0, on_out, on_post, inst, m, argc, argv);
}

int main(void)
{
    static const char *drop_a = "pdlang: pair outlet 0 emitted a message of an undeclared shape, dropped";
    static const float one[1] = {5}, two[2] = {5, 6}, three[3] = {5, 6, 7};
    int a, b;
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap)
        && pdlang_ext_setup(block, pair_setup), "the runtime starts on the block and pair's setup runs");
    a = pdlang_ext_new_floats(block, "pair", 0, 0, "c", "cc");
    b = pdlang_ext_new_floats(block, "pair", 0, 0, "c", "cc");
    check(a == 0 && b == 1 && nposts == 0, "two instances, nothing posted");

    check(call(a, 0, 1, one) && ntaken == 1 && nposts == 0, "A's list of one float: the arm takes it, no post");
    check(call(a, 0, 2, two) && ntaken == 1 && nposts == 1 && !strcmp(lines[0], drop_a),
        "A's list of two floats matches no arm of outlet 0: dropped with one post, to the call's print hook");
    check(call(a, 0, 3, three) && call(a, 0, 2, two) && nposts == 1, "A's later drops post nothing");
    check(call(a, "sym", 0, 0) && nposts == 1, "A's symbol, emit's own drop, posts nothing more (one flag for both)");
    check(call(a, 0, 1, one) && ntaken == 2, "A's arm still takes a list of one float");

    check(call(b, "other", 0, 0) && nposts == 1, "B's list of two out of outlet 1, which has no arm: no post");
    check(call(b, "sym", 0, 0) && nposts == 2 && !strcmp(lines[1], drop_a), "B's symbol: emit's drop posts once for B");
    check(call(b, 0, 2, two) && nposts == 2, "B's list of two after its symbol: the flag is set, no post");

    pdlang_ext_shape_drop(block, -1, 0);
    pdlang_ext_shape_drop(block, 7, 0);
    pdlang_ext_shape_drop(0, 99, 0);
    check(nposts == 2 && pdlang_extrt_failed(block) == 0, "an instance the block does not hold: nothing, no failure");
    printf("test_extrt_shape: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
