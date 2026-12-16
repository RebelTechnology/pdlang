/* test_extrt_atoms.c: pdlang_ext_new_atoms, the creation of a box whose atoms hold symbols.
 *
 * A compiled patch creates a box with a symbol creation atom (`rand.hist -u 1 1`, `rescale -exp 4 0 1`, a `$0` name)
 * through pdlang_ext_new_atoms: atom i is the symbol syms[i] when that is not NULL, else the float args[i]. The test
 * builds the runtime into itself (`#include "extrt/extrt.c"`) with two classes of its own:
 *
 *  - `gimme`: an A_GIMME constructor that keeps the atoms it is handed;
 *  - `typed`: an A_SYMBOL A_DEFFLOAT constructor, which the runtime marshals as Pd's pd_typedmess does.
 *
 * It checks that the atoms reach each constructor in order with their types, that a symbol is interned in the
 * block's table (two boxes naming one text get one t_symbol, a built-in name the built-in one), that a NULL `syms`
 * is the float-only call, that a typed constructor handed a float for its symbol is not created (Pd's "bad
 * arguments", one failure), and that a symbol past a full table is `&s_` with the table's post, the box created.
 * Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include externals/test_extrt_atoms.c -lm */
#include "extrt/extrt.c"
#include <stdio.h>

static t_class *gimme_class, *typed_class;
typedef struct { t_object o; int argc; t_atom argv[8]; } t_gimme;
typedef struct { t_object o; t_symbol *s; t_float f; } t_typed;

static void *gimme_new(t_symbol *s, int argc, t_atom *argv)
{
    t_gimme *x = (t_gimme *)pd_new(gimme_class);
    int i;
    (void)s;
    x->argc = argc;
    for (i = 0; i < argc && i < 8; i++) x->argv[i] = argv[i];
    return x;
}
static void gimme_setup(void)
{
    gimme_class = class_new(gensym("gimme"), (t_newmethod)gimme_new, 0, sizeof(t_gimme), 0, A_GIMME, 0);
}
static void *typed_new(t_symbol *s, t_floatarg f)
{
    t_typed *x = (t_typed *)pd_new(typed_class);
    x->s = s;
    x->f = f;
    return x;
}
static void typed_setup(void)
{
    typed_class = class_new(gensym("typed"), (t_newmethod)typed_new, 0, sizeof(t_typed), 0, A_SYMBOL, A_DEFFLOAT, 0);
}

static struct pdlang_ext_counts counts = {4096, 4096, 4, 8, 8, 8, 4, 2, 256, 4096, 64};
static unsigned char block[65536] __attribute__((aligned(16)));
static unsigned char heap[4096] __attribute__((aligned(16)));

static int nposts, fails;
static void on_print(void *ud, int level, const char *line) { (void)ud; (void)level; printf("post: %s\n", line); nposts++; }
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }

static t_gimme *gimme_of(int k) { return (t_gimme *)S.insts[k].obj; }
static int is_sym(const t_atom *a, const char *s) { return a->a_type == A_SYMBOL && !strcmp(a->a_w.w_symbol->s_name, s); }
static int is_float(const t_atom *a, t_float f) { return a->a_type == A_FLOAT && a->a_w.w_float == f; }
static int start(void)
{
    nposts = 0;
    return pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap)
        && pdlang_ext_setup(block, gimme_setup) && pdlang_ext_setup(block, typed_setup);
}

int main(void)
{
    static const double fa[4] = {0, 1, 0, 2.5};
    static const char *const sa[4] = {"-u", 0, "1001-x", 0};
    static const double fb[2] = {0, 7};
    static const char *const sb[2] = {"1001-x", 0};
    static const char *const sc[2] = {"float", 0};
    static const double fd[2] = {3, 4};
    static const double fe[2] = {5, 6};
    static const char *const se[2] = {0, "-seed"};
    int a, b, c, d, e, t, u, failed;
    t_gimme *x;
    t_typed *y;
    pdlang_extrt_set_print(block, on_print, 0);
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(start(), "the runtime starts on the block and the setups run");
    a = pdlang_ext_new_atoms(block, "gimme", 4, fa, sa, "c", "");
    x = a >= 0 ? gimme_of(a) : 0;
    check(x && x->argc == 4 && is_sym(&x->argv[0], "-u") && is_float(&x->argv[1], 1) && is_sym(&x->argv[2], "1001-x")
        && is_float(&x->argv[3], 2.5f), "gimme -u 1 1001-x 2.5: the four atoms reach the constructor in order and type");
    b = pdlang_ext_new_atoms(block, "gimme", 2, fb, sb, "c", "");
    check(b == a + 1 && gimme_of(b)->argc == 2 && gimme_of(b)->argv[0].a_w.w_symbol == x->argv[2].a_w.w_symbol
        && x->argv[2].a_w.w_symbol == gensym("1001-x") && is_float(&gimme_of(b)->argv[1], 7),
        "a second box naming 1001-x gets the same interned symbol, gensym's");
    c = pdlang_ext_new_atoms(block, "gimme", 2, 0, sc, "c", "");
    check(c >= 0 && gimme_of(c)->argv[0].a_w.w_symbol == &s_float && is_float(&gimme_of(c)->argv[1], 0),
        "a built-in name is the built-in symbol, and a float with no float array is 0");
    d = pdlang_ext_new_atoms(block, "gimme", 2, fd, 0, "c", "");
    check(d >= 0 && gimme_of(d)->argc == 2 && is_float(&gimme_of(d)->argv[0], 3) && is_float(&gimme_of(d)->argv[1], 4),
        "a NULL syms is the float-only call");
    e = pdlang_ext_new_atoms(block, "gimme", 2, fe, se, "c", "");
    check(e >= 0 && is_float(&gimme_of(e)->argv[0], 5) && is_sym(&gimme_of(e)->argv[1], "-seed"),
        "a float atom before a symbol one");
    t = pdlang_ext_new_atoms(block, "typed", 2, fb, sb, "c", "");
    y = t >= 0 ? (t_typed *)S.insts[t].obj : 0;
    check(y && y->s == gensym("1001-x") && y->f == 7, "typed 1001-x 7: an A_SYMBOL A_DEFFLOAT constructor gets its atoms");
    check(pdlang_extrt_failed(block) == 0 && nposts == 0, "no failure and no post so far");
    u = pdlang_ext_new_atoms(block, "typed", 2, fd, 0, "c", "");
    failed = pdlang_extrt_failed(block);
    check(u < 0 && failed == 1 && nposts == 1, "typed 3 4 (a float for its symbol) is not created: one failure, one post");

    /* a table that holds the class names and one more symbol: the second new one is `&s_`, posted, its box made */
    counts.syms = 3;
    check(start(), "a start with a symbol table of three");
    a = pdlang_ext_new_atoms(block, "gimme", 2, fb, sb, "c", "");
    b = pdlang_ext_new_atoms(block, "gimme", 2, fe, se, "c", "");
    check(a >= 0 && is_sym(&gimme_of(a)->argv[0], "1001-x"), "the third symbol is interned");
    check(b >= 0 && gimme_of(b)->argv[1].a_w.w_symbol == &s_ && nposts == 1 && pdlang_extrt_failed(block) == 0,
        "a symbol past a full table is &s_, with one post, and the box is made");
    printf("test_extrt_atoms: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
