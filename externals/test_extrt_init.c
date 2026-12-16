/* test_extrt_init.c: what a host of a compiled patch sees when the externals runtime fails during pdlang_init, and the
 * runtime started on a block the host gives.
 *
 *   cc -std=c99 -O1 -I externals/include -c externals/extrt/extrt.c -o extrt.o
 *   cc -O1 -I externals/include -w -c externals/src/pd/bob~.c -o bob.o
 *   cc -O1 -I externals/include -o test_extrt_init externals/test_extrt_init.c extrt.o bob.o -lm
 *   ./test_extrt_init fits | small | block | short
 *
 * The program makes the calls `pdlang_init` makes for a patch of one `bob~` (crates/pdlang-codegen/src/lower/unit/ext.rs
 * `emit_init`: pdlang_extrt_abi_4, pdlang_ext_start_block given the ctx and no heap, then pdlang_ext_setup, pdlang_ext_new_floats
 * with the descriptor's lets and pdlang_ext_dsp, each given the block), after the host's one call before pdlang_init,
 * pdlang_ext_set_print(ctx, ..) (here the runtime's pdlang_extrt_set_print it calls), with the declarations the header
 * `-emit-header` writes for such a patch (no Pd header); the host's tests, pdlang_ext_failed(ctx) and
 * pdlang_ext_inert(ctx, k), are the runtime's on the block the object passes. The runtime starts on a block of the host's for counts:
 * bob~'s (those `-emit-header` writes for a patch of one bob~: its pools, and the thumbv7em symbol table and chain words),
 * or bob~'s with a smaller object pool. Then it checks what the header says a host tests:
 *  - `fits` (bob~'s counts, a block of their extrt_block_bytes): no post, pdlang_extrt_failed(mem.b) == 0, the instance not
 *    inert, and it runs (its output is not all zero for a non-zero input);
 *  - `small` (an object pool of 128 bytes, below bob~'s 176): one post naming bob~ and the object pool reached the
 *    host's hook, pdlang_extrt_failed(mem.b) == 1, the instance inert and its output zero;
 * and in both, that a class never set up (a box of a class the library lacks) posts `pdlang: <class>: no such class` to
 * the hook and counts, that a box whose lets differ from its descriptor posts the let shape, counts and is inert, and
 * that a post a class's setup makes reaches the process-wide hook (pdlang_ext_hooks) and not the ctx's.
 * The block itself, for bob~'s counts:
 *  - `block` (a block of exactly extrt_block_bytes(counts)): the start succeeds, no post, pdlang_extrt_failed(mem.b) == 0, the
 *    instance runs, and the guard region after the block is untouched;
 *  - `short` (a block 16 bytes smaller): the start is refused with one post naming the block and both sizes,
 *    pdlang_extrt_failed(mem.b) == 1, the output zero, and nothing written past the block's first word (which the refusal
 *    zeroes, so no later call takes the block for a started one) nor to the guard region after it.
 * Exit status 0 when every check holds. */
#include <stdio.h>
#include <string.h>
#include <stddef.h>

/* the declarations of the header -emit-header writes for a patch with externals */
void pdlang_extrt_abi_4(void);
int pdlang_ext_setup(void *block, void (*setup)(void));
int pdlang_ext_new_floats(void *block, const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);
int pdlang_ext_dsp(void *block, int inst, float *const *vecs, int nvecs);
void pdlang_ext_perform(void *block, int inst);
int pdlang_extrt_set_print(const void *ctx, void (*print)(void *ud, int level, const char *line), void *ud);
int pdlang_extrt_failed(void *block);
int pdlang_extrt_inert(void *block, int inst);
void bob_tilde_setup(void);
/* the runtime's process-wide hooks and Pd's post, for a setup that posts */
void pdlang_ext_hooks(void (*print)(void *ud, int level, const char *line), void (*out)(void), void *ud);
void post(const char *fmt, ...);
/* the runtime on a block of the host's (externals/extrt/extrt.c) */
struct pdlang_ext_counts {
    unsigned heap_bytes, obj_bytes, classes, methods, inst, lets, sig, clocks, syms, sym_chars, chain_words;
};
size_t extrt_block_bytes(const struct pdlang_ext_counts *n);
int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *ctx,
    void *heap, size_t heap_bytes);

/* the host's ctx (only its address matters to the runtime: the key of its print hook) */
static char ctx[16];

static char lines[8][1000];
static int nlines, fails, checks;
static void on_print(void *ud, int level, const char *line)
{
    (void)level;
    if (ud != (void *)lines) { printf("FAIL: the print hook got ud %p, not the one pdlang_ext_set_print was given\n", ud); fails++; }
    if (nlines < 8) snprintf(lines[nlines], sizeof lines[0], "%s", line);
    nlines++;
}
/* the process-wide hook (pdlang_ext_hooks) and a setup that posts, as cyclone's maximum~ does */
static char proc_lines[4][1000];
static int nproc;
static void on_proc(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    if (nproc < 4) snprintf(proc_lines[nproc], sizeof proc_lines[0], "%s", line);
    nproc++;
}
static void posting_setup(void) { post("posting: a setup's post"); }
static void check(int ok, const char *what)
{
    checks++;
    if (!ok) { fails++; printf("FAIL: %s (posts %d, first \"%s\", pdlang_extrt_failed of the current state = %d)\n", what, nlines, nlines ? lines[0] : "", pdlang_extrt_failed(0)); }
    else printf("ok: %s\n", what);
}

/* the host's memory for a block: room for bob~'s and GUARD bytes after it, at an address 16 divides */
#define BLOCK_ROOM 65536
#define GUARD 256
#define FILL 0xa5
static union { unsigned char b[BLOCK_ROOM + GUARD]; double d; void *p; } mem __attribute__((aligned(16)));
/* bob~'s counts: those -emit-header writes for a patch of one bob~ (no heap, object pool 176, 1 class, 6 methods,
 * 1 instance, 2 lets, 4 signals, 1 clock), then the thumbv7em symbol table, symbol characters and chain words
 * (ExtClass::extrt_counts); and the same with an object pool of 128 bytes, below bob~'s struct. bob~ allocates nothing,
 * so its start, as pdlang_init's, is given no heap. */
static const struct pdlang_ext_counts bob_counts = {0, 176, 1, 6, 1, 2, 4, 1, 128, 1024, 24};
static const struct pdlang_ext_counts small_counts = {0, 128, 1, 6, 1, 2, 4, 1, 128, 1024, 24};

/* pdlang_init's external sequence for one bob~ box with the lets `in_lets` / `out_lets`, then one tick of a constant input;
 * the runtime started on `block` (`bytes` long) for the counts `n` */
static int init_bob(const char *in_lets, const char *out_lets, float *peak, void *block, size_t bytes,
    const struct pdlang_ext_counts *n, int *started)
{
    static float in0[64], in1[64], in2[64], out[64];
    float *vecs[4] = {in0, in1, in2, out};
    int i, k;
    nlines = 0;
    pdlang_extrt_abi_4();
    *started = pdlang_ext_start_block(block, bytes, n, 48000, ctx, 0, 0);
    pdlang_ext_setup(block, bob_tilde_setup);
    k = pdlang_ext_new_floats(block, "bob~", 0, 0, in_lets, out_lets);
    if (k < 0) k = 0;   /* the instance number of the first box, created or not */
    pdlang_ext_dsp(block, k, vecs, 4);
    for (i = 0; i < 64; i++) { in0[i] = 0.5f; in1[i] = 1000; in2[i] = 0.5f; out[i] = 0; }
    pdlang_ext_perform(block, k);
    *peak = 0;
    for (i = 0; i < 64; i++) if (out[i] > *peak || -out[i] > *peak) *peak = out[i] < 0 ? -out[i] : out[i];
    return k;
}

/* 1 when mem.b[from, to) all still hold FILL */
static int untouched(size_t from, size_t to)
{
    size_t i;
    for (i = from; i < to; i++) if (mem.b[i] != FILL) return 0;
    return 1;
}

static int on_block(int is_short)
{
    size_t need = extrt_block_bytes(&bob_counts), bytes = is_short ? need - 16 : need;
    char want[256];
    float peak;
    int k, started = -1;
    printf("bob~'s counts: extrt_block_bytes = %lu\n", (unsigned long)need);
    if (need < 16 || need > BLOCK_ROOM) { check(0, "extrt_block_bytes of bob~'s counts fits the test's memory"); return 1; }
    memset(mem.b, FILL, sizeof mem.b);
    k = init_bob("sss", "s", &peak, mem.b, bytes, &bob_counts, &started);
    if (!is_short) {
        check(started == 1, "a block of extrt_block_bytes(counts): pdlang_ext_start_block starts on it");
        check(nlines == 0, "a block of extrt_block_bytes(counts): no post");
        check(pdlang_extrt_failed(mem.b) == 0, "a block of extrt_block_bytes(counts): pdlang_extrt_failed(mem.b) == 0");
        check(pdlang_extrt_inert(mem.b, k) == 0 && peak > 0, "a block of extrt_block_bytes(counts): the bob~ instance runs (output not zero)");
        check(untouched(need, need + GUARD), "a block of extrt_block_bytes(counts): the guard region after the block is untouched");
        printf("block: %lu bytes, bob~ runs, peak %g\n", (unsigned long)bytes, (double)peak);
    } else {
        snprintf(want, sizeof want, "pdlang: the externals block is %lu bytes, the patch's counts need %lu", (unsigned long)bytes,
            (unsigned long)need);
        check(started == 0, "a block 16 bytes short: pdlang_ext_start_block refuses it");
        check(nlines == 1 && !strcmp(lines[0], want), "a block 16 bytes short: one post naming the block and both sizes");
        check(pdlang_extrt_failed(mem.b) == 1, "a block 16 bytes short: pdlang_extrt_failed(mem.b) == 1");
        check(pdlang_extrt_inert(mem.b, k) == 1 && peak == 0, "a block 16 bytes short: the bob~ instance is inert and its output zero");
        check(mem.b[0] == 0 && mem.b[sizeof(unsigned) - 1] == 0 && untouched(sizeof(unsigned), need + GUARD),
            "a block 16 bytes short: its first word zeroed, nothing else written to it or the guard region after it");
        printf("short: the post: %s\n", nlines ? lines[0] : "(none)");
    }
    printf("test_extrt_init %s: %d checks, %d failures\n", is_short ? "short" : "block", checks, fails);
    return fails ? 1 : 0;
}

int main(int argc, char **argv)
{
    int small = argc > 1 && !strcmp(argv[1], "small");
    const struct pdlang_ext_counts *n = small ? &small_counts : &bob_counts;
    size_t bytes = extrt_block_bytes(n);
    float peak;
    int k, started;
    if (argc != 2 || (!small && strcmp(argv[1], "fits") && strcmp(argv[1], "block") && strcmp(argv[1], "short"))) {
        fprintf(stderr, "usage: test_extrt_init fits|small|block|short\n");
        return 2;
    }
    pdlang_extrt_set_print(ctx, on_print, lines);
    if (!strcmp(argv[1], "block") || !strcmp(argv[1], "short")) return on_block(!strcmp(argv[1], "short"));

    if (bytes < 16 || bytes > BLOCK_ROOM) { check(0, "extrt_block_bytes of the counts fits the test's memory"); return 1; }
    k = init_bob("sss", "s", &peak, mem.b, bytes, n, &started);
    check(started == 1, "the runtime starts on a block of extrt_block_bytes(counts)");
    if (small) {
        check(nlines == 1 && strstr(lines[0], "bob~") && strstr(lines[0], "object pool full"),
            "small pools: pdlang_init's one post (bob~, the object pool) reached the host's hook");
        check(pdlang_extrt_failed(mem.b) == 1, "small pools: pdlang_extrt_failed(mem.b) == 1");
        check(pdlang_extrt_inert(mem.b, k) == 1 && peak == 0, "small pools: the bob~ instance is inert and its output zero");
        printf("small pools: the post: %s\n", nlines ? lines[0] : "(none)");
    } else {
        check(nlines == 0, "pools that fit: no post");
        check(pdlang_extrt_failed(mem.b) == 0, "pools that fit: pdlang_extrt_failed(mem.b) == 0");
        check(pdlang_extrt_inert(mem.b, k) == 0 && peak > 0, "pools that fit: the bob~ instance runs (output not zero)");
    }

    /* a class the library lacks: no setup ran for it */
    nlines = 0;
    pdlang_ext_start_block(mem.b, bytes, n, 48000, ctx, 0, 0);
    k = pdlang_ext_new_floats(mem.b, "nosuch~", 0, 0, "s", "s");
    check(k < 0 && nlines == 1 && !strcmp(lines[0], "pdlang: nosuch~: no such class") && pdlang_extrt_failed(mem.b) == 1
        && pdlang_extrt_inert(mem.b, 0), "a class never set up: one post `pdlang: nosuch~: no such class`, counted, inert");

    /* a box compiled against other lets than the class makes */
    if (!small) {
        k = init_bob("ss", "s", &peak, mem.b, bytes, n, &started);
        check(nlines == 1 && strstr(lines[0], "bob~: let shape differs from its descriptor") && pdlang_extrt_failed(mem.b) == 1
            && pdlang_extrt_inert(mem.b, k) && peak == 0, "a let shape that differs: one post, counted, inert, output zero");
    }

    /* a class's setup that posts: its post reaches the process-wide hook, not the ctx's (a constructor's, above, the ctx's) */
    nlines = 0; nproc = 0;
    pdlang_ext_hooks(on_proc, 0, 0);
    pdlang_ext_start_block(mem.b, bytes, n, 48000, ctx, 0, 0);
    check(pdlang_ext_setup(mem.b, posting_setup) == 1 && nproc == 1 && !strcmp(proc_lines[0], "posting: a setup's post")
        && nlines == 0, "a setup's post: the process-wide hook gets it, the ctx's hook does not");
    pdlang_ext_hooks(0, 0, 0);

    printf("test_extrt_init %s: %d checks, %d failures\n", argv[1], checks, fails);
    return fails ? 1 : 0;
}
