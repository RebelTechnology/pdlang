/* test_extrt_callsym.c: pdlang_ext_call_fs, a method call whose atoms hold symbols, on Pd's own pique.
 *
 * A compiled patch calls an external's method with constant symbol atoms (`[64 pkre pkim 10(` into `pique`) through
 * pdlang_ext_call_fs: atom i is the symbol syms[i] when that is not NULL, else the float argv[i], as
 * pdlang_ext_new_atoms creates a box. The test builds the runtime into itself (`#include "extrt/extrt.c"`) and links
 * Pd's pique (externals/src/pd/pique.c, compiled apart). Two 64-point tables `pkre` / `pkim` hold the DFT of
 * cos(2 pi 5.3 n / 64) + 0.5 cos(2 pi 12 n / 64 + 0.7), the cells as Pd reads them from the patch's `#A` lines. Its
 * outlet hook prints each list as Pd's `print PK` does (`%g` per float). It checks:
 *
 *  - `pique` and `pique 2` given `list 64 pkre pkim 10` print Pd's two lines, measured in libpd mode on the patch:
 *    `PK: 0 3974.16 0.999641 -0.305793 0.951721` and `PK: 1 8991.04 0.500899 0.394784 0.308294`;
 *  - `64 nosuch pkim 10` posts Pd's `error: nosuch: missing or bad array` to the call's print hook and sends nothing;
 *  - the same atoms as floats through pdlang_ext_call_f, or with a NULL `syms`, are the float-only call: the names are
 *    the empty symbol (`atom_getsymbolarg` of a float), so pique posts `error: : missing or bad array`;
 *  - a name already in the block's table takes no new entry, however many calls name it;
 *  - a call to an instance the block does not hold, or past the call bound, runs nothing, interns nothing, posts
 *    nothing;
 *  - a name past a full symbol table is `&s_` with the table's post (the creation rule), and the method runs.
 *
 * Exit 0 when every check holds.
 *
 *   cc -O1 -I externals/include -w -c externals/src/pd/pique.c -o pique.o
 *   cc -O1 -I externals/include externals/test_extrt_callsym.c pique.o -lm */
#include "extrt/extrt.c"
#include <stdio.h>

void pique_setup(void);

static const float re[64] = {2.44089, 2.50834, 2.74431, 3.30243, 4.8595, 17.2285, -5.87857, -1.84337, -0.818022,
    -0.359002, -0.103022, 0.0578926, 12.4045, 0.245041, 0.302997, 0.347332, 0.382033, 0.40969, 0.432052, 0.45034,
    0.465428, 0.477955, 0.488396, 0.497114, 0.504381, 0.510412, 0.515369, 0.519382, 0.522546, 0.524937, 0.526609,
    0.527597, 0.527925, 0.527597, 0.526609, 0.524937, 0.522546, 0.519382, 0.515369, 0.510412, 0.504381, 0.497114,
    0.488396, 0.477955, 0.465428, 0.45034, 0.432052, 0.40969, 0.382033, 0.347332, 0.302997, 0.245041, 12.4045,
    0.0578926, -0.103022, -0.359002, -0.818022, -1.84337, -5.87857, 17.2285, 4.8595, 3.30243, 2.74431, 2.50834};
static const float im[64] = {-0., 0.503052, 1.1287, 2.12799, 4.45497, 21.6298, -10.0484, -4.38701, -2.88263, -2.16897,
    -1.74376, -1.45668, 9.06064, -1.08479, -0.954452, -0.846314, -0.75434, -0.67451, -0.604031, -0.540896, -0.483618,
    -0.431069, -0.382373, -0.336834, -0.29389, -0.253077, -0.214007, -0.176347, -0.139807, -0.104129, -0.0690789,
    -0.0344383, -1.45151e-14, 0.0344383, 0.0690789, 0.104129, 0.139807, 0.176347, 0.214007, 0.253077, 0.29389,
    0.336834, 0.382373, 0.431069, 0.483618, 0.540896, 0.604031, 0.67451, 0.75434, 0.846314, 0.954452, 1.08479,
    -9.06064, 1.45668, 1.74376, 2.16897, 2.88263, 4.38701, 10.0484, -21.6298, -4.45497, -2.12799, -1.1287, -0.503052};

static struct pdlang_ext_counts counts = {8192, 4096, 2, 4, 4, 4, 1, 1, 256, 4096, 16};
static unsigned char block[65536] __attribute__((aligned(16)));
static unsigned char heap[8192] __attribute__((aligned(16)));

static char outs[8][256], posts[8][256];
static int nouts, nposts, fails, quiet;
static void on_print(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    printf("post: %s\n", line);
    if (nposts < 8) snprintf(posts[nposts], sizeof posts[0], "%s", line);
    nposts++;
}
/* Pd's [print PK] of a list of floats: each atom as `%g` */
static void on_out(void *ud, int inst, int outlet, int mode, int argc, const float *argv)
{
    char line[256];
    int i, k;
    (void)ud; (void)inst; (void)mode;
    k = snprintf(line, sizeof line, "PK:");
    for (i = 0; i < argc && k < (int)sizeof line; i++) k += snprintf(line + k, sizeof line - k, " %g", argv[i]);
    if (!quiet) printf("out %d: %s\n", outlet, line);
    if (nouts < 8) snprintf(outs[nouts], sizeof outs[0], "%s", line);
    nouts++;
}
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }
static void clear(void) { nouts = nposts = 0; }

static const char *const pk0 = "PK: 0 3974.16 0.999641 -0.305793 0.951721";
static const char *const pk1 = "PK: 1 8991.04 0.500899 0.394784 0.308294";
static const float msg_f[4] = {64, 0, 0, 10};
static const char *const msg_s[4] = {0, "pkre", "pkim", 0};
static const char *const miss_s[4] = {0, "nosuch", "pkim", 0};

static int start(void)
{
    clear();
    return pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap)
        && pdlang_ext_setup(block, pique_setup) && pdlang_ext_table(block, "pkre", re, 64)
        && pdlang_ext_table(block, "pkim", im, 64);
}
static int call_fs(int inst, const char *const *syms)
{
    return pdlang_ext_call_fs(block, 0, on_out, on_print, inst, pdlang_ext_method_index(inst, "list"), 4, msg_f, syms);
}
static int two_peaks(void) { return nouts == 2 && nposts == 0 && !strcmp(outs[0], pk0) && !strcmp(outs[1], pk1); }

int main(void)
{
    static float big[PDLANG_EXT_CALL_MAX + 1];
    int a, b, n, k, r;
    pdlang_extrt_set_print(block, on_print, 0);
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(start(), "the runtime starts on the block, pique's setup runs and both tables are registered");
    a = pdlang_ext_new_floats(block, "pique", 0, 0, "c", "c");
    {
        static const double two[1] = {2};
        b = pdlang_ext_new_floats(block, "pique", 1, two, "c", "c");
    }
    check(a >= 0 && b >= 0 && nposts == 0, "pique and pique 2 are created, nothing posted");
    check(pdlang_ext_method_index(a, "list") == 3, "pique's list method is the fixed list slot, 3");
    n = S.nsyms;

    clear();
    check(call_fs(a, msg_s) && two_peaks(), "pique, list 64 pkre pkim 10: Pd's two PK lines, nothing posted");
    clear();
    check(call_fs(b, msg_s) && two_peaks(), "pique 2, list 64 pkre pkim 10: the same two lines");
    clear();
    check(call_fs(a, miss_s) && nouts == 0 && nposts == 1 && !strcmp(posts[0], "error: nosuch: missing or bad array"),
        "list 64 nosuch pkim 10: Pd's error post to the call's hook, nothing sent");
    check(S.nsyms == n + 1, "nosuch is interned once, as gensym does");
    quiet = 1;
    for (k = 0; k < 100; k++) call_fs(a, msg_s);
    quiet = 0;
    check(S.nsyms == n + 1 && nouts == 200, "a hundred calls naming pkre and pkim take no new entry");

    clear();
    r = pdlang_ext_call_f(block, 0, on_out, on_print, a, 3, 4, msg_f);
    check(r && nouts == 0 && nposts == 1 && !strcmp(posts[0], "error: : missing or bad array"),
        "pdlang_ext_call_f of 64 0 0 10: the float-only call, pique's names the empty symbol");
    clear();
    check(call_fs(a, 0) && nouts == 0 && nposts == 1 && !strcmp(posts[0], "error: : missing or bad array"),
        "pdlang_ext_call_fs with a NULL syms is the float-only call");

    clear();
    check(!call_fs(99, miss_s) && !pdlang_ext_call_fs(block, 0, on_out, on_print, -1, 3, 4, msg_f, msg_s)
        && !pdlang_ext_call_fs(block, 0, on_out, on_print, a, -1, 4, msg_f, msg_s)
        && !pdlang_ext_call_fs(block, 0, on_out, on_print, a, 3, PDLANG_EXT_CALL_MAX + 1, big, 0)
        && nouts == 0 && nposts == 0 && S.nsyms == n + 1,
        "an instance the block lacks, a negative method or a call past the bound: nothing runs, is interned or posted");
    check(pdlang_extrt_failed(block) == 0, "no failure of the block");

    /* a table that holds the class's names and the two tables', so `nosuch` is past it */
    counts.syms = (unsigned)n;
    check(start() && S.nsyms == n, "a start with a symbol table of the names setup and the tables intern");
    a = pdlang_ext_new_floats(block, "pique", 0, 0, "c", "c");
    clear();
    check(a >= 0 && call_fs(a, msg_s) && two_peaks(), "the full table still finds pkre and pkim");
    clear();
    r = call_fs(a, miss_s);
    check(r && nouts == 0 && nposts == 2 && !strcmp(posts[0], "pdlang: symbol table full, 'nosuch' not interned")
        && !strcmp(posts[1], "error: : missing or bad array") && S.nsyms == n,
        "nosuch past a full table is &s_ with the table's post, and pique runs on it");
    check(pdlang_extrt_failed(block) == 0, "no failure of the block");
    printf("test_extrt_callsym: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
