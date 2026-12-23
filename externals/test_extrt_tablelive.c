/* test_extrt_tablelive.c: pdlang_ext_table_live, a table whose cells the patch writes between two calls.
 *
 * A compiled patch registers a table a `tabwrite~` fills with the table's own cells in the ctx, and an external that
 * looks the table up when a message names it (Pd's pique) reads the cells of that moment. The test builds the runtime
 * into itself (`#include "extrt/extrt.c"`) with a class `peek`, whose `list <i> <table>` finds the table as pique does
 * (`pd_findbyclass`, `garray_getfloatwords`) and sends its point count and its word `i`. It checks:
 *
 *  - cells changed between two calls: the second call reads the new ones, at the first, a middle and the last point;
 *  - a table registered with pdlang_ext_table beside it: its saved points;
 *  - a live table takes the object pool bytes of a saved one of the same size, so a block's layout does not depend on
 *    which entry registers it;
 *  - where a word is wider than a cell, the words are a copy: what a class stores there does not reach the cells;
 *  - two blocks with a live table of one name each read their own cells;
 *  - a full object pool posts once, registers nothing, and the class finds no table.
 *
 * Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include externals/test_extrt_tablelive.c -lm */
#include "extrt/extrt.c"
#include <stdio.h>

#define N 1024

static t_class *peek_class;

static void peek_list(t_object *x, t_symbol *s, int argc, t_atom *argv)
{
    int i = (int)atom_getfloatarg(0, argc, argv), n;
    t_garray *a = (t_garray *)pd_findbyclass(atom_getsymbolarg(1, argc, argv), garray_class);
    t_word *w;
    t_atom out[2];
    (void)s;
    if (!a || !garray_getfloatwords(a, &n, &w)) { pd_error(x, "missing"); return; }
    SETFLOAT(&out[0], n);
    SETFLOAT(&out[1], w[i].w_float);
    outlet_list(x->ob_outlet, &s_list, 2, out);
}
static void *peek_new(void) { t_object *x = (t_object *)pd_new(peek_class); outlet_new(x, &s_list); return x; }
static void setup(void)
{
    peek_class = class_new(gensym("peek"), (t_newmethod)peek_new, 0, sizeof(t_object), 0, 0);
    class_addlist(peek_class, (t_method)peek_list);
}

static struct pdlang_ext_counts counts = {4096, 40000, 2, 4, 4, 4, 1, 1, 256, 4096, 16};
static unsigned char block[2][65536] __attribute__((aligned(16)));
static unsigned char heap[2][4096] __attribute__((aligned(16)));
static float cells[2][N], saved[N];

static float got[2];
static int nouts, nposts, fails;
static void on_print(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    printf("post: %s\n", line);
    nposts++;
}
static void on_out(void *ud, int inst, int outlet, int mode, int argc, const float *argv)
{
    (void)ud; (void)inst; (void)outlet; (void)mode;
    if (argc == 2) { got[0] = argv[0]; got[1] = argv[1]; }
    nouts++;
}
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }

static int start(int b)
{
    nouts = nposts = 0;
    pdlang_extrt_set_print(block[b], on_print, 0);
    return pdlang_ext_start_block(block[b], extrt_block_bytes(&counts), &counts, 48000, block[b], heap[b], sizeof heap[b])
        && pdlang_ext_setup(block[b], setup) && pdlang_ext_new_floats(block[b], "peek", 0, 0, "c", "c") == 0;
}
/* the word `i` of `table` as the box sees it, through a method call */
static int reads(int b, const char *table, int i, float want)
{
    const float argv[2] = {(float)i, 0};
    const char *syms[2] = {0, 0};
    syms[1] = table;
    nouts = nposts = 0;
    pdlang_ext_call_fs(block[b], 0, on_out, on_print, 0, pdlang_ext_method_index(0, "list"), 2, argv, syms);
    return nouts == 1 && nposts == 0 && got[0] == N && got[1] == want;
}

int main(void)
{
    size_t top, one;
    int k;
    for (k = 0; k < N; k++) { cells[0][k] = (float)k; cells[1][k] = (float)-k; saved[k] = 7; }
    check(extrt_block_bytes(&counts) <= sizeof block[0], "the test's block holds extrt_block_bytes of its counts");
    check(start(0), "the runtime starts, the class is set up and its box made");
    /* a started block begins with its runtime state */
    top = ((struct extrt *)block[0])->obj_top;
    check(pdlang_ext_table_live(block[0], "live", cells[0], N) == 1, "a live table is registered");
    one = ((struct extrt *)block[0])->obj_top - top;
    check(pdlang_ext_table(block[0], "saved", saved, N) == 1
        && ((struct extrt *)block[0])->obj_top - top == 2 * one,
        "a saved table beside it, of as many object pool bytes");

    check(reads(0, "live", 0, 0) && reads(0, "live", 500, 500) && reads(0, "live", N - 1, N - 1),
        "the first calls read the cells as registered");
    for (k = 0; k < N; k++) cells[0][k] = (float)(3 * k + 1);
    check(reads(0, "live", 0, 1) && reads(0, "live", 500, 1501) && reads(0, "live", N - 1, 3 * (N - 1) + 1),
        "the cells changed between two calls: the second reads the new ones");
    check(reads(0, "saved", 500, 7), "the saved table keeps its points");
    if (sizeof(t_word) != sizeof(float)) {
        saved[500] = 8;
        check(reads(0, "saved", 500, 7), "the saved table's words are the copy made when it was registered");
    }

    check(start(1) && pdlang_ext_table_live(block[1], "live", cells[1], N) == 1, "a second block, a table of one name");
    check(reads(1, "live", 500, -500) && reads(0, "live", 500, 1501), "each block reads its own cells");
    cells[1][500] = 0.5f;
    check(reads(1, "live", 500, 0.5f) && reads(0, "live", 500, 1501), "a cell changed in one is not the other's");

    counts.obj_bytes = 512;
    check(start(0), "a start with an object pool too small for the table's record and words");
    if (sizeof(t_word) != sizeof(float)) {
        check(pdlang_ext_table_live(block[0], "live", cells[0], N) == 0 && nposts == 1,
            "the table is not registered, one post");
        check(!reads(0, "live", 0, 1) && nouts == 0 && nposts == 1, "the class finds no table");
    }
    printf("test_extrt_tablelive: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
