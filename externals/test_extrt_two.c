/* test_extrt_two.c: ctxs of several patches with C externals in one process, each rendering what it renders alone.
 *
 *   pdlang tests/patches/externals/p250_e_lrshiftbob.pd --symbol-prefix=a_ -c -o a.o
 *   pdlang tests/patches/externals/p259g_two_boxes.pd --symbol-prefix=b_ -c -o b.o
 *   pdlang tests/patches/externals/p250_e_lrshiftbob.pd -c -o p.o
 *   cc -O1 -pthread -I externals/include -o test_extrt_two externals/test_extrt_two.c a.o b.o p.o <native>/libpdlang_ext.a -lm
 *
 * (each object carries the runtime and libpdlang_ext.a holds the classes alone: no runtime library)
 *   ./test_extrt_two alone a|b|p <dir> | two <dir> | threads <dir> | hooks
 *
 * `alone X` renders the one ctx X (a: p250_e_lrshiftbob under the prefix a_, b: p259g_two_boxes under b_, p: the same
 * p250_e_lrshiftbob unprefixed) for BLOCKS blocks of 64 frames at 48 kHz into <dir>/X.f32, left then right per block.
 * `two` makes, in one process and in this order, a ctx of a, a runtime state of the host's own on a block whose
 * object pool (128 bytes) is below bob~'s 176, a ctx of p, a ctx of b and a second ctx of p, each with a print hook of
 * its own; then renders the four ctxs block by block in turn (a, b, p, p2: one pdlang_process each, then the next block)
 * into <dir>/{a,b,p,p2}.f32. It checks, and exits 1 when one does not hold:
 *  - the refused state counts its failure (pdlang_extrt_failed of its block is 1, its bob~ inert) and posts it to its
 *    own hook only;
 *  - each ctx's pdlang_ext_failed(ctx) is 0 and none of their hooks got a post: a failure of one state is not another's;
 *  - each ctx's instances are not inert: lrshift~ and bob~ (a, p, p2; instances 0 and 1), the two choice (b);
 *  - no ctx is silent.
 * `threads` starts, on the main thread, a ctx of p, a second of p and a ctx of b (every pdlang_init done before a thread
 * starts: the setups, the setup pool and the hook table are the process's), then renders each on a thread of its own,
 * the three released at once by a barrier, into <dir>/{p,p2,b}.f32; it does so ROUNDS times, each round from a new
 * pdlang_init of the three, and checks that every later round renders what the first did, with the checks of `two` on
 * each ctx. A runtime whose current state is not thread-local runs one thread's calls on another's state, which one
 * round of three threads need not show: the rounds make it near certain to (docs/DESIGN-extrt-host.md, "Threads and many ctxs, measured").
 * The caller compares each file of `two` and `threads` with the same patch's `alone` render (tests/tools/extlib.sh:
 * equal bit for bit, p and p2 both with p's).
 * `hooks` fills the runtime's print-hook table (EXTRT_PRINT_HOOKS, 16 ctxs) through the unprefixed object's
 * pdlang_ext_set_print with 16 ctx addresses and checks that a 17th ctx is refused (0) while one already in the table may
 * still change its hook, that a hook set to NULL frees its entry for the 17th, and that the posts of a ctx left out of
 * the table (the host's refused state of `two` keyed by an 18th address) go to the process hook of pdlang_ext_hooks.
 * Exit 2 on a usage error. */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <stddef.h>

#define BLOCKS 750
#define ROUNDS 8

typedef void (*print_fn)(void *ud, int level, const char *line);
/* the entry points an object defines (include/pdlang.h, the externals ones of its -emit-header), under its prefix */
#define ENTRIES(P) \
    int32_t P##pdlang_ctx_size(void); \
    void P##pdlang_init(void *ctx, double sr); \
    void P##pdlang_process(void *ctx, float *const *out, int32_t n); \
    int P##pdlang_ext_set_print(void *ctx, print_fn print, void *ud); \
    int P##pdlang_ext_failed(void *ctx); \
    int P##pdlang_ext_inert(void *ctx, int inst);
ENTRIES(a_)
ENTRIES(b_)
ENTRIES()

/* the runtime's own entries (externals/extrt/extrt.c), for the host's refused state */
struct pdlang_ext_counts {
    unsigned heap_bytes, obj_bytes, classes, methods, inst, lets, sig, clocks, syms, sym_chars, chain_words;
};
size_t extrt_block_bytes(const struct pdlang_ext_counts *n);
int pdlang_ext_start_block(void *block, size_t bytes, const struct pdlang_ext_counts *n, double sr, const void *ctx,
    void *heap, size_t heap_bytes);
int pdlang_ext_setup(void *block, void (*setup)(void));
int pdlang_ext_new_floats(void *block, const char *cls, int n, const double *args, const char *in_lets, const char *out_lets);
int pdlang_extrt_set_print(const void *ctx, print_fn print, void *ud);
struct _symbol;
struct _atom;
void pdlang_ext_hooks(print_fn print, void (*out)(void *ud, int inst, int outlet, int mode, struct _symbol *sel, int argc,
    struct _atom *argv), void *ud);
int pdlang_extrt_failed(void *block);
int pdlang_extrt_inert(void *block, int inst);
void bob_tilde_setup(void);

/* the hooks the objects import from their host (include/pdlang.h); a [print] of a patch is dropped */
typedef struct pdlang_atom pdlang_atom;
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n)
{
    (void)ctx; (void)label; (void)ts_samples; (void)atoms; (void)n;
}
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s)
{
    (void)ctx; (void)ts_samples; (void)s;
}

/* one ctx: its object's entries, its state, its print hook's posts and its output file */
struct one {
    const char *name;
    int32_t (*size)(void);
    void (*init)(void *, double);
    void (*process)(void *, float *const *, int32_t);
    int (*set_print)(void *, print_fn, void *);
    int (*failed)(void *);
    int (*inert)(void *, int);
    int live[2], nlive;   /* the instances whose boxes must not be inert */
    void *ctx;
    int posts, loud;
    char first[256];
    FILE *f;
    float *mem;   /* `threads`: the blocks go here, not to f */
    size_t at;
};
#define ONE(P, NAME, L0, L1, NL) {NAME, P##pdlang_ctx_size, P##pdlang_init, P##pdlang_process, P##pdlang_ext_set_print, \
    P##pdlang_ext_failed, P##pdlang_ext_inert, {L0, L1}, NL, 0, 0, 0, "", 0}
static struct one ones[4] = {
    ONE(a_, "a", 0, 1, 2),
    ONE(b_, "b", 0, 1, 2),
    ONE(, "p", 0, 1, 2),
    ONE(, "p2", 0, 1, 2),
};

static int fails;
static void check(int ok, const char *what, const char *who)
{
    printf("%s: %s%s%s\n", ok ? "ok" : "FAIL", who ? who : "", who ? ": " : "", what);
    if (!ok) fails++;
}

static void on_print(void *ud, int level, const char *line)
{
    struct one *o = (struct one *)ud;
    (void)level;
    if (!o->posts++) snprintf(o->first, sizeof o->first, "%s", line);
}

static void start(struct one *o, const char *dir)
{
    char path[4096];
    size_t n = ((size_t)o->size() + 15) / 16 * 16;
    o->ctx = aligned_alloc(16, n);
    if (!o->ctx) { printf("FAIL: no memory for %s's ctx\n", o->name); exit(1); }
    memset(o->ctx, 0xA5, n);
    if (!o->set_print(o->ctx, on_print, o)) check(0, "its print hook is taken", o->name);
    o->init(o->ctx, 48000.0);
    snprintf(path, sizeof path, "%s/%s.f32", dir, o->name);
    o->f = fopen(path, "wb");
    if (!o->f) { printf("FAIL: cannot write %s\n", path); exit(1); }
}

static void one_block(struct one *o)
{
    float l[64], r[64], *out[2] = {l, r};
    int i;
    o->process(o->ctx, out, 64);
    for (i = 0; i < 64; i++) o->loud |= l[i] != 0 || r[i] != 0;
    if (o->mem) {
        memcpy(o->mem + o->at, l, sizeof l);
        memcpy(o->mem + o->at + 64, r, sizeof r);
        o->at += 128;
        return;
    }
    fwrite(l, sizeof l, 1, o->f);
    fwrite(r, sizeof r, 1, o->f);
}

static void finish(struct one *o)
{
    int i;
    char what[512];
    fclose(o->f);
    snprintf(what, sizeof what, "pdlang_ext_failed(ctx) = %d, %d posts to its hook%s%s", o->failed(o->ctx), o->posts,
        o->posts ? ", the first: " : "", o->first);
    check(o->failed(o->ctx) == 0 && o->posts == 0, what, o->name);
    for (i = 0; i < o->nlive; i++) {
        snprintf(what, sizeof what, "instance %d is not inert", o->live[i]);
        check(!o->inert(o->ctx, o->live[i]), what, o->name);
    }
    check(o->loud, "its output is not silent", o->name);
}

/* the host's own runtime state: bob~'s counts (those -emit-header writes for a patch of one bob~, native) with an object
 * pool of 128 bytes, below bob~'s 176, on a block of its extrt_block_bytes */
static const struct pdlang_ext_counts small_counts = {0, 128, 1, 6, 1, 2, 4, 1, 256, 4096, 160};
static union { unsigned char b[65536]; double d; void *p; } small __attribute__((aligned(16)));
static char small_key;
static int small_posts;
static char small_first[256];
static void on_small(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    if (!small_posts++) snprintf(small_first, sizeof small_first, "%s", line);
}

/* the host's state for the ctx `key`, started, and a bob~ in it, which does not fit its object pool: pdlang_ext_new_floats's
 * result (a failed check when the block does not fit `small`) */
static int small_bob(const void *key)
{
    size_t n = extrt_block_bytes(&small_counts);
    if (n > sizeof small.b) { check(0, "the refused state's block fits the test's memory", 0); return -1; }
    check(pdlang_ext_start_block(small.b, n, &small_counts, 48000, key, 0, 0) == 1, "the host's state starts on its block (bob~ needs no heap)", 0);
    pdlang_ext_setup(small.b, bob_tilde_setup);
    return pdlang_ext_new_floats(small.b, "bob~", 0, 0, "sss", "s");
}

static pthread_barrier_t go;
static void *render(void *arg)
{
    struct one *o = (struct one *)arg;
    int k;
    pthread_barrier_wait(&go);
    for (k = 0; k < BLOCKS; k++) one_block(o);
    return 0;
}

/* the print-hook table: 16 ctxs take an entry, the 17th none; a ctx outside the table posts to the process hook */
static char keys[18];
static int proc_posts;
static char proc_first[256];
static void on_proc(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    if (!proc_posts++) snprintf(proc_first, sizeof proc_first, "%s", line);
}
static int hooks(void)
{
    int i, taken = 0, k;
    char what[256];
    for (i = 0; i < 16; i++) taken += pdlang_ext_set_print(&keys[i], on_small, 0) == 1;
    snprintf(what, sizeof what, "16 ctxs set a print hook: %d taken", taken);
    check(taken == 16, what, 0);
    check(pdlang_ext_set_print(&keys[16], on_small, 0) == 0, "the 17th ctx's pdlang_ext_set_print returns 0", 0);
    check(pdlang_ext_set_print(&keys[0], on_print, &ones[2]) == 1, "a ctx in the full table changes its hook (1)", 0);
    check(pdlang_ext_set_print(&keys[1], 0, 0) == 1, "a ctx sets its hook to NULL (1)", 0);
    check(pdlang_ext_set_print(&keys[16], on_small, 0) == 1, "then the 17th ctx's pdlang_ext_set_print returns 1", 0);
    check(pdlang_ext_set_print(&keys[1], on_small, 0) == 0, "and the freed ctx's again 0: the table is full", 0);
    pdlang_ext_hooks(on_proc, 0, 0);
    k = small_bob(&keys[17]);
    printf("the 18th ctx's state: bob~ %d, %d posts to the process hook, the first: %s; %d to the ctxs' hooks\n", k,
        proc_posts, proc_first, small_posts + ones[2].posts);
    check(proc_posts == 1 && strstr(proc_first, "object pool full") && small_posts == 0 && ones[2].posts == 0,
        "the posts of a ctx without an entry go to the process hook (pdlang_ext_hooks), none to a ctx's hook", 0);
    printf("test_extrt_two hooks: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}

#define USAGE "usage: test_extrt_two alone a|b|p <dir> | two <dir> | threads <dir> | hooks\n"
int main(int argc, char **argv)
{
    int k, i;
    if (argc == 4 && !strcmp(argv[1], "alone")) {
        for (i = 0; i < 3 && strcmp(ones[i].name, argv[2]); i++) {}
        if (i == 3) { fprintf(stderr, USAGE); return 2; }
        start(&ones[i], argv[3]);
        for (k = 0; k < BLOCKS; k++) one_block(&ones[i]);
        finish(&ones[i]);
        printf("test_extrt_two alone %s: %s\n", argv[2], fails ? "FAIL" : "PASS");
        return fails != 0;
    }
    if (argc == 2 && !strcmp(argv[1], "hooks")) return hooks();
    if (argc == 3 && !strcmp(argv[1], "threads")) {
        static const int which[3] = {2, 3, 1};
        static float mem[2][3][BLOCKS * 128];
        pthread_t t[3];
        int round, differ[3] = {0, 0, 0};
        char what[256];
        pthread_barrier_init(&go, 0, 3);
        for (round = 0; round < ROUNDS; round++) {
            for (i = 0; i < 3; i++) {
                struct one *o = &ones[which[i]];
                if (!round) start(o, argv[2]);
                else { o->set_print(o->ctx, on_print, o); o->init(o->ctx, 48000.0); }
                o->mem = mem[round > 0][i];
                o->at = 0;
            }
            for (i = 0; i < 3; i++)
                if (pthread_create(&t[i], 0, render, &ones[which[i]])) { printf("FAIL: no thread for %s\n", ones[which[i]].name); return 1; }
            for (i = 0; i < 3; i++) pthread_join(t[i], 0);
            for (i = 0; i < 3; i++)
                if (!round) fwrite(mem[0][i], sizeof mem[0][i], 1, ones[which[i]].f);
                else differ[i] += memcmp(mem[0][i], mem[1][i], sizeof mem[0][i]) != 0;
        }
        for (i = 0; i < 3; i++) {
            snprintf(what, sizeof what, "%d rounds, %d differ from the first", ROUNDS, differ[i]);
            check(differ[i] == 0, what, ones[which[i]].name);
            finish(&ones[which[i]]);
        }
        printf("test_extrt_two threads: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
        return fails != 0;
    }
    if (argc != 3 || strcmp(argv[1], "two")) { fprintf(stderr, USAGE); return 2; }

    start(&ones[0], argv[2]);
    /* the refused state, between two ctxs' pdlang_init: the start fits, bob~ does not fit its object pool */
    pdlang_extrt_set_print(&small_key, on_small, 0);
    k = small_bob(&small_key);
    if (fails) return 1;
    start(&ones[2], argv[2]);
    start(&ones[1], argv[2]);
    start(&ones[3], argv[2]);
    printf("the refused state: bob~ %d, %d posts, the first: %s\n", k, small_posts, small_first);
    check(pdlang_extrt_failed(small.b) == 1 && pdlang_extrt_inert(small.b, 0), "the state whose object pool is below bob~ counts 1 failure, its bob~ inert", 0);
    check(small_posts == 1 && strstr(small_first, "bob~") && strstr(small_first, "object pool full"),
        "its one post (bob~, the object pool) reached its own hook", 0);
    for (k = 0; k < BLOCKS; k++)
        for (i = 0; i < 4; i++) one_block(&ones[i]);
    for (i = 0; i < 4; i++) finish(&ones[i]);
    check(pdlang_extrt_failed(small.b) == 1, "the refused state still counts 1 failure after the four ctxs ran", 0);
    printf("test_extrt_two two: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
