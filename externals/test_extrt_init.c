/* test_extrt_init.c: what a host of a compiled patch sees when the externals runtime fails during pdlang_init.
 *
 *   cc -std=c99 -O1 -I externals/include <pool flags> -c externals/extrt/extrt.c -o extrt.o
 *   cc -O1 -I externals/include -w -c externals/src/pd/bob~.c -o bob.o
 *   cc -O1 -I externals/include -o test_extrt_init externals/test_extrt_init.c extrt.o bob.o -lm
 *   ./test_extrt_init fits | small
 *
 * The program makes the calls `pdlang_init` makes for a patch of one `bob~` (crates/pdlang-codegen/src/lower/unit/ext.rs
 * `emit_init`: pdlang_extrt_abi_1, pdlang_ext_start, pdlang_ext_setup, pdlang_ext_new_floats with the descriptor's lets, pdlang_ext_dsp), after
 * the host's one call before pdlang_init, pdlang_ext_set_print, with the declarations the header `-emit-header` writes for
 * such a patch (no Pd header). Then it checks what the header says a host tests:
 *  - `fits` (a runtime whose pools hold bob~, e.g. the arm library's): no post, pdlang_ext_failed() == 0, the instance not
 *    inert, and it runs (its output is not all zero for a non-zero input);
 *  - `small` (a runtime whose object pool is below bob~'s 176 bytes): one post naming bob~ and the object pool reached the
 *    host's hook, pdlang_ext_failed() == 1, the instance inert and its output zero;
 * and in both, that a class never set up (a box of a class the library lacks) posts `pdlang: <class>: no such class` to
 * the hook and counts, and that a box whose lets differ from its descriptor posts the let shape, counts and is inert.
 * Exit status 0 when every check holds. */
#include <stdio.h>
#include <string.h>

/* the declarations of the header -emit-header writes for a patch with externals */
void pdlang_extrt_abi_1(void);
void pdlang_ext_start(double sr);
int pdlang_ext_setup(void (*setup)(void));
int pdlang_ext_new_floats(const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);
int pdlang_ext_dsp(int inst, float *const *vecs, int nvecs);
void pdlang_ext_perform(int inst);
void pdlang_ext_set_print(void (*print)(void *ud, int level, const char *line), void *ud);
int pdlang_ext_failed(void);
int pdlang_ext_inert(int inst);
void bob_tilde_setup(void);

static char lines[8][1000];
static int nlines, fails, checks;
static void on_print(void *ud, int level, const char *line)
{
    (void)level;
    if (ud != (void *)lines) { printf("FAIL: the print hook got ud %p, not the one pdlang_ext_set_print was given\n", ud); fails++; }
    if (nlines < 8) snprintf(lines[nlines], sizeof lines[0], "%s", line);
    nlines++;
}
static void check(int ok, const char *what)
{
    checks++;
    if (!ok) { fails++; printf("FAIL: %s (posts %d, first \"%s\", pdlang_ext_failed() = %d)\n", what, nlines, nlines ? lines[0] : "", pdlang_ext_failed()); }
    else printf("ok: %s\n", what);
}

/* pdlang_init's external sequence for one bob~ box with the lets `in_lets` / `out_lets`, then one tick of a constant input */
static int init_bob(const char *in_lets, const char *out_lets, float *peak)
{
    static float in0[64], in1[64], in2[64], out[64];
    float *vecs[4] = {in0, in1, in2, out};
    int i, k;
    nlines = 0;
    pdlang_extrt_abi_1();
    pdlang_ext_start(48000);
    pdlang_ext_setup(bob_tilde_setup);
    k = pdlang_ext_new_floats("bob~", 0, 0, in_lets, out_lets);
    if (k < 0) k = 0;   /* the instance number of the first box, created or not */
    pdlang_ext_dsp(k, vecs, 4);
    for (i = 0; i < 64; i++) { in0[i] = 0.5f; in1[i] = 1000; in2[i] = 0.5f; out[i] = 0; }
    pdlang_ext_perform(k);
    *peak = 0;
    for (i = 0; i < 64; i++) if (out[i] > *peak || -out[i] > *peak) *peak = out[i] < 0 ? -out[i] : out[i];
    return k;
}

int main(int argc, char **argv)
{
    int small = argc > 1 && !strcmp(argv[1], "small");
    float peak;
    int k;
    if (argc != 2 || (!small && strcmp(argv[1], "fits"))) { fprintf(stderr, "usage: test_extrt_init fits|small\n"); return 2; }
    pdlang_ext_set_print(on_print, lines);

    k = init_bob("sss", "s", &peak);
    if (small) {
        check(nlines == 1 && strstr(lines[0], "bob~") && strstr(lines[0], "object pool full"),
            "small pools: pdlang_init's one post (bob~, the object pool) reached the host's hook");
        check(pdlang_ext_failed() == 1, "small pools: pdlang_ext_failed() == 1");
        check(pdlang_ext_inert(k) == 1 && peak == 0, "small pools: the bob~ instance is inert and its output zero");
        printf("small pools: the post: %s\n", nlines ? lines[0] : "(none)");
    } else {
        check(nlines == 0, "pools that fit: no post");
        check(pdlang_ext_failed() == 0, "pools that fit: pdlang_ext_failed() == 0");
        check(pdlang_ext_inert(k) == 0 && peak > 0, "pools that fit: the bob~ instance runs (output not zero)");
    }

    /* a class the library lacks: no setup ran for it */
    nlines = 0;
    pdlang_ext_start(48000);
    k = pdlang_ext_new_floats("nosuch~", 0, 0, "s", "s");
    check(k < 0 && nlines == 1 && !strcmp(lines[0], "pdlang: nosuch~: no such class") && pdlang_ext_failed() == 1
        && pdlang_ext_inert(0), "a class never set up: one post `pdlang: nosuch~: no such class`, counted, inert");

    /* a box compiled against other lets than the class makes */
    if (!small) {
        k = init_bob("ss", "s", &peak);
        check(nlines == 1 && strstr(lines[0], "bob~: let shape differs from its descriptor") && pdlang_ext_failed() == 1
            && pdlang_ext_inert(k) && peak == 0, "a let shape that differs: one post, counted, inert, output zero");
    }

    printf("test_extrt_init %s: %d checks, %d failures\n", argv[1], checks, fails);
    return fails ? 1 : 0;
}
