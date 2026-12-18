/* test_extrt_fft.c: Pd's FFT entry points over the externals runtime's per-ctx FFT tables give Pd's bits.
 *
 *   cc -O1 -I externals/include -c externals/src/pd/fft.c -o fft.o
 *   cc -O1 -I externals/include -o test_extrt_fft externals/test_extrt_fft.c fft.o -lm && ./test_extrt_fft
 *
 * The test builds the runtime into itself (`#include "extrt/extrt.c"`, so it can make a block's state the current one,
 * as each entry point a patch calls does before it runs a class's code) and links Pd's FFT entry points
 * (externals/src/pd/fft.c) as a class's library would. On a fixed input (a formula), each entry point, mayer_realfft,
 * mayer_realifft, mayer_fft, mayer_ifft and pd_fft forward and inverse, at each power of two from 64 to 16384 points,
 * gives an output whose 64-bit FNV-1a hash (over the output words) is the one Pd's own src/d_fft_fftsg.c gives (the
 * table `ref`, which a program linking Pd's file, built with these flags, printed). Then:
 *  - pdlang_ext_fft_points takes the tables from the heap the start was given: pdlang_ext_fft_bytes(n) bytes, Pd's
 *    tables for n points (24,712 bytes at 2048, in whole 16-byte units) and one heap unit;
 *  - the sizes run smallest first in one ctx and largest first in another give the reference both ways (the tables'
 *    history does not change a result);
 *  - a second ctx with tables of 4,096 points, its transforms interleaved with the first's, gives the reference for
 *    every size its tables hold;
 *  - a transform past a ctx's tables (8,192 points of 4,096; any, in a ctx with none) leaves its input as it was and
 *    posts once for that ctx; a second one posts nothing; a transform below 4 points is skipped with no post, as Pd's;
 *  - tables of fewer points than the ctx has are not taken again; more points replace them, and the transform that was
 *    past them then gives the reference;
 *  - a heap that does not hold the tables refuses them with one post and one failure of the block;
 *  - mayer_fht posts Pd's "FHT: not yet implemented".
 * Exit 0 when every check holds. */
#include "extrt/extrt.c"
#include <stdio.h>
#include <stdint.h>

/* ---- the input and the hash (the reference's generator holds a copy) ---- */
#define NSIZES 9 /* 64 .. 16384 points */
#define NENTRIES 6
#define MAXPTS 16384
static const char *const entry_name[NENTRIES] = {"mayer_realfft", "mayer_realifft", "mayer_fft", "mayer_ifft", "pd_fft",
    "pd_fft inverse"};
/* a fixed input: words of 24 bits from a linear congruential generator, scaled to [-1, 1), each exact in a float */
static void fill(float *x, int n, unsigned seed)
{
    unsigned s = seed * 2654435761u + 12345u;
    int i;
    for (i = 0; i < n; i++) {
        s = s * 1664525u + 1013904223u;
        x[i] = (float)((int)(s >> 8) - (1 << 23)) / (float)(1 << 23);
    }
}
/* FNV-1a, 64 bits, over the words' bytes, least significant first */
static uint64_t fnv(uint64_t h, const float *x, int n)
{
    int i, k;
    for (i = 0; i < n; i++) {
        uint32_t w;
        memcpy(&w, &x[i], 4);
        for (k = 0; k < 4; k++) { h ^= (w >> (8 * k)) & 0xffu; h *= 0x100000001b3ull; }
    }
    return h;
}
static float re[MAXPTS * 2], im[MAXPTS];
/* entry `e` on `n` points of the fixed input: the hash of its output */
static uint64_t run(int e, int n)
{
    unsigned seed = (unsigned)(e * 100 + ilog2(n));
    uint64_t h = 0xcbf29ce484222325ull;
    switch (e) {
    case 0: fill(re, n, seed); mayer_realfft(n, re); return fnv(h, re, n);
    case 1: fill(re, n, seed); mayer_realifft(n, re); return fnv(h, re, n);
    case 2: fill(re, n, seed); fill(im, n, seed + 50); mayer_fft(n, re, im); return fnv(fnv(h, re, n), im, n);
    case 3: fill(re, n, seed); fill(im, n, seed + 50); mayer_ifft(n, re, im); return fnv(fnv(h, re, n), im, n);
    case 4: fill(re, 2 * n, seed); pd_fft(re, n, 0); return fnv(h, re, 2 * n);
    default: fill(re, 2 * n, seed); pd_fft(re, n, 1); return fnv(h, re, 2 * n);
    }
}

/* Pd's src/d_fft_fftsg.c at f009fd8d: [entry][log2(points) - 6] */
static const uint64_t ref[NENTRIES][NSIZES] = {
    /* mayer_realfft */ {
        0x955d0de36521f208ull, 0xfe1219feedac99e4ull, 0xe1ffdb4777624a4cull,
        0xc2df65296645b96bull, 0x50fbe3afa44b2766ull, 0x2bdd677c5dd7ad5full,
        0x6c5bcfd7acd0a032ull, 0xfea87e437e097f1eull, 0x3417d758fc570c7aull},
    /* mayer_realifft */ {
        0xa864bfc7ced19f7eull, 0x2ac4217c3302b04dull, 0x7f3b5c703d2c726dull,
        0x1562cd57cda3dd79ull, 0xc6198c3ce93f165dull, 0x0a4bccc41b5010a5ull,
        0x170856577ac3d82full, 0xdfbebda7ab96e491ull, 0x32548dd5df0db825ull},
    /* mayer_fft */ {
        0x5d5fb389fa5b4664ull, 0x03a1c361d7c64a9aull, 0xf0167dc85c6ad2c3ull,
        0x528fc5e2abd5a99aull, 0xd69302c49044be8aull, 0x6b446b419d97b936ull,
        0xa62cad7994ac0068ull, 0xf05546370cdabdd5ull, 0xefcab0720051715aull},
    /* mayer_ifft */ {
        0x9fdd5f7565d2c8e4ull, 0xa45f2f7668bf6626ull, 0xa3195fbcd45cd7ceull,
        0x408e46097e1626c2ull, 0x67ed4d0beb87bd70ull, 0x82d0675d2e7068e1ull,
        0x3842771f3514d480ull, 0x1094fcc9fcce4e11ull, 0x5ecef557f26d4ff3ull},
    /* pd_fft */ {
        0x11c4cd611c084505ull, 0x69f0f16966fcaebbull, 0x68eeb3568268cfb8ull,
        0x731c1ac35f87093full, 0x30806e5be4295168ull, 0x1c051df06164f6c0ull,
        0x65ea10a7207d6e7bull, 0xd93a111a9c4fad43ull, 0xe5714735950ac73bull},
    /* pd_fft inverse */ {
        0x4ed429731bf49320ull, 0x82540ae9848ba0aeull, 0x344616c7585259abull,
        0xd182fe9902e111a8ull, 0x3d8a92c4cef5b046ull, 0x181e55a7ad28645aull,
        0x3485575f317feb49ull, 0x763c1f3fca7ae945ull, 0x7c6575d9e8179c23ull},
};

static int checks, failures;
static void check(int ok, const char *what)
{
    checks++;
    if (!ok) { failures++; printf("FAIL %s\n", what); }
}

static int nposts;
static char last_post[NPRINT];
static void on_print(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    nposts++;
    snprintf(last_post, sizeof last_post, "%s", line);
}

/* Ooura's count of entry `e` on `n` points: the size its tables need */
static int ooura_points(int e, int n) { return e == 0 || e == 1 ? n : 2 * n; }

/* one entry on one size in the block's state, against the reference */
static void run_ref(void *block, int e, int k, const char *ctx)
{
    char what[160];
    extrt_cur = (struct extrt *)block;
    snprintf(what, sizeof what, "%s: %s of %d points is Pd's", ctx, entry_name[e], 64 << k);
    check(run(e, 64 << k) == ref[e][k], what);
}

/* entry `e` on `n` points leaves its input as it was */
static int unchanged(int e, int n)
{
    static float x0[MAXPTS * 4], x1[MAXPTS * 2];
    int len = e >= 4 ? 2 * n : n;
    fill(re, len, 7); memcpy(x0, re, (size_t)len * sizeof(float));
    fill(im, n < MAXPTS ? n : MAXPTS, 8); memcpy(x1, im, (size_t)(n < MAXPTS ? n : MAXPTS) * sizeof(float));
    switch (e) {
    case 0: mayer_realfft(n, re); break;
    case 2: mayer_fft(n, re, im); break;
    default: pd_fft(re, n, 0); break;
    }
    return !memcmp(x0, re, (size_t)len * sizeof(float)) && !memcmp(x1, im, (size_t)(n < MAXPTS ? n : MAXPTS) * sizeof(float));
}

#define BIG 32768 /* the largest Ooura count: mayer_fft and pd_fft of 16384 points */
/* the counts of a state with no class: the FFT tables alone in its heap */
static const struct pdlang_ext_counts counts = {0, 16, 1, 1, 1, 1, 1, 1, 64, 1024, 16};
static unsigned char block_a[16384] __attribute__((aligned(16))), block_b[16384] __attribute__((aligned(16)));
static unsigned char block_c[16384] __attribute__((aligned(16))), block_d[16384] __attribute__((aligned(16)));
static unsigned char block_e[16384] __attribute__((aligned(16)));
static unsigned char heap_a[400000] __attribute__((aligned(16))), heap_c[400000] __attribute__((aligned(16)));
static unsigned char heap_b[160 * 1024] __attribute__((aligned(16))), heap_e[1024] __attribute__((aligned(16)));

static unsigned heap_in_use(void *block)
{
    struct pdlang_heap_stats st;
    pdlang_extrt_heap_stats(block, &st);
    return st.in_use;
}

int main(void)
{
    int e, k, posts;
    float x[4] = {1, 2, 3, 4}, x0[4] = {1, 2, 3, 4};
    pdlang_ext_hooks(on_print, 0, 0);

    /* the tables' bytes: Pd's for n points, and one heap unit */
    check(pdlang_ext_fft_bytes(2048) == 24720 + 16, "the tables of 2048 points take 24,712 bytes in whole heap units, and one unit");
    check(pdlang_ext_fft_bytes(3000) == pdlang_ext_fft_bytes(2048), "3000 points take the tables of 2048, as Pd rounds down");
    check(pdlang_ext_fft_bytes(3) == 0 && pdlang_ext_fft_bytes(0) == 0, "below 4 points no tables");

    /* A: the tables of the largest size, the sizes smallest first */
    check(pdlang_ext_start_block(block_a, sizeof block_a, &counts, 48000, block_a, heap_a, sizeof heap_a), "start A");
    check(pdlang_ext_fft_points(block_a, BIG) == 1, "A takes the tables of 32768 points");
    check(heap_in_use(block_a) == pdlang_ext_fft_bytes(BIG), "A's tables are pdlang_ext_fft_bytes(32768) of its heap");
    for (k = 0; k < NSIZES; k++)
        for (e = 0; e < NENTRIES; e++) run_ref(block_a, e, k, "A, smallest first");
    check(pdlang_ext_fft_points(block_a, 1024) == 1 && heap_in_use(block_a) == pdlang_ext_fft_bytes(BIG),
        "A's tables are kept for a smaller size");

    /* C: the same sizes largest first */
    check(pdlang_ext_start_block(block_c, sizeof block_c, &counts, 48000, block_c, heap_c, sizeof heap_c), "start C");
    check(pdlang_ext_fft_points(block_c, BIG) == 1, "C takes the tables of 32768 points");
    for (k = NSIZES - 1; k >= 0; k--)
        for (e = 0; e < NENTRIES; e++) run_ref(block_c, e, k, "C, largest first");

    /* B: tables of 4096 points, its transforms interleaved with A's */
    check(pdlang_ext_start_block(block_b, sizeof block_b, &counts, 48000, block_b, heap_b, sizeof heap_b), "start B");
    check(pdlang_ext_fft_points(block_b, 4096) == 1, "B takes the tables of 4096 points");
    for (k = 0; k < NSIZES; k++)
        for (e = 0; e < NENTRIES; e++) {
            if (ooura_points(e, 64 << k) <= 4096) run_ref(block_b, e, k, "B, beside A");
            run_ref(block_a, e, NSIZES - 1 - k, "A, beside B");
        }
    check(nposts == 0, "no transform the tables hold posts");

    /* past B's tables: the input kept, one post */
    extrt_cur = (struct extrt *)block_b;
    check(unchanged(0, 8192), "B: mayer_realfft of 8192 points past its tables leaves its input");
    check(nposts == 1 && strstr(last_post, "8192 points") && strstr(last_post, "4096 points"),
        "B: a transform past its tables posts once, naming both sizes");
    if (nposts) printf("post: %s\n", last_post);
    posts = nposts;
    check(unchanged(4, 4096) && unchanged(2, 4096), "B: pd_fft and mayer_fft of 4096 points past its tables leave their input");
    check(nposts == posts, "B: the next transforms past its tables post nothing");
    check(unchanged(0, 2) && nposts == posts, "B: mayer_realfft of 2 points is skipped with no post, as Pd's");
    run_ref(block_b, 0, 5, "B, after a transform past its tables");

    /* B grows: 8192 points replace its tables, and the transform past them is Pd's */
    check(pdlang_ext_fft_points(block_b, 8192) == 1, "B takes the tables of 8192 points");
    check(heap_in_use(block_b) == pdlang_ext_fft_bytes(8192), "B's 4096-point tables went back to its heap");
    run_ref(block_b, 0, 7, "B, its tables replaced");
    run_ref(block_b, 4, 6, "B, its tables replaced");

    /* D: no tables at all */
    check(pdlang_ext_start_block(block_d, sizeof block_d, &counts, 48000, block_d, 0, 0), "start D");
    posts = nposts;
    extrt_cur = (struct extrt *)block_d;
    check(unchanged(0, 64) && nposts == posts + 1, "D, no tables: mayer_realfft of 64 points leaves its input and posts once");
    check(unchanged(4, 64) && nposts == posts + 1, "D, no tables: the next transform posts nothing");
    run_ref(block_a, 2, 3, "A, after D's transforms");

    /* E: a heap that does not hold the tables */
    check(pdlang_ext_start_block(block_e, sizeof block_e, &counts, 48000, block_e, heap_e, sizeof heap_e), "start E");
    posts = nposts;
    check(pdlang_ext_fft_points(block_e, 4096) == 0, "E's 1,024-byte heap does not hold the tables of 4096 points");
    check(nposts == posts + 1 && strstr(last_post, "FFT tables of 4096 points"), "E: the refusal posts once");
    if (nposts > posts) printf("post: %s\n", last_post);
    check(pdlang_extrt_failed(block_e) == 1, "E: the refusal is a failure of the block");
    check(pdlang_ext_fft_points(block_e, 2) == 1 && pdlang_ext_fft_points(block_e, 64) == 1, "E holds tables of 64 points");

    /* mayer_fht */
    posts = nposts;
    extrt_cur = (struct extrt *)block_a;
    mayer_fht(x, 4);
    check(nposts == posts + 1 && !strcmp(last_post, "FHT: not yet implemented") && !memcmp(x, x0, sizeof x),
        "mayer_fht posts Pd's FHT: not yet implemented");

    printf("test_extrt_fft: %d checks, %d failures\n", checks, failures);
    return failures != 0;
}
