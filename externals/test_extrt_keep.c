/* test_extrt_keep.c: the externals runtime's setup pool and a heap past 64 KiB, over several starts in one process.
 *
 * A compiled patch calls pdlang_ext_start_block, with its heap, and each class's setup again at every start. A table a class
 * setup makes once and caches in a static (ELSE's buffer.c `init_sine_table`: `if (sintable) return;`) must still hold its
 * values at the second start, when the setup returns without allocating: the setup pool is kept across starts. A setup
 * that allocates at every start gets its first block back, so the pool does not fill. The test builds the runtime into
 * itself (`#include "extrt/extrt.c"`) with a setup pool of 33,792 B, which holds the table and one block of `grab`, not
 * two, and two classes of its own:
 *
 *  - `tab~`: its setup fills a 4096-double table (32,768 B) once; its constructor allocates 160,000 B of the heap (past
 *    64 KiB); its perform writes table[i] + big[i] to its signal outlet;
 *  - `grab`: its setup allocates 600 bytes at every start.
 *
 * Three starts must give the same output block, no post and no failure of the block (pdlang_extrt_failed), and the setup pool must not grow
 * after the first. Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include -DEXTRT_KEEP_BYTES=33792 -DMAX_KEEP=4 externals/test_extrt_keep.c -lm */
#include "extrt/extrt.c"
#include <stdio.h>

#define TABN 4096
#define BIGN 20000

static double *table;
static t_class *tab_class, *grab_class;
static char *grabbed;
typedef struct { t_object o; double *big; } t_tab;

static void tab_init(void)
{
    int i;
    if (table) return;
    table = (double *)getbytes(TABN * sizeof *table);
    for (i = 0; i < TABN; i++) table[i] = 0.25 * i;
}
static t_int *tab_perform(t_int *w)
{
    t_tab *x = (t_tab *)w[1];
    t_sample *out = (t_sample *)w[2];
    int i, n = (int)w[3];
    for (i = 0; i < n; i++) out[i] = (t_sample)(table[i] + x->big[i]);
    return w + 4;
}
static void tab_dsp(t_tab *x, t_signal **sp) { dsp_add(tab_perform, 3, x, sp[0]->s_vec, (t_int)sp[0]->s_n); }
static void *tab_new(void)
{
    t_tab *x = (t_tab *)pd_new(tab_class);
    int i;
    x->big = (double *)getbytes(BIGN * sizeof *x->big);
    for (i = 0; i < BIGN; i++) x->big[i] = 1000.0 + i;
    outlet_new(&x->o, &s_signal);
    return x;
}
static void tab_tilde_setup(void)
{
    tab_class = class_new(gensym("tab~"), (t_newmethod)tab_new, 0, sizeof(t_tab), 0, 0);
    class_addmethod(tab_class, (t_method)tab_dsp, gensym("dsp"), A_CANT, 0);
    tab_init();
}
static void *grab_new(void) { return pd_new(grab_class); }
static void grab_setup(void)
{
    grab_class = class_new(gensym("grab"), (t_newmethod)grab_new, 0, sizeof(t_object), 0, 0);
    grabbed = (char *)getbytes(600);
}

/* the counts of the block each start lays the state out in, as a compiled patch's pdlang_init passes them: a heap of
 * 256 KiB (holding tab~'s 160,000 B and room to spare), given with the block, room for the two classes and their
 * instances */
static const struct pdlang_ext_counts counts = {1 << 18, 4096, 4, 8, 4, 8, 4, 2, 256, 4096, 160};
static unsigned char block[65536] __attribute__((aligned(16)));
static unsigned char heap[1 << 18] __attribute__((aligned(16)));

static int nposts, fails;
static void on_print(void *ud, int level, const char *line) { (void)ud; (void)level; printf("post: %s\n", line); nposts++; }
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }

int main(void)
{
    static t_sample first[64], out[64];
    t_sample *vecs[1] = {out};
    size_t top = 0;
    int run, k, i, same;
    pdlang_extrt_set_print(block, on_print, 0);
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    for (run = 0; run < 3; run++) {
        check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap),
            "the runtime starts on the block");
        check(pdlang_ext_setup(block, tab_tilde_setup) && pdlang_ext_setup(block, grab_setup), "the setups run");
        k = pdlang_ext_new_floats(block, "tab~", 0, 0, "c", "s");
        check(k == 0 && pdlang_ext_new_floats(block, "grab", 0, 0, "c", "") == 1, "tab~ (160,000 B of heap) and grab are created");
        memset(out, 0, sizeof out);
        check(pdlang_ext_dsp(block, k, vecs, 1), "tab~'s dsp runs");
        pdlang_ext_perform(block, k);
        if (run == 0) {
            memcpy(first, out, sizeof out);
            top = K.top;
            check(out[0] == 1000.0f && out[63] == (t_sample)(0.25 * 63 + 1063.0), "start 1: tab~ writes table[i] + big[i]");
        } else {
            for (same = 1, i = 0; i < 64; i++) same &= out[i] == first[i];
            printf("start %d: out[1] %g, out[63] %g (start 1: %g, %g)\n", run + 1, out[1], out[63], first[1], first[63]);
            check(same, "a later start gives start 1's block (the setup's table is kept)");
            check(K.top == top, "the setup pool does not grow after start 1 (grab's block is its first one again)");
        }
        check(pdlang_extrt_failed(block) == 0 && nposts == 0, "no failure and no post");
    }
    printf("test_extrt_keep: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
